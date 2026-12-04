//! One independently playable MP4 segment; capture and audio devices outlive it.
use super::{encoder::Encoder, recording_file_size};
use crate::settings::Settings;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
pub struct Segment {
    encoder: Option<Encoder>,
    pub partial: PathBuf,
    final_path: PathBuf,
    video_origin: i64,
    audio_origin: i64,
}
impl Segment {
    pub fn new(
        output: &Path,
        width: u32,
        height: u32,
        settings: &Settings,
        video_origin: i64,
        audio_origin: i64,
    ) -> Result<Self, String> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let partial = output.join(format!("CasualRecord-{stamp}.partial.mp4"));
        let final_path = output.join(format!("CasualRecord-{stamp}.mp4"));
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&partial)
            .map_err(|e| format!("保存位置不可写：{e}"))?;
        let encoder = match Encoder::new(&partial, width, height, settings) {
            Ok(encoder) => encoder,
            Err(error) => {
                if recording_file_size(&partial) == Some(0) {
                    let _ = fs::remove_file(&partial);
                }
                return Err(format!(
                    "{} 编码器无法创建分段文件：{error}（临时文件：{}）",
                    settings.video_codec.label(),
                    partial.display()
                ));
            }
        };
        Ok(Self {
            encoder: Some(encoder),
            partial,
            final_path,
            video_origin,
            audio_origin,
        })
    }
    pub fn encoder_info(&self) -> super::encoder_backend::EncoderInfo {
        self.encoder
            .as_ref()
            .expect("active segment has an encoder")
            .info()
    }
    pub fn video(&mut self, data: &[u8], time: i64, duration: i64) -> Result<(), String> {
        self.encoder
            .as_mut()
            .ok_or("分段编码器已关闭")?
            .video(data, time - self.video_origin, duration)
            .map_err(|e| format!("视频编码失败：{e}"))
    }
    pub fn audio(&self, data: &[u8], time: i64, duration: i64) -> Result<(), String> {
        self.encoder
            .as_ref()
            .ok_or("分段编码器已关闭")?
            .audio(data, time - self.audio_origin, duration)
            .map_err(|e| format!("音频编码失败：{e}"))
    }
    pub fn size(&self) -> Option<u64> {
        recording_file_size(&self.partial)
    }
    pub fn finish(mut self) -> Result<PathBuf, String> {
        self.encoder
            .take()
            .ok_or("分段已经保存")?
            .finish()
            .map_err(|e| format!("MP4 保存失败：{e}，临时文件：{}", self.partial.display()))?;
        fs::rename(&self.partial, &self.final_path).map_err(|e| {
            format!(
                "录像已编码但重命名失败：{e}，文件保留在 {}",
                self.partial.display()
            )
        })?;
        Ok(self.final_path.clone())
    }
}
impl Drop for Segment {
    fn drop(&mut self) {
        // On capture failure still finalize the recoverable portion. Never delete content.
        if let Some(encoder) = self.encoder.take() {
            let _ = encoder.finish();
        }
        if recording_file_size(&self.partial) == Some(0) {
            let _ = fs::remove_file(&self.partial);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "native synthetic segment encoding; writes no user screen/audio"]
    fn synthetic_segments_are_independent() {
        let _apartment = super::super::audio::Apartment::new().unwrap();
        let output = std::env::temp_dir().join(format!("casual-segments-{}", std::process::id()));
        fs::create_dir_all(&output).unwrap();
        let mut settings = Settings::default();
        settings.system_audio = false;
        settings.microphone = false;
        let frame = vec![0; 320 * 240 * 4];
        for origin in [0, 10_000_000] {
            let mut s = Segment::new(&output, 320, 240, &settings, origin, origin).unwrap();
            for i in 0..30 {
                s.video(&frame, origin + i * 333333, 333333).unwrap();
            }
            let path = s.finish().unwrap();
            assert!(fs::metadata(path).unwrap().len() > 100);
        }
        assert_eq!(fs::read_dir(&output).unwrap().count(), 2);
        fs::remove_dir_all(output).unwrap();
    }
}
