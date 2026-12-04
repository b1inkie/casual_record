use crate::settings::{AudioChannels, Settings};
use serde::Serialize;
use std::collections::VecDeque;
use wasapi::{
    AudioCaptureClient, AudioClient, DeviceEnumerator, Direction, SampleType, StreamMode,
    WaveFormat,
};

pub struct Apartment;
impl Apartment {
    pub fn new() -> Result<Self, String> {
        wasapi::initialize_mta().ok().map_err(|e| e.to_string())?;
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            wasapi::deinitialize();
        }
    }
}
unsafe extern "C" {
    fn casual_clock_hns() -> u64;
}
#[derive(Default)]
struct Timeline {
    queue: VecDeque<i16>,
    start: u64,
}
impl Timeline {
    fn insert(&mut self, at: i64, pcm: &[u8], channels: usize, rate: u32) -> Result<(), String> {
        let first_sample = i128::from(at) * channels as i128;
        let mut skip = (i128::from(self.start) - first_sample)
            .max(0)
            .min(pcm.len() as i128 / 2) as usize;
        if skip >= pcm.len() / 2 {
            return Ok(());
        }
        let at = (first_sample + skip as i128).max(self.start as i128) as u64;
        let end = self.start + self.queue.len() as u64;
        if at > end {
            let gap = (at - end) as usize;
            if gap > rate as usize * channels * 2 {
                return Err("音频时间戳发生过大跳变，已停止以避免不同步。".into());
            }
            self.queue.resize(self.queue.len() + gap, 0);
        } else {
            skip += ((end - at) as usize).min(pcm.len() / 2 - skip);
        }
        for bytes in pcm[skip * 2..].chunks_exact(2) {
            self.queue
                .push_back(i16::from_le_bytes([bytes[0], bytes[1]]));
        }
        Ok(())
    }
    fn pop(&mut self) -> i32 {
        self.start += 1;
        self.queue.pop_front().unwrap_or(0) as i32
    }
    fn reset(&mut self, frame: u64, channels: usize) {
        self.queue.clear();
        self.start = frame * channels as u64;
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub input: bool,
}

pub fn devices() -> Result<Vec<AudioDevice>, String> {
    let _apartment = Apartment::new()?;
    let enumerator = DeviceEnumerator::new().map_err(|e| e.to_string())?;
    let mut result = Vec::new();
    for (direction, input) in [(Direction::Render, false), (Direction::Capture, true)] {
        let collection = enumerator
            .get_device_collection(direction)
            .map_err(|e| e.to_string())?;
        for i in 0..collection.get_nbr_devices().map_err(|e| e.to_string())? {
            if let Ok(device) = collection.get_device_at_index(i) {
                result.push(AudioDevice {
                    id: device.get_id().map_err(|e| e.to_string())?,
                    name: device
                        .get_friendlyname()
                        .unwrap_or_else(|_| "音频设备".into()),
                    input,
                });
            }
        }
    }
    Ok(result)
}

struct Source {
    client: AudioClient,
    capture: AudioCaptureClient,
    timeline: Timeline,
    rate: u32,
    channels: usize,
    scratch: Vec<u8>,
}
impl Source {
    fn new(
        id: Option<&str>,
        direction: Direction,
        rate: u32,
        channels: u32,
    ) -> Result<Self, String> {
        let enumerator = DeviceEnumerator::new().map_err(|e| e.to_string())?;
        let device = match id.filter(|id| *id != "default") {
            Some(id) => enumerator.get_device(id),
            None => enumerator.get_default_device(direction),
        }
        .map_err(|e| format!("无法打开音频设备：{e}"))?;
        if device.get_direction() != direction {
            return Err("音频设备类型不匹配，请重新选择输入/输出设备。".into());
        }
        let mut client = device.get_iaudioclient().map_err(|e| e.to_string())?;
        let format = WaveFormat::new(
            16,
            16,
            SampleType::Int,
            rate as usize,
            channels as usize,
            None,
        );
        client
            .initialize_client(
                &format,
                Direction::Capture,
                StreamMode::PollingShared {
                    autoconvert: true,
                    buffer_duration_hns: 1_000_000,
                },
                None,
            )
            .map_err(|e| format!("设备不支持所选音频采样参数：{e}"))?;
        let capture = client.get_audiocaptureclient().map_err(|e| e.to_string())?;
        client.start_stream().map_err(|e| e.to_string())?;
        Ok(Self {
            client,
            capture,
            timeline: Timeline::default(),
            rate,
            channels: channels as usize,
            scratch: Vec::new(),
        })
    }
    fn poll(&mut self, origin: u64, frame: u64, discard: bool) -> Result<(), String> {
        while let Some(count) = self
            .capture
            .get_next_packet_size()
            .map_err(|e| e.to_string())?
            .filter(|count| *count > 0)
        {
            self.scratch.resize(count as usize * self.channels * 2, 0);
            let (count, info) = self
                .capture
                .read_from_device(&mut self.scratch)
                .map_err(|e| format!("音频设备已断开：{e}"))?;
            if discard {
                continue;
            }
            let timestamp = if info.flags.timestamp_error {
                unsafe { casual_clock_hns() }
                    .saturating_sub(count as u64 * 10_000_000 / self.rate as u64)
            } else {
                info.timestamp
            };
            let sample_frame = ((i128::from(timestamp) - i128::from(origin))
                * i128::from(self.rate)
                / 10_000_000) as i64;
            self.timeline.insert(
                sample_frame,
                &self.scratch[..count as usize * self.channels * 2],
                self.channels,
                self.rate,
            )?;
        }
        if discard {
            self.timeline.reset(frame, self.channels);
        }
        Ok(())
    }
}
impl Drop for Source {
    fn drop(&mut self) {
        let _ = self.client.stop_stream();
    }
}

pub struct Audio {
    sources: Vec<Source>,
    pub rate: u32,
    pub channels: u32,
    pub frames: u64,
    origin: u64,
}
impl Audio {
    pub fn new(
        settings: &Settings,
        output: Option<&str>,
        input: Option<&str>,
    ) -> Result<Self, String> {
        let rate = settings.audio_sample_rate;
        let channels = if settings.audio_channels == AudioChannels::Mono {
            1
        } else {
            2
        };
        let mut sources = Vec::new();
        if settings.system_audio {
            sources.push(Source::new(output, Direction::Render, rate, channels)?);
        }
        if settings.microphone {
            sources.push(Source::new(input, Direction::Capture, rate, channels)?);
        }
        Ok(Self {
            sources,
            rate,
            channels,
            frames: 0,
            origin: unsafe { casual_clock_hns() },
        })
    }
    pub fn enabled(&self) -> bool {
        !self.sources.is_empty()
    }
    pub fn align(&mut self, elapsed: std::time::Duration) {
        self.origin =
            unsafe { casual_clock_hns() }.saturating_sub((elapsed.as_nanos() / 100) as u64);
        for source in &mut self.sources {
            source.timeline.reset(self.frames, self.channels as usize);
        }
    }
    pub fn poll(&mut self, discard: bool) -> Result<(), String> {
        for source in &mut self.sources {
            source.poll(self.origin, self.frames, discard)?;
            if source.timeline.queue.len() > self.rate as usize * self.channels as usize * 2 {
                return Err("音频编码跟不上采集速度，已停止以避免音画不同步。".into());
            }
        }
        Ok(())
    }
    pub fn chunk(&mut self, frames: usize) -> Vec<u8> {
        let count = frames * self.channels as usize;
        let mut pcm = Vec::with_capacity(count * 2);
        for _ in 0..count {
            let mut sample = 0i32;
            for source in &mut self.sources {
                sample += source.timeline.pop();
            }
            pcm.extend_from_slice(
                &(sample.clamp(i16::MIN as i32, i16::MAX as i32) as i16).to_le_bytes(),
            );
        }
        self.frames += frames as u64;
        pcm
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sparse_packets_preserve_silence_and_timestamps() {
        let mut t = Timeline::default();
        t.insert(3, &[1, 0, 2, 0], 1, 44100).unwrap();
        assert_eq!(
            (0..5).map(|_| t.pop()).collect::<Vec<_>>(),
            vec![0, 0, 0, 1, 2]
        );
    }
    #[test]
    fn late_packets_are_trimmed_not_shifted() {
        let mut t = Timeline::default();
        for _ in 0..3 {
            t.pop();
        }
        t.insert(1, &[1, 0, 2, 0, 3, 0, 4, 0], 1, 44100).unwrap();
        assert_eq!((t.pop(), t.pop()), (3, 4));
    }
    #[test]
    fn pause_reset_discards_old_audio() {
        let mut t = Timeline::default();
        t.insert(0, &[1, 0, 2, 0], 1, 44100).unwrap();
        t.reset(8, 2);
        assert_eq!(t.start, 16);
        assert_eq!(t.pop(), 0);
    }
    #[test]
    fn large_clock_jump_is_rejected() {
        assert!(Timeline::default()
            .insert(441000, &[1, 0], 1, 44100)
            .is_err());
    }
}
