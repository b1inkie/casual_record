import { defaultTheme, type ThemeId } from "./themes";
export type CaptureMode = "screen" | "window" | "region";
export type Quality = "compact" | "balanced" | "high";
export type RateControl = "quality" | "bitrate";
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
  quality: Quality;
  rateControl: RateControl;
  bitrate: number;
  audioFormat: AudioFormat;
  audioBitrate: number;
  audioChannels: AudioChannels;
  audioSampleRate: number;
  outputDirectory: string | null;
  userPresets: UserPreset[];
};

export const defaultSettings: Settings = {
  mode: "screen",
  theme: defaultTheme,
  systemAudio: true,
  microphone: false,
  showCursor: true,
  frameRate: 30,
  quality: "balanced",
  rateControl: "quality",
  bitrate: 12_000_000,
  audioFormat: "aac",
  audioBitrate: 128,
  audioChannels: "stereo",
  audioSampleRate: 44100,
  outputDirectory: null,
  userPresets: [],
};

export const qualityLabels: Record<Quality, string> = {
  compact: "小体积",
  balanced: "均衡画质",
  high: "高画质",
};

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
    : `品质优先 · ${qualityLabels[settings.quality]}`;
}

/** Output parameters a preset captures. */
export type OutputParams = Pick<Settings, "frameRate" | "rateControl" | "quality" | "bitrate" | "audioFormat" | "audioBitrate" | "audioChannels" | "audioSampleRate">;
export type UserPreset = OutputParams & { name: string; createdAt: number };

export const deliveryPreset: OutputParams = {
  frameRate: 50,
  rateControl: "bitrate",
  quality: "balanced",
  bitrate: 2_000_000,
  audioFormat: "aac",
  audioBitrate: 128,
  audioChannels: "stereo",
  audioSampleRate: 44100,
};

export function outputParamsOf(settings: Settings): OutputParams {
  const { frameRate, rateControl, quality, bitrate, audioFormat, audioBitrate, audioChannels, audioSampleRate } = settings;
  return { frameRate, rateControl, quality, bitrate, audioFormat, audioBitrate, audioChannels, audioSampleRate };
}

export function sameOutput(a: OutputParams, b: OutputParams): boolean {
  return (Object.keys(a) as (keyof OutputParams)[]).every(key => a[key] === b[key]);
}

export function describeOutput(params: OutputParams): string {
  const video = params.rateControl === "bitrate" ? `${params.frameRate} FPS · ${params.bitrate / 1_000} kbps` : `${params.frameRate} FPS · ${qualityLabels[params.quality]}`;
  return `${video} · ${audioFormatLabels[params.audioFormat]} ${params.audioBitrate} · ${params.audioSampleRate} Hz`;
}
