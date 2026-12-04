import type { EncoderMode, Settings } from "./settings";
export type EncoderInfo = { name: string; hardware: boolean; clsid: string | null; requested: EncoderMode; fallbackReason: string | null };

export type RecordingPhase = "idle" | "starting" | "recording" | "paused" | "stopping" | "error";
export type RecordingStatus = {
  phase: RecordingPhase;
  elapsedMs: number;
  frames: number;
  fileSizeBytes: number | null;
  output: string | null;
  error: string | null;
  target: string | null;
  revision: number;
  stopReason?: string | null;
  segmentIndex?: number;
  encoder?: EncoderInfo | null;
};
export type CaptureTarget = { id: string; kind: "screen" | "window"; name: string; width: number; height: number; x: number; y: number };
export type AudioDevice = { id: string; name: string; input: boolean };
export type Crop = { x: number; y: number; width: number; height: number };
export type StartRequest = { settings: Settings; targetId: string; crop: Crop | null; outputDevice: string; inputDevice: string };
export const idleRecording: RecordingStatus = { phase: "idle", elapsedMs: 0, frames: 0, fileSizeBytes: null, output: null, error: null, target: null, revision: 0 };
export const phaseLabels: Record<RecordingPhase, string> = { idle: "准备录制", starting: "正在启动采集", recording: "正在录制", paused: "录制已暂停", stopping: "正在保存，请稍候", error: "录制失败" };
export function recordingActive(status: RecordingStatus): boolean { return ["starting", "recording", "paused", "stopping"].includes(status.phase); }
export function formatDuration(ms: number): string {
  const seconds = Math.floor(Math.max(0, ms) / 1000);
  return [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60].map(n => String(n).padStart(2, "0")).join(":");
}

/** Decimal file units match the bitrate/size budgets used by the output settings. */
export function formatFileSize(bytes: number | null | undefined): string {
  if (bytes == null || !Number.isFinite(bytes) || bytes < 0) return "—";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes, unit = 0;
  while (value >= 1000 && unit < units.length - 1) { value /= 1000; ++unit; }
  if (unit > 0 && Math.round(value * 100) / 100 >= 1000 && unit < units.length - 1) { value /= 1000; ++unit; }
  return `${unit === 0 ? Math.floor(value) : value.toFixed(2)} ${units[unit]}`;
}
