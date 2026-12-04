import { getVersion } from "@tauri-apps/api/app";
import { invoke, isTauri } from "@tauri-apps/api/core";
import type { Settings, VideoCodec, EncoderMode, AudioFormat, AudioChannels } from "../core/settings";
import { listen } from "@tauri-apps/api/event";
import type { AudioDevice, CaptureTarget, Crop, EncoderInfo, RecordingStatus, StartRequest } from "../core/recording";

export type PortableState = {
  settings: Settings;
  configPath: string;
  cachePath: string;
  defaultOutputDirectory: string;
  warning: string | null;
};

export const desktop = isTauri();

export async function loadDesktopState() {
  const [portable, version] = await Promise.all([
    invoke<PortableState>("get_portable_state"),
    getVersion(),
  ]);
  return { portable, version };
}

export function saveDesktopSettings(settings: Settings): Promise<void> {
  return invoke("save_settings", { settings });
}

export type FolderEntry = { name: string; path: string };
export type FolderListing = { path: string | null; parent: string | null; entries: FolderEntry[]; shortcuts: FolderEntry[] };
export const browseFolders = (directory: string | null) => invoke<FolderListing>("browse_folders", { directory });
export const createFolder = (directory: string, name: string) => invoke<string>("create_folder", { directory, name });

export function openOutputDirectory(directory: string): Promise<void> {
  return invoke("open_output_directory", { directory });
}

export const getRecordingStatus = () => invoke<RecordingStatus>("recording_status");
export const getRecordingTargets = () => invoke<CaptureTarget[]>("recording_targets");
export const getAudioDevices = () => invoke<AudioDevice[]>("recording_audio_devices");
export type EncoderSupport = { supported: boolean; reason: string | null; encoder?: EncoderInfo | null };
export type CodecSupport = { codec: VideoCodec; quality: EncoderSupport; bitrate: EncoderSupport };
export const getVideoCodecs = (encoderMode: EncoderMode = "auto") => invoke<CodecSupport[]>("recording_video_codecs", { encoderMode });
export type AudioMode = { bitrate: number; sampleRate: number; channels: AudioChannels };
export type AudioFormatSupport = { format: AudioFormat; modes: AudioMode[]; reason: string | null };
export const getAudioFormats = () => invoke<AudioFormatSupport[]>("recording_audio_formats");
export const startRecording = (request: StartRequest) => invoke<RecordingStatus>("recording_start", { request });
export const stopRecording = () => invoke<RecordingStatus>("recording_stop");
export const pauseRecording = () => invoke<RecordingStatus>("recording_pause");
export const pickRecordingRegion = (targetId: string) => invoke<Crop | null>("recording_pick_region", { targetId });
export const clearRecordingRegion = () => invoke<void>("recording_region_clear");
export const onRecordingRegion = (handler: (update: { targetId: string; crop: Crop | null }) => void) => listen<{targetId:string;crop:Crop|null}>("recorder-region", event => handler(event.payload));
export const pickRecordingWindow = () => invoke<CaptureTarget | null>("recording_pick_window");
export const setRecordingHotkeys = (record: string | null, pause: string | null) => invoke<void>("recording_hotkeys", { record, pause });
export const onRecordingState = (handler: (state: RecordingStatus) => void) => listen<RecordingStatus>("recorder-state", event => handler(event.payload));
export const onRecordingStart = (handler: () => void) => listen("recorder-start-request", handler);
export const onRecordingHotkeyError = (handler: (error: string) => void) => listen<string>("recorder-hotkey-error", event => handler(event.payload));
