//! Enumerate actual Media Foundation audio output media types, rather than advertising
//! every bitrate for every sample rate/channel configuration.
use super::{audio, encoder::Encoder};
use crate::settings::{AudioChannels, AudioFormat, Settings};
use serde::Serialize;
use windows::{core::Interface, Win32::Media::MediaFoundation::*};

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AudioMode {
    pub bitrate: u32,
    pub sample_rate: u32,
    pub channels: AudioChannels,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioSupport {
    pub format: AudioFormat,
    pub modes: Vec<AudioMode>,
    pub reason: Option<String>,
}
struct Runtime;
impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
        }
    }
}
// Encoder availability does not imply MP4 compatibility (notably MP3 on Windows).
// Verify one representative mode through the same muxer before advertising a format.
fn verify_mp4(format: &AudioFormat, modes: &[AudioMode]) -> windows::core::Result<()> {
    let mode = modes
        .iter()
        .min_by_key(|mode| {
            (
                u32::from(mode.sample_rate != 44100),
                u32::from(mode.channels != AudioChannels::Stereo),
                mode.bitrate.abs_diff(128),
            )
        })
        .ok_or_else(|| {
            windows::core::Error::from_hresult(windows::core::HRESULT(0xC00D36B4u32 as i32))
        })?;
    struct File(std::path::PathBuf);
    impl Drop for File {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let file = File(std::env::temp_dir().join(format!(
        "casual-audio-format-{}-{stamp}.mp4",
        std::process::id()
    )));
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file.0)
        .map_err(|error| {
            windows::core::Error::new(
                windows::core::HRESULT(0x80004005u32 as i32),
                error.to_string(),
            )
        })?;
    let mut settings = Settings::default();
    settings.audio_format = format.clone();
    settings.audio_sample_rate = mode.sample_rate;
    settings.audio_channels = mode.channels.clone();
    settings.audio_bitrate = mode.bitrate;
    let mut encoder = Encoder::new(&file.0, 320, 240, &settings)?;
    let frame = vec![90; 320 * 240 * 4];
    for i in 0..3 {
        encoder.video(&frame, i * 333_333, 333_333)?;
    }
    let channels = if mode.channels == AudioChannels::Mono {
        1
    } else {
        2
    };
    let pcm = vec![0; mode.sample_rate as usize / 10 * channels * 2];
    encoder.audio(&pcm, 0, 1_000_000)?;
    encoder.finish()
}
fn enumerate(format: AudioFormat) -> AudioSupport {
    let subtype = match format {
        AudioFormat::Aac => MFAudioFormat_AAC,
        AudioFormat::Mp3 => MFAudioFormat_MP3,
        AudioFormat::Opus => MFAudioFormat_Opus,
    };
    let result = (|| -> windows::core::Result<Vec<AudioMode>> {
        unsafe {
            let collection = MFTranscodeGetAudioOutputAvailableTypes(
                &subtype,
                MFT_ENUM_FLAG_ALL.0 as u32,
                None,
            )?;
            let mut modes = Vec::new();
            for i in 0..collection.GetElementCount()? {
                let media = collection.GetElement(i)?.cast::<IMFMediaType>()?;
                let channels = match media.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)? {
                    1 => AudioChannels::Mono,
                    2 => AudioChannels::Stereo,
                    _ => continue,
                };
                let rate = media.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?;
                let bytes = media.GetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND)?;
                let mode = AudioMode {
                    bitrate: bytes * 8 / 1000,
                    sample_rate: rate,
                    channels,
                };
                if !(16..=1000).contains(&mode.bitrate)
                    || ![22050, 32000, 44100, 48000, 96000].contains(&mode.sample_rate)
                {
                    continue;
                }
                if !modes.contains(&mode) {
                    modes.push(mode);
                }
            }
            modes.sort_by_key(|mode| {
                (
                    mode.sample_rate,
                    if mode.channels == AudioChannels::Mono {
                        1
                    } else {
                        2
                    },
                    mode.bitrate,
                )
            });
            verify_mp4(&format, &modes)?;
            Ok(modes)
        }
    })();
    match result {
        Ok(modes) => AudioSupport {
            format,
            modes,
            reason: None,
        },
        Err(error) => AudioSupport {
            format,
            modes: Vec::new(),
            reason: Some(format!("本机音频编码器或 MP4 组合不可用：{error}")),
        },
    }
}
pub fn capabilities() -> Result<Vec<AudioSupport>, String> {
    let _apartment = audio::Apartment::new()?;
    unsafe {
        MFStartup(MF_VERSION, MFSTARTUP_FULL).map_err(|e| e.to_string())?;
    }
    let _runtime = Runtime;
    Ok([AudioFormat::Aac, AudioFormat::Mp3, AudioFormat::Opus]
        .into_iter()
        .map(enumerate)
        .collect())
}
pub fn validate(settings: &Settings) -> Result<(), String> {
    if !settings.system_audio && !settings.microphone {
        return Ok(());
    }
    let available = capabilities()?;
    let support = available
        .iter()
        .find(|item| item.format == settings.audio_format)
        .ok_or("音频格式不可用。")?;
    validate_modes(settings, support)
}
fn validate_modes(settings: &Settings, support: &AudioSupport) -> Result<(), String> {
    let compatible: Vec<u32> = support
        .modes
        .iter()
        .filter(|mode| {
            mode.sample_rate == settings.audio_sample_rate
                && mode.channels == settings.audio_channels
        })
        .map(|mode| mode.bitrate)
        .collect();
    if compatible.contains(&settings.audio_bitrate) {
        return Ok(());
    }
    let description = format!(
        "{:?} / {} Hz / {}",
        settings.audio_format,
        settings.audio_sample_rate,
        if settings.audio_channels == AudioChannels::Mono {
            "单声道"
        } else {
            "立体声"
        }
    );
    if compatible.is_empty() {
        return Err(format!(
            "本机音频编码器不支持 {description}。{}请在自定义输出中选择可用参数。",
            support.reason.as_deref().unwrap_or("")
        ));
    }
    Err(format!("音频比特率不支持：{description} 无法使用 {} kbps；可用：{} kbps。请修改音频参数，视频编码器未改变。",settings.audio_bitrate,compatible.iter().map(u32::to_string).collect::<Vec<_>>().join(" / ")))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_bitrate_with_specific_supported_values() {
        let mut settings = Settings::default();
        settings.audio_bitrate = 256;
        let support = AudioSupport {
            format: AudioFormat::Aac,
            modes: [96, 128, 160, 192]
                .into_iter()
                .map(|bitrate| AudioMode {
                    bitrate,
                    sample_rate: 44100,
                    channels: AudioChannels::Stereo,
                })
                .collect(),
            reason: None,
        };
        let error = validate_modes(&settings, &support).unwrap_err();
        assert!(error.contains("256") && error.contains("96 / 128 / 160 / 192"));
        settings.audio_bitrate = 128;
        assert!(validate_modes(&settings, &support).is_ok());
        settings.audio_sample_rate = 96000;
        assert!(validate_modes(&settings, &support)
            .unwrap_err()
            .contains("96000"));
    }
}
