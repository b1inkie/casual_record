//! Native Media Foundation sink writer. No bundled codecs or external processes.
use super::encoder_backend::{self, EncoderInfo, GpuContext};
use crate::settings::{AudioChannels, AudioFormat, EncoderMode, RateControl, Settings, VideoCodec};
use std::{path::Path, ptr};
use windows::{
    core::{Interface, Result, GUID, PCWSTR},
    Win32::{Media::MediaFoundation::*, System::Variant::VARIANT},
};
unsafe extern "C" {
    fn casual_bgra_nv12(src: *const u8, dst: *mut u8, w: u32, h: u32);
}
struct Runtime;
impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
        }
    }
}

pub struct Encoder {
    writer: IMFSinkWriter,
    video: u32,
    audio: Option<u32>,
    width: u32,
    height: u32,
    nv12: Vec<u8>,
    info: EncoderInfo,
    _gpu: Option<GpuContext>,
    _runtime: Runtime,
}

fn pair(a: u32, b: u32) -> u64 {
    ((a as u64) << 32) | b as u64
}
fn at_stage<T>(stage: &str, result: Result<T>) -> Result<T> {
    result.map_err(|error| windows::core::Error::new(error.code(), format!("{stage}：{error}")))
}

fn codec_media_type(codec: &VideoCodec) -> (GUID, u32) {
    match codec {
        VideoCodec::H264 => (MFVideoFormat_H264, eAVEncH264VProfile_High.0 as u32),
        VideoCodec::H265 => (MFVideoFormat_HEVC, eAVEncH265VProfile_Main_420_8.0 as u32),
    }
}
impl Encoder {
    pub fn new(path: &Path, width: u32, height: u32, settings: &Settings) -> Result<Self> {
        let (mut encoder, fallback) = encoder_backend::select(settings.encoder_mode, |backend| {
            Self::create(path, width, height, settings, backend)
        })?;
        encoder.info.requested = settings.encoder_mode;
        encoder.info.fallback_reason = fallback;
        Ok(encoder)
    }
    pub fn info(&self) -> EncoderInfo {
        self.info.clone()
    }
    fn create(
        path: &Path,
        width: u32,
        height: u32,
        settings: &Settings,
        backend: EncoderMode,
    ) -> Result<Self> {
        if width < 2
            || height < 2
            || width % 2 != 0
            || height % 2 != 0
            || width > 16384
            || height > 16384
            || u64::from(width) * u64::from(height) > 33_554_432
        {
            return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                0x80070057u32 as i32,
            )));
        }
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
            let runtime = Runtime;
            let mut attrs = None;
            MFCreateAttributes(&mut attrs, 4)?;
            let attrs = attrs.unwrap();
            attrs.SetUINT32(
                &MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,
                u32::from(backend == EncoderMode::Hardware),
            )?;
            let gpu = if backend == EncoderMode::Hardware {
                Some(GpuContext::attach(&attrs)?)
            } else {
                None
            };
            attrs.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
            attrs.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
            use std::os::windows::ffi::OsStrExt;
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            let writer = MFCreateSinkWriterFromURL(PCWSTR(wide.as_ptr()), None, &attrs)?;
            let output = MFCreateMediaType()?;
            output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            let (subtype, profile) = codec_media_type(&settings.video_codec);
            output.SetGUID(&MF_MT_SUBTYPE, &subtype)?;
            output.SetUINT32(&MF_MT_MPEG2_PROFILE, profile)?;
            output.SetUINT32(&MF_MT_AVG_BITRATE, settings.bitrate)?;
            video_geometry(&output, width, height, settings.frame_rate)?;
            let video = at_stage("视频输出类型协商", writer.AddStream(&output))?;
            let input = MFCreateMediaType()?;
            input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            video_geometry(&input, width, height, settings.frame_rate)?;
            // Sink writer can reconfigure the transform when BeginWriting negotiates
            // the pipeline; supply parameters during negotiation, not only via ICodecAPI.
            let mut encoding = None;
            MFCreateAttributes(&mut encoding, 3)?;
            let encoding = encoding.unwrap();
            encoding.SetUINT32(
                &CODECAPI_AVEncCommonRateControlMode,
                if settings.rate_control == RateControl::Quality {
                    eAVEncCommonRateControlMode_Quality.0 as u32
                } else {
                    eAVEncCommonRateControlMode_CBR.0 as u32
                },
            )?;
            if settings.rate_control == RateControl::Quality {
                encoding.SetUINT32(&CODECAPI_AVEncCommonQuality, settings.effective_quality())?;
            } else {
                encoding.SetUINT32(&CODECAPI_AVEncCommonMeanBitRate, settings.bitrate)?;
            }
            at_stage(
                "视频输入类型协商",
                writer.SetInputMediaType(video, &input, &encoding),
            )?;
            // Do not silently pretend a bitrate encoder is quality-controlled.
            let mut raw = ptr::null_mut();
            writer.GetServiceForStream(video, &GUID::zeroed(), &ICodecAPI::IID, &mut raw)?;
            let codec = ICodecAPI::from_raw(raw);
            let mode = if settings.rate_control == RateControl::Quality {
                eAVEncCommonRateControlMode_Quality.0
            } else {
                eAVEncCommonRateControlMode_CBR.0
            };
            codec.SetValue(
                &CODECAPI_AVEncCommonRateControlMode,
                &VARIANT::from(mode as u32),
            )?;
            if settings.rate_control == RateControl::Quality {
                let quality = settings.effective_quality();
                codec.SetValue(&CODECAPI_AVEncCommonQuality, &VARIANT::from(quality))?;
            } else {
                codec.SetValue(
                    &CODECAPI_AVEncCommonMeanBitRate,
                    &VARIANT::from(settings.bitrate),
                )?;
            }
            let _ = codec.SetValue(
                &CODECAPI_AVEncMPVGOPSize,
                &VARIANT::from(settings.frame_rate * 2),
            );
            let audio = if settings.system_audio || settings.microphone {
                let channels = if settings.audio_channels == AudioChannels::Mono {
                    1
                } else {
                    2
                };
                let output = MFCreateMediaType()?;
                output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                let subtype = match settings.audio_format {
                    AudioFormat::Aac => MFAudioFormat_AAC,
                    AudioFormat::Mp3 => MFAudioFormat_MP3,
                    AudioFormat::Opus => MFAudioFormat_Opus,
                };
                output.SetGUID(&MF_MT_SUBTYPE, &subtype)?;
                output.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, settings.audio_sample_rate)?;
                output.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, channels)?;
                output.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                output.SetUINT32(
                    &MF_MT_AUDIO_AVG_BYTES_PER_SECOND,
                    settings.audio_bitrate * 1000 / 8,
                )?;
                let description = format!(
                    "音频编码参数（{:?} / {} kbps / {} Hz / {} 声道）",
                    settings.audio_format,
                    settings.audio_bitrate,
                    settings.audio_sample_rate,
                    channels
                );
                let stream = at_stage(&description, writer.AddStream(&output))?;
                let input = MFCreateMediaType()?;
                input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                input.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
                input.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, channels)?;
                input.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, settings.audio_sample_rate)?;
                input.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                input.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, channels * 2)?;
                input.SetUINT32(
                    &MF_MT_AUDIO_AVG_BYTES_PER_SECOND,
                    settings.audio_sample_rate * channels * 2,
                )?;
                at_stage(&description, writer.SetInputMediaType(stream, &input, None))?;
                Some(stream)
            } else {
                None
            };
            at_stage("启动音视频编码", writer.BeginWriting())?;
            let info = encoder_backend::inspect(&writer, video, subtype, backend)?;
            Ok(Self {
                writer,
                video,
                audio,
                width,
                height,
                nv12: vec![0; (width * height * 3 / 2) as usize],
                info,
                _gpu: gpu,
                _runtime: runtime,
            })
        }
    }

    pub fn video(&mut self, bgra: &[u8], time: i64, duration: i64) -> Result<()> {
        if bgra.len() != self.width as usize * self.height as usize * 4 {
            return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                0x80070057u32 as i32,
            )));
        }
        bgra_to_nv12(
            bgra,
            &mut self.nv12,
            self.width as usize,
            self.height as usize,
        );
        unsafe {
            self.writer
                .WriteSample(self.video, &sample(&self.nv12, time, duration)?)
        }
    }
    pub fn audio(&self, pcm: &[u8], time: i64, duration: i64) -> Result<()> {
        if let Some(stream) = self.audio {
            unsafe {
                self.writer
                    .WriteSample(stream, &sample(pcm, time, duration)?)?;
            }
        }
        Ok(())
    }
    pub fn finish(self) -> Result<()> {
        unsafe { self.writer.Finalize() }
    }
}

