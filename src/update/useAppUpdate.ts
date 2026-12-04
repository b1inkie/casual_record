import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { desktop } from "../desktop/bridge";

export type UpdateStatus = {
  phase: "idle" | "checking" | "current" | "available" | "downloading" | "verifying" | "installing" | "error";
  version: string | null;
  notes: string | null;
  publishedAt: string | null;
  downloaded: number;
  total: number;
  error: string | null;
  installing: boolean;
  canInstall: boolean;
  revision: number;
};
const initial: UpdateStatus = { phase: "idle", version: null, notes: null, publishedAt: null, downloaded: 0, total: 0, error: null, installing: false, canInstall: false, revision: 0 };
export const updateBusy = (status: UpdateStatus) => ["checking", "downloading", "verifying", "installing"].includes(status.phase);

export function useAppUpdate() {
  const [status, setStatus] = useState(initial);
  const active = useRef(false);
  const checking = useRef(false);
  const apply = useCallback((value: UpdateStatus) => {
    if (!active.current || !value || typeof value.revision !== "number") return;
    setStatus(previous => value.revision >= previous.revision ? value : previous);
  }, []);
  const check = useCallback(async () => {
    if (!desktop || checking.current) return;
    checking.current = true;
    setStatus(previous => ({ ...previous, phase: "checking", error: null }));
    try { apply(await invoke<UpdateStatus>("check_for_updates")); }
    catch (reason) { if (active.current) setStatus(previous => ({ ...previous, phase: "error", error: String(reason) })); }
    finally { checking.current = false; }
  }, [apply]);
  useEffect(() => {
    active.current = true;
    if (!desktop) return () => { active.current = false; };
    const subscriber = listen<UpdateStatus>("app-update", event => apply(event.payload));
    void invoke<UpdateStatus>("update_status").then(apply).catch(() => {});
    // Avoid delaying startup/recording. Recheck every six hours without stealing focus.
    const first = window.setTimeout(() => void check(), 3000);
    const timer = window.setInterval(() => void check(), 6 * 60 * 60 * 1000);
    return () => { active.current = false; window.clearTimeout(first); window.clearInterval(timer); void subscriber.then(unlisten => unlisten()).catch(() => {}); };
  }, [apply, check]);
  async function install() {
    if (!desktop || status.installing) return;
    setStatus(previous => ({ ...previous, phase: "downloading", installing: true, error: null }));
    try { await invoke<void>("install_update"); }
    catch (reason) { if (active.current) setStatus(previous => ({ ...previous, phase: "error", installing: false, error: String(reason) })); }
  }
  async function openRepository() {
    if (desktop) await invoke("open_project_page");
    else window.open("https://github.com/b1inkie/casual_record", "_blank", "noopener,noreferrer");
  }
  return { status, check, install, openRepository, available: !!status.version, busy: updateBusy(status) };
}
export type AppUpdateController = ReturnType<typeof useAppUpdate>;
