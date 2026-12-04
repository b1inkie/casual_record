use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum CaptureMode {
    #[default]
    Screen,
    Window,
    Region,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum RateControl {
    #[default]
    Quality,
    Bitrate,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum VideoCodec {
    #[default]
    H264,
    H265,
}
impl VideoCodec {
    pub fn label(&self) -> &'static str {
        match self {
            Self::H264 => "H.264",
            Self::H265 => "H.265",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum EncoderMode {
    #[default]
    Auto,
    Hardware,
    Software,
}
impl EncoderMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "自动",
            Self::Hardware => "硬件",
            Self::Software => "软件",
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum AudioFormat {
    #[default]
    Aac,
    Mp3,
    Opus,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum AudioChannels {
    Mono,
    #[default]
    Stereo,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Theme {
    #[default]
    Obsidian,
    Paper,
    Apollo,
    Dusk,
    Sand,
}
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Settings {
    pub mode: CaptureMode,
    pub theme: Theme,
    pub system_audio: bool,
    pub microphone: bool,
    pub show_cursor: bool,
    pub frame_rate: u32,
    #[serde(default)]
    pub video_codec: VideoCodec,
    #[serde(default)]
    pub encoder_mode: EncoderMode,
    pub quality: String,
    #[serde(default)]
    pub quality_value: Option<u32>,
    pub rate_control: RateControl,
    pub bitrate: u32,
    pub audio_format: AudioFormat,
    pub audio_bitrate: u32,
    pub audio_channels: AudioChannels,
    pub audio_sample_rate: u32,
    pub output_directory: Option<PathBuf>,
    #[serde(default)]
    pub user_presets: Vec<UserPreset>,
    pub record_hotkey: String,
    pub pause_hotkey: String,
    pub hotkey_enabled: bool,
    pub pause_hotkey_enabled: bool,
    pub auto_stop: crate::recording::auto_stop::Options,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OutputParams {
    pub frame_rate: u32,
    #[serde(default)]
    pub video_codec: VideoCodec,
    #[serde(default)]
    pub encoder_mode: EncoderMode,
    pub quality: String,
    #[serde(default)]
    pub quality_value: Option<u32>,
    pub rate_control: RateControl,
    pub bitrate: u32,
    pub audio_format: AudioFormat,
    pub audio_bitrate: u32,
    pub audio_channels: AudioChannels,
    pub audio_sample_rate: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: CaptureMode::Screen,
            theme: Theme::default(),
            system_audio: true,
            microphone: false,
            show_cursor: true,
            frame_rate: 30,
            video_codec: VideoCodec::H264,
            encoder_mode: EncoderMode::Auto,
            quality: "balanced".into(),
            quality_value: None,
            rate_control: RateControl::Quality,
            bitrate: 12_000_000,
            audio_format: AudioFormat::Aac,
            audio_bitrate: 128,
            audio_channels: AudioChannels::Stereo,
            audio_sample_rate: 44_100,
            output_directory: None,
            user_presets: Vec::new(),
            record_hotkey: "F9".into(),
            pause_hotkey: "F10".into(),
            hotkey_enabled: true,
            pause_hotkey_enabled: true,
            auto_stop: crate::recording::auto_stop::Options::default(),
        }
    }
}

impl Settings {
    pub fn effective_quality(&self) -> u32 {
        self.quality_value.unwrap_or(match self.quality.as_str() {
            "compact" => 55,
            "high" => 90,
            _ => 75,
        })
    }
    pub fn validate(&self) -> Result<(), String> {
        self.validate_output()?;
        self.auto_stop.validate()?;
        crate::hotkey::validate_pair(&self.record_hotkey, &self.pause_hotkey)?;
        if let Some(path) = &self.output_directory {
            if !path.is_absolute() {
                return Err("保存位置必须是绝对路径。".into());
            }
        }
        if self.user_presets.len() > 50 {
            return Err("用户预设最多保存 50 个。".into());
        }
        for preset in &self.user_presets {
            if preset.name.trim().is_empty() || preset.name.chars().count() > 30 {
                return Err("预设名称需为 1–30 个字符。".into());
            }
            preset.params.validate()?;
        }
        Ok(())
    }
}

impl Settings {
    fn validate_output(&self) -> Result<(), String> {
        OutputParams {
            frame_rate: self.frame_rate,
            video_codec: self.video_codec.clone(),
            encoder_mode: self.encoder_mode,
            quality: self.quality.clone(),
            quality_value: self.quality_value,
            rate_control: self.rate_control.clone(),
            bitrate: self.bitrate,
            audio_format: self.audio_format.clone(),
            audio_bitrate: self.audio_bitrate,
            audio_channels: self.audio_channels.clone(),
            audio_sample_rate: self.audio_sample_rate,
        }
        .validate()
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UserPreset {
    pub name: String,
    pub created_at: u64,
    #[serde(flatten)]
    pub params: OutputParams,
}

impl OutputParams {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=240).contains(&self.frame_rate) {
            return Err("帧率必须是 1–240 之间的整数。".into());
        }
        if !(100_000..=500_000_000).contains(&self.bitrate) {
            return Err("目标比特率必须在 100–500000 kbps 之间。".into());
        }
        if !(16..=1_000).contains(&self.audio_bitrate) {
            return Err("音频比特率必须在 16–1000 kbps 之间。".into());
        }
        if ![22_050, 32_000, 44_100, 48_000, 96_000].contains(&self.audio_sample_rate) {
            return Err("不支持的音频采样率。".into());
        }
        if !["compact", "balanced", "high"].contains(&self.quality.as_str()) {
            return Err("不支持的画质选项。".into());
        }
        if self.quality_value.is_some_and(|value| value > 100) {
            return Err("品质值必须是 0–100 之间的整数。".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encoder_modes_default_migrate_validate_and_roundtrip_with_presets() {
        let legacy: Settings =
            serde_json::from_str(r#"{"frameRate":40,"videoCodec":"h265"}"#).unwrap();
        assert_eq!(legacy.encoder_mode, EncoderMode::Auto);
        for (name, mode) in [
            ("auto", EncoderMode::Auto),
            ("hardware", EncoderMode::Hardware),
            ("software", EncoderMode::Software),
        ] {
            let mut value = serde_json::to_value(&legacy).unwrap();
            value["encoderMode"] = serde_json::json!(name);
            value["name"] = serde_json::json!("Backend preset");
            value["createdAt"] = serde_json::json!(1);
            let preset: UserPreset = serde_json::from_value(value.clone()).unwrap();
            assert_eq!(preset.params.encoder_mode, mode);
            assert!(preset.params.validate().is_ok());
            let mut saved = legacy.clone();
            saved.encoder_mode = mode;
            saved.user_presets.push(preset);
            assert!(saved.validate().is_ok());
            let serialized = serde_json::to_value(&saved).unwrap();
            assert_eq!(serialized["encoderMode"], name);
            assert_eq!(serialized["userPresets"][0]["encoderMode"], name);
            assert_eq!(
                serde_json::from_value::<Settings>(serialized).unwrap(),
                saved
            );
            value.as_object_mut().unwrap().remove("encoderMode");
            let old: UserPreset = serde_json::from_value(value).unwrap();
            assert_eq!(old.params.encoder_mode, EncoderMode::Auto);
        }
        assert!(serde_json::from_str::<Settings>(r#"{"encoderMode":"nvenc"}"#).is_err());
    }
    #[test]
    fn video_codecs_default_migrate_and_persist_in_presets() {
        let legacy: Settings = serde_json::from_str(r#"{"frameRate":40}"#).unwrap();
        assert_eq!(legacy.video_codec, VideoCodec::H264);
        for name in ["h264", "h265"] {
            let mut value = serde_json::to_value(&legacy).unwrap();
            value["videoCodec"] = serde_json::json!(name);
            let settings: Settings = serde_json::from_value(value.clone()).unwrap();
            assert!(settings.validate().is_ok());
            assert_eq!(serde_json::to_value(&settings).unwrap()["videoCodec"], name);
            let mut params = value.as_object().unwrap().clone();
            for field in [
                "mode",
                "theme",
                "systemAudio",
                "microphone",
                "showCursor",
                "outputDirectory",
                "userPresets",
                "recordHotkey",
                "pauseHotkey",
                "hotkeyEnabled",
                "pauseHotkeyEnabled",
            ] {
                params.remove(field);
            }
            params.insert("name".into(), serde_json::json!("Codec test"));
            params.insert("createdAt".into(), serde_json::json!(1));
            let preset: UserPreset =
                serde_json::from_value(serde_json::Value::Object(params.clone())).unwrap();
            assert!(preset.params.validate().is_ok());
            assert_eq!(serde_json::to_value(preset).unwrap()["videoCodec"], name);
            params.remove("videoCodec");
            let old: UserPreset =
                serde_json::from_value(serde_json::Value::Object(params)).unwrap();
            assert_eq!(old.params.video_codec, VideoCodec::H264);
        }
        assert!(serde_json::from_str::<Settings>(r#"{"videoCodec":"unknown"}"#).is_err());
    }

    #[test]
    fn quality_values_migrate_validate_and_round_trip() {
        for (name, value) in [("compact", 55), ("balanced", 75), ("high", 90)] {
            let legacy: Settings =
                serde_json::from_value(serde_json::json!({"quality":name})).unwrap();
            assert_eq!(legacy.effective_quality(), value);
        }
        for value in [0, 42, 55, 75, 90, 100] {
            let settings: Settings =
                serde_json::from_value(serde_json::json!({"quality":"high","qualityValue":value}))
                    .unwrap();
            assert!(settings.validate().is_ok());
            assert_eq!(settings.effective_quality(), value);
            let back: Settings =
                serde_json::from_value(serde_json::to_value(&settings).unwrap()).unwrap();
            assert_eq!(back, settings);
        }
        let invalid: Settings =
            serde_json::from_value(serde_json::json!({"qualityValue":101})).unwrap();
        assert!(invalid.validate().is_err());
        for value in [serde_json::json!(-1), serde_json::json!(42.5)] {
            assert!(
                serde_json::from_value::<Settings>(serde_json::json!({"qualityValue":value}))
                    .is_err()
            );
        }
    }
    #[test]
    fn hotkeys_migrate_persist_and_validate() {
        let legacy: Settings = serde_json::from_str(r#"{"frameRate":60}"#).unwrap();
        assert_eq!(legacy.record_hotkey, "F9");
        assert_eq!(legacy.pause_hotkey, "F10");
        assert!(legacy.hotkey_enabled && legacy.pause_hotkey_enabled);
        assert_eq!(Settings::default().pause_hotkey, "F10");
        // Explicit saved bindings remain user preferences, even if they match an old default.
        let saved: Settings = serde_json::from_str(r#"{"pauseHotkey":"Shift+F12"}"#).unwrap();
        assert_eq!(saved.pause_hotkey, "Shift+F12");
        assert!(saved.validate().is_ok());
        let mut custom = legacy;
        custom.record_hotkey = "Ctrl+Alt+R".into();
        custom.pause_hotkey = "Ctrl+Shift+P".into();
        custom.hotkey_enabled = false;
        assert!(custom.validate().is_ok());
        assert_eq!(
            serde_json::from_value::<Settings>(serde_json::to_value(&custom).unwrap()).unwrap(),
            custom
        );
        custom.pause_hotkey = custom.record_hotkey.clone();
        assert!(custom.validate().is_err());
        custom.pause_hotkey = "Win+R".into();
        assert!(custom.validate().is_err());
    }
    #[test]
    fn defaults_keep_the_existing_frontend_contract() {
        let settings = Settings::default();
        assert!(settings.validate().is_ok());
        let value = serde_json::to_value(settings).unwrap();
        assert_eq!(value["mode"], "screen");
        assert_eq!(value["frameRate"], 30);
        assert_eq!(value["theme"], "obsidian");
        assert_eq!(value["quality"], "balanced");
        assert_eq!(value["rateControl"], "quality");
        assert_eq!(value["bitrate"], 12_000_000);
        assert_eq!(value["systemAudio"], true);
        assert_eq!(value["microphone"], false);
        assert_eq!(value["microphone"], false);
        assert_eq!(value["audioFormat"], "aac");
        assert_eq!(value["audioBitrate"], 128);
        assert_eq!(value["audioChannels"], "stereo");
        assert_eq!(value["audioSampleRate"], 44_100);
    }

    #[test]
    fn invalid_capture_parameters_are_rejected() {
        let mut settings = Settings::default();
        settings.frame_rate = 241;
        assert!(settings.validate().is_err());
        settings.frame_rate = 30;
        settings.quality = "unknown".into();
        assert!(settings.validate().is_err());
        settings.quality = "balanced".into();
        settings.output_directory = Some(PathBuf::from("relative/Recordings"));
        assert!(settings.validate().is_err());
    }

    #[test]
    fn user_presets_are_optional_validated_and_round_trip() {
        let legacy: Settings = serde_json::from_str(r#"{"frameRate":60}"#).unwrap();
        assert!(legacy.user_presets.is_empty());

        let json = r#"{"userPresets":[{"name":"交付 / 演示","createdAt":1,"frameRate":50,"rateControl":"bitrate","quality":"balanced","bitrate":2000000,"audioFormat":"aac","audioBitrate":128,"audioChannels":"stereo","audioSampleRate":44100}]}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert!(settings.validate().is_ok());
        assert_eq!(settings.user_presets[0].params.frame_rate, 50);
        let back = serde_json::to_value(&settings).unwrap();
        assert_eq!(back["userPresets"][0]["name"], "交付 / 演示");

        let bad_name: Settings = serde_json::from_str(r#"{"userPresets":[{"name":"  ","createdAt":1,"frameRate":30,"rateControl":"quality","quality":"balanced","bitrate":12000000,"audioFormat":"aac","audioBitrate":128,"audioChannels":"stereo","audioSampleRate":44100}]}"#).unwrap();
        assert!(bad_name.validate().is_err());
        let bad_params: Settings = serde_json::from_str(r#"{"userPresets":[{"name":"坏参数","createdAt":1,"frameRate":999,"rateControl":"quality","quality":"balanced","bitrate":12000000,"audioFormat":"aac","audioBitrate":128,"audioChannels":"stereo","audioSampleRate":44100}]}"#).unwrap();
        assert!(bad_params.validate().is_err());
    }

    #[test]
    fn themes_default_for_legacy_files_and_round_trip_without_changing_output() {
        let legacy: Settings = serde_json::from_str(r#"{"frameRate":59}"#).unwrap();
        assert_eq!(legacy.theme, Theme::Obsidian);
        for name in ["obsidian", "paper", "dusk", "sand", "apollo"] {
            let json = format!(r#"{{"theme":"{name}","frameRate":59}}"#);
            let settings: Settings = serde_json::from_str(&json).unwrap();
            assert!(settings.validate().is_ok());
            assert_eq!(settings.frame_rate, 59);
            let encoded = serde_json::to_value(&settings).unwrap();
            assert_eq!(encoded["theme"], name);
            assert_eq!(
                serde_json::from_value::<Settings>(encoded).unwrap(),
                settings
            );
        }
        assert!(serde_json::from_str::<Settings>(r#"{"theme":"unknown"}"#).is_err());
    }

    #[test]
    fn arbitrary_integer_frame_rates_are_supported_within_the_range() {
        let mut settings = Settings::default();
        for frame_rate in [1, 25, 59, 120, 144, 240] {
            settings.frame_rate = frame_rate;
            assert!(settings.validate().is_ok(), "rejected {frame_rate} FPS");
        }
        settings.frame_rate = 0;
        assert!(settings.validate().is_err());
        assert!(serde_json::from_str::<Settings>(r#"{"frameRate":29.97}"#).is_err());
    }

    #[test]
    fn legacy_configuration_keeps_its_preferences_and_defaults_new_fields() {
        let settings: Settings =
            serde_json::from_str(r#"{"frameRate":60,"quality":"high","microphone":true}"#).unwrap();
        assert_eq!(settings.frame_rate, 60);
        assert_eq!(settings.quality, "high");
        assert!(settings.microphone);
        assert_eq!(settings.rate_control, RateControl::Quality);
        assert_eq!(settings.bitrate, 12_000_000);
        assert_eq!(settings.audio_format, AudioFormat::Aac);
        assert_eq!(settings.audio_bitrate, 128);
        assert_eq!(settings.audio_channels, AudioChannels::Stereo);
        assert_eq!(settings.audio_sample_rate, 44_100);
        assert!(settings.validate().is_ok());
    }

    #[test]
    fn custom_bitrates_have_explicit_bounds_and_use_bits_per_second() {
        let mut settings = Settings::default();
        settings.rate_control = RateControl::Bitrate;
        for bitrate in [100_000, 12_345_678, 500_000_000] {
            settings.bitrate = bitrate;
            assert!(settings.validate().is_ok());
        }
        for bitrate in [0, 99_999, 500_000_001] {
            settings.bitrate = bitrate;
            assert!(settings.validate().is_err());
        }
        assert!(serde_json::from_str::<Settings>(r#"{"rateControl":"unknown"}"#).is_err());
    }

    #[test]
    fn unknown_configuration_fields_are_not_silently_accepted() {
        assert!(serde_json::from_str::<Settings>(r#"{"unexpected":true}"#).is_err());
        assert!(serde_json::from_str::<Settings>(r#"{"unexpected":true}"#).is_err());
    }

    #[test]
    fn audio_parameters_have_explicit_bounds_and_reject_unknown_values() {
        let mut settings = Settings::default();
        for (bitrate, rate) in [(16, 22_050), (128, 44_100), (320, 48_000), (1_000, 96_000)] {
            settings.audio_bitrate = bitrate;
            settings.audio_sample_rate = rate;
            assert!(
                settings.validate().is_ok(),
                "rejected {bitrate} kbps @ {rate} Hz"
            );
        }
        settings = Settings::default();
        settings.audio_bitrate = 15;
        assert!(settings.validate().is_err());
        settings.audio_bitrate = 1_001;
        assert!(settings.validate().is_err());
        settings = Settings::default();
        settings.audio_sample_rate = 44_001;
        assert!(settings.validate().is_err());
        assert!(serde_json::from_str::<Settings>(r#"{"audioFormat":"flac"}"#).is_err());
        assert!(serde_json::from_str::<Settings>(r#"{"audioChannels":"quad"}"#).is_err());
        let custom: Settings = serde_json::from_str(
            r#"{"audioFormat":"opus","audioBitrate":96,"audioChannels":"mono","audioSampleRate":48000}"#,
        )
        .unwrap();
        assert_eq!(custom.audio_format, AudioFormat::Opus);
        assert_eq!(custom.audio_channels, AudioChannels::Mono);
        assert!(custom.validate().is_ok());
    }
}