unsafe fn video_geometry(media: &IMFMediaType, width: u32, height: u32, fps: u32) -> Result<()> {
    media.SetUINT64(&MF_MT_FRAME_SIZE, pair(width, height))?;
    media.SetUINT64(&MF_MT_FRAME_RATE, pair(fps, 1))?;
    media.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
    media.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
    // CPU conversion below uses limited-range BT.709, including odd-sized inputs padded by capture.
    media.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
    media.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
    media.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
    media.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)
}

unsafe fn sample(bytes: &[u8], time: i64, duration: i64) -> Result<IMFSample> {
    let buffer = MFCreateMemoryBuffer(bytes.len() as u32)?;
    let mut data = ptr::null_mut();
    buffer.Lock(&mut data, None, None)?;
    ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len());
    buffer.Unlock()?;
    buffer.SetCurrentLength(bytes.len() as u32)?;
    let sample = MFCreateSample()?;
    sample.AddBuffer(&buffer)?;
    sample.SetSampleTime(time)?;
    sample.SetSampleDuration(duration)?;
    Ok(sample)
}

fn bgra_to_nv12(src: &[u8], dst: &mut [u8], w: usize, h: usize) {
    unsafe {
        casual_bgra_nv12(src.as_ptr(), dst.as_mut_ptr(), w as u32, h as u32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn codec_selection_changes_real_media_subtype_and_profile() {
        assert_eq!(
            codec_media_type(&VideoCodec::H264),
            (MFVideoFormat_H264, 100)
        );
        assert_eq!(codec_media_type(&VideoCodec::H265), (MFVideoFormat_HEVC, 1));
    }
    #[test]
    fn black_and_white_nv12() {
        let mut out = vec![0; 6];
        bgra_to_nv12(&[0; 16], &mut out, 2, 2);
        assert_eq!(out, vec![16, 16, 16, 16, 128, 128]);
        bgra_to_nv12(&[255; 16], &mut out, 2, 2);
        assert!(out[..4].iter().all(|v| *v >= 234));
    }
    #[test]
    fn invalid_dimensions_fail_before_native_allocation() {
        for (w, h) in [(0, 2), (2, 1), (3, 2), (16384, 16384)] {
            assert!(Encoder::new(Path::new("unused.mp4"), w, h, &Settings::default()).is_err());
        }
    }
    #[test]
    fn primary_colors_keep_bt709_chroma() {
        for (bgra, expected) in [
            ([0u8, 0, 255, 255], [63u8, 102, 240]),
            ([0, 255, 0, 255], [172, 41, 26]),
            ([255, 0, 0, 255], [32, 240, 118]),
        ] {
            let src = bgra.repeat(4);
            let mut out = vec![0; 6];
            bgra_to_nv12(&src, &mut out, 2, 2);
            for (actual, target) in [out[0], out[4], out[5]].into_iter().zip(expected) {
                assert!((i16::from(actual) - i16::from(target)).abs() <= 1);
            }
        }
    }
}
