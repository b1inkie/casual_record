import { useEffect, useRef, useState } from "react";
import { defaultSettings, type Settings } from "../core/settings";
import { isThemeId, themeStorageKey } from "../core/themes";
import {
  desktop,
  loadDesktopState,
  saveDesktopSettings,
  openOutputDirectory,
  type PortableState,
} from "../desktop/bridge";

export type SaveStatus = "loading" | "saved" | "saving" | "error" | "preview";

export function useRecorderSettings() {
  const [settings, setSettings] = useState<Settings>(defaultSettings);
  const [portable, setPortable] = useState<PortableState | null>(null);
  const [status, setStatus] = useState<SaveStatus>("loading");
  const [ready, setReady] = useState(false);
  const [error, setError] = useState("");
  const [version, setVersion] = useState("0.1.0");
  const [openingFolder, setOpeningFolder] = useState(false);
  const folderPending = useRef(false);
  const settingsRef = useRef(defaultSettings);
  const saveQueue = useRef<Promise<void>>(Promise.resolve());
  const saveRevision = useRef(0);

  useEffect(() => {
    let active = true;
    if (!desktop) {
      try {
        const theme = localStorage.getItem(themeStorageKey);
        if (isThemeId(theme)) {
          const initial = { ...defaultSettings, theme };
          settingsRef.current = initial;
          setSettings(initial);
        }
      } catch { /* Browser previews may disable local storage; switching still works in memory. */ }
      setStatus("preview");
      setReady(true);
      return;
    }
    loadDesktopState()
      .then(({ portable: data, version: appVersion }) => {
        if (!active) return;
        const loaded = { ...defaultSettings, ...data.settings };
        settingsRef.current = loaded;
        setSettings(loaded);
        setPortable(data);
        setVersion(appVersion);
        setStatus("saved");
        setReady(true);
      })
      .catch((reason: unknown) => {
        if (!active) return;
        setStatus("error");
        setError(`无法加载便携配置：${String(reason)}`);
      });
    return () => { active = false; };
  }, []);

  function update(patch: Partial<Settings>) {
    if (!ready) return;
    const next = { ...settingsRef.current, ...patch };
    settingsRef.current = next;
    setSettings(next);
    setError("");
    if (!desktop) {
      if (patch.theme !== undefined) {
        try { localStorage.setItem(themeStorageKey, next.theme); }
        catch { setError("主题已切换，但浏览器禁止保存本地偏好；刷新后可能恢复默认。"); }
      }
      return;
    }
    const revision = ++saveRevision.current;
    setStatus("saving");
    saveQueue.current = saveQueue.current.then(async () => {
      try {
        await saveDesktopSettings(next);
        if (revision === saveRevision.current) setStatus("saved");
      } catch (reason) {
        if (revision === saveRevision.current) {
          setStatus("error");
          setError(String(reason));
        }
      }
    });
  }

  async function openFolder(targetDirectory?: string) {
    if (!desktop || !ready || folderPending.current) return;
    const directory = targetDirectory ?? settingsRef.current.outputDirectory ?? portable?.defaultOutputDirectory;
    if (!directory) { setError("无法确定保存位置，请先选择文件夹。"); return; }
    folderPending.current = true; setOpeningFolder(true); setError("");
    try { await openOutputDirectory(directory); }
    catch (reason) { setError(`无法打开文件夹：${String(reason)}`); }
    finally { folderPending.current = false; setOpeningFolder(false); }
  }
  return { settings, portable, status, ready, error, version, desktop, update, openFolder, openingFolder };
}
