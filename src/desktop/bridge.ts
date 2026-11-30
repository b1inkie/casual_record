import { getVersion } from "@tauri-apps/api/app";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type { Settings } from "../core/settings";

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

export async function chooseOutputDirectory(defaultPath: string | null): Promise<string | null> {
  const selected = await open({
    directory: true,
    multiple: false,
    title: "选择录制文件保存位置",
    defaultPath: defaultPath ?? undefined,
  });
  return typeof selected === "string" ? selected : null;
}
