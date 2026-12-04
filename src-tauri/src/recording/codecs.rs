//! Probe the same encoder path used by recording, with owned synthetic frames only.
use super::{audio, encoder::Encoder, encoder_backend::EncoderInfo};
use crate::settings::{EncoderMode, RateControl, Settings, VideoCodec};
use serde::Serialize;
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeSupport {
    pub supported: bool,
    pub reason: Option<String>,
    pub encoder: Option<EncoderInfo>,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CodecSupport {
    pub codec: VideoCodec,
    pub quality: ModeSupport,
    pub bitrate: ModeSupport,
}
struct ProbeFile(PathBuf);
impl Drop for ProbeFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn probe(codec: VideoCodec, mode: RateControl, encoder_mode: EncoderMode) -> ModeSupport {
    let label = codec.label();
    let result = (|| -> Result<EncoderInfo, String> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("casual-codec-{}-{stamp}.mp4", std::process::id()));
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| e.to_string())?;
        let file = ProbeFile(path);
        let mut settings = Settings::default();
        settings.video_codec = codec;
        settings.rate_control = mode;
        settings.encoder_mode = encoder_mode;
        settings.system_audio = false;
        settings.microphone = false;
        settings.bitrate = 1_000_000;
        let mut encoder = Encoder::new(&file.0, 320, 240, &settings).map_err(|e| e.to_string())?;
        let frame = vec![90; 320 * 240 * 4];
        for i in 0..3 {
            encoder
                .video(&frame, i * 333_333, 333_333)
                .map_err(|e| e.to_string())?;
        }
        let info = encoder.info();
        encoder.finish().map_err(|e| e.to_string())?;
        Ok(info)
    })();
    match result {
        Ok(info) => ModeSupport {
            supported: true,
            reason: None,
            encoder: Some(info),
        },
        Err(error) => ModeSupport {
            supported: false,
            encoder: None,
            reason: Some(format!(
                "本机 {} {} 或所选策略不可用：{error}",
                label,
                encoder_mode.label()
            )),
        },
    }
}
#[cfg(test)]
pub fn capabilities() -> Result<Vec<CodecSupport>, String> {
    capabilities_for(EncoderMode::Auto)
}
pub fn capabilities_for(encoder_mode: EncoderMode) -> Result<Vec<CodecSupport>, String> {
    let _apartment = audio::Apartment::new()?;
    Ok([VideoCodec::H264, VideoCodec::H265]
        .into_iter()
        .map(|codec| CodecSupport {
            quality: probe(codec.clone(), RateControl::Quality, encoder_mode),
            bitrate: probe(codec.clone(), RateControl::Bitrate, encoder_mode),
            codec,
        })
        .collect())
}
