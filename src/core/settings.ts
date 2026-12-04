import { defaultTheme, type ThemeId } from "./themes";
export type AutoStopOptions = { mode: "disabled" | "duration" | "size" | "silence"; seconds: number; sizeMb: number; silenceSeconds: number; action: "stop" | "restart" };
export const defaultAutoStop: AutoStopOptions = { mode: "disabled", seconds: 3600, sizeMb: 6000, silenceSeconds: 30, action: "stop" };
export type CaptureMode = "screen" | "window" | "region";
export type Quality = "compact" | "balanced" | "high";
export type RateControl = "quality" | "bitrate";
export type VideoCodec = "h264" | "h265";
export const videoCodecLabels: Record<VideoCodec, string> = { h264: "H.264", h265: "H.265" };
export type EncoderMode = "auto" | "hardware" | "software";
export const encoderModeLabels: Record<EncoderMode, string> = { auto: "自动", hardware: "硬件", software: "软件" };
export type AudioFormat = "aac" | "mp3" | "opus";
export type AudioChannels = "mono" | "stereo";
export const audioBitrateOptions = [64, 96, 128, 160, 192, 256, 320] as const;
export const audioSampleRateOptions = [22050, 32000, 44100, 48000, 96000] as const;

export const frameRateRange = { min: 1, max: 240 };
export const bitrateKbpsRange = { min: 100, max: 500_000 };

export type Settings = {
  mode: CaptureMode;
  theme: ThemeId;
  systemAudio: boolean;
  microphone: boolean;
  showCursor: boolean;
  frameRate: number;
  videoCodec?: VideoCodec;
  encoderMode?: EncoderMode;
  quality: Quality;
  qualityValue?: number | null;
  rateControl: RateControl;
  bitrate: number;
  audioFormat: AudioFormat;
  audioBitrate: number;
  audioChannels: AudioChannels;
  audioSampleRate: number;
  outputDirectory: string | null;
  userPresets: UserPreset[];
  recordHotkey: string;
  pauseHotkey: string;
  hotkeyEnabled: boolean;
  pauseHotkeyEnabled: boolean;
  autoStop: AutoStopOptions;
};

export const defaultSettings: Settings = {
  mode: "screen",
  theme: defaultTheme,
  systemAudio: true,
  microphone: false,
  showCursor: true,
  frameRate: 30,
  videoCodec: "h264",
  encoderMode: "auto",
  quality: "balanced",
  qualityValue: null,
  rateControl: "quality",
  bitrate: 12_000_000,
  audioFormat: "aac",
  audioBitrate: 128,
  audioChannels: "stereo",
  audioSampleRate: 44100,
  outputDirectory: null,
  userPresets: [],
  recordHotkey: "F9",
  pauseHotkey: "F10",
  hotkeyEnabled: true,
  pauseHotkeyEnabled: true,
  autoStop: defaultAutoStop,
};

export const qualityLabels: Record<Quality, string> = {
  compact: "小体积",
  balanced: "均衡画质",
  high: "高画质",
};
export const qualityPresetValues: Record<Quality, number> = { compact: 55, balanced: 75, high: 90 };
export function qualityValueOf(params: Pick<Settings, "quality" | "qualityValue">): number {
  return params.qualityValue ?? qualityPresetValues[params.quality];
}

export const rateControlLabels: Record<RateControl, string> = {
  quality: "品质优先",
  bitrate: "码率优先",
};
export const audioFormatLabels: Record<AudioFormat, string> = { aac: "AAC", mp3: "MP3", opus: "Opus" };
export const audioChannelsLabels: Record<AudioChannels, string> = { mono: "单声道", stereo: "立体声" };
export function audioSummary(settings: Settings): string {
  return `${audioFormatLabels[settings.audioFormat]} · ${settings.audioBitrate} kbps · ${audioChannelsLabels[settings.audioChannels]} · ${settings.audioSampleRate} Hz`;
}

export function encodingSummary(settings: Settings): string {
  return settings.rateControl === "bitrate"
    ? `码率优先 · ${settings.bitrate / 1_000} kbps`
    : `品质优先 · Q${qualityValueOf(settings)}`;
}

/** Output parameters a preset captures. */
export type OutputParams = Pick<Settings, "frameRate" | "videoCodec" | "encoderMode" | "rateControl" | "quality" | "qualityValue" | "bitrate" | "audioFormat" | "audioBitrate" | "audioChannels" | "audioSampleRate">;
export type UserPreset = OutputParams & { name: string; createdAt: number };

export const shortDemoPreset: OutputParams = {
  frameRate: 30,
  videoCodec: "h265",
  encoderMode: "hardware",
  rateControl: "quality",
  quality: "compact",
  qualityValue: 25,
  bitrate: 500_000,
  audioFormat: "aac",
  audioBitrate: 96,
  audioChannels: "stereo",
  audioSampleRate: 44100,
};

export const deliveryVideoPreset: OutputParams = {
  frameRate: 50,
  videoCodec: "h265",
  encoderMode: "hardware",
  rateControl: "bitrate",
  quality: "compact",
  qualityValue: 25,
  bitrate: 4_000_000,
  audioFormat: "aac",
  audioBitrate: 128,
  audioChannels: "stereo",
  audioSampleRate: 44100,
};

export function outputParamsOf(settings: OutputParams): OutputParams {
  const { frameRate, rateControl, quality, bitrate, audioFormat, audioBitrate, audioChannels, audioSampleRate } = settings;
  return { frameRate, videoCodec: settings.videoCodec ?? "h264", encoderMode: settings.encoderMode ?? "auto", rateControl, quality, qualityValue: qualityValueOf(settings), bitrate, audioFormat, audioBitrate, audioChannels, audioSampleRate };
}

export function sameOutput(a: OutputParams, b: OutputParams): boolean {
  const normalizedA = outputParamsOf(a), normalizedB = outputParamsOf(b);
  return (Object.keys(normalizedA) as (keyof OutputParams)[]).filter(key => key !== "quality").every(key => normalizedA[key] === normalizedB[key]);
}

export function describeOutput(params: OutputParams): string {
  const video = params.rateControl === "bitrate" ? `${params.frameRate} FPS · ${params.bitrate / 1_000} kbps` : `${params.frameRate} FPS · Q${qualityValueOf(params)}`;
  return `${videoCodecLabels[params.videoCodec ?? "h264"]} · ${encoderModeLabels[params.encoderMode ?? "auto"]} · ${video} · ${audioFormatLabels[params.audioFormat]} ${params.audioBitrate} · ${params.audioSampleRate} Hz`;
}
