use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    #[default]
    Disabled,
    Duration,
    Size,
    Silence,
}
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    #[default]
    Stop,
    Restart,
}
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Options {
    pub mode: Mode,
    pub seconds: u32,
    pub size_mb: u32,
    pub silence_seconds: u32,
    pub action: Action,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            mode: Mode::Disabled,
            seconds: 3600,
            size_mb: 6000,
            silence_seconds: 30,
            action: Action::Stop,
        }
    }
}
impl Options {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=604800).contains(&self.seconds) {
            return Err("最长录制时长需为 1 秒至 168 小时。".into());
        }
        if !(1..=1_000_000).contains(&self.size_mb) {
            return Err("最大文件大小需为 1–1000000 MB。".into());
        }
        if !(1..=3600).contains(&self.silence_seconds) {
            return Err("持续静默时间需为 1–3600 秒。".into());
        }
        Ok(())
    }
}
#[derive(Default)]
pub struct Silence {
    frames: u64,
}
impl Silence {
    // -50 dBFS peak threshold. All channels must be quiet; nonzero mic noise is allowed.
    pub fn observe(&mut self, pcm: &[u8], channels: u32) {
        for frame in pcm.chunks_exact(channels as usize * 2) {
            if frame
                .chunks_exact(2)
                .all(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs() <= 104)
            {
                self.frames += 1;
            } else {
                self.frames = 0;
            }
        }
    }
    pub fn reset(&mut self) {
        self.frames = 0;
    }
    pub fn reached(&self, rate: u32, seconds: u32) -> bool {
        self.frames >= u64::from(rate) * u64::from(seconds)
    }
}
pub fn reason(
    options: &Options,
    elapsed: Duration,
    bytes: Option<u64>,
    silence: &Silence,
    rate: u32,
) -> Option<&'static str> {
    match options.mode {
        Mode::Disabled => None,
        Mode::Duration if elapsed >= Duration::from_secs(options.seconds as u64) => {
            Some("已达到最长录制时长")
        }
        Mode::Size if bytes.is_some_and(|n| n >= u64::from(options.size_mb) * 1_000_000) => {
            Some("已达到最大文件大小")
        }
        Mode::Silence if silence.reached(rate, options.silence_seconds) => {
            Some("已达到持续静默时间")
        }
        _ => None,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_and_invalid_values() {
        assert_eq!(
            serde_json::from_str::<Options>("{}").unwrap(),
            Options::default()
        );
        let mut o = Options::default();
        o.seconds = 0;
        assert!(o.validate().is_err());
        o.seconds = 3600;
        o.size_mb = 0;
        assert!(o.validate().is_err());
        o.size_mb = 6000;
        o.silence_seconds = 3601;
        assert!(o.validate().is_err());
    }
    #[test]
    fn exact_boundaries_and_unknown_size() {
        let mut o = Options::default();
        let s = Silence::default();
        assert!(reason(&o, Duration::from_secs(99999), Some(u64::MAX), &s, 44100).is_none());
        o.mode = Mode::Duration;
        assert!(reason(&o, Duration::from_secs(3599), None, &s, 44100).is_none());
        assert!(reason(&o, Duration::from_secs(3600), None, &s, 44100).is_some());
        o.mode = Mode::Size;
        o.size_mb = 1;
        assert!(reason(&o, Duration::ZERO, None, &s, 44100).is_none());
        assert!(reason(&o, Duration::ZERO, Some(999999), &s, 44100).is_none());
        assert!(reason(&o, Duration::ZERO, Some(1000000), &s, 44100).is_some());
    }
    #[test]
    fn silence_requires_all_channels_and_resets_on_sound() {
        let mut s = Silence::default();
        s.observe(&vec![0; 400], 2);
        assert!(s.reached(100, 1));
        s.observe(&[0, 0, 255, 127], 2);
        assert!(!s.reached(100, 1));
        s.observe(&vec![0; 396], 2);
        assert!(!s.reached(100, 1));
        s.observe(&[1, 0, 104, 0], 2);
        assert!(s.reached(100, 1));
        s.reset();
        assert!(!s.reached(100, 1));
        s.observe(&i16::MIN.to_le_bytes(), 1);
        assert!(!s.reached(100, 1));
    }
}
