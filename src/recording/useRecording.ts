import { useCallback, useEffect, useRef, useState } from "react";
import type { Settings } from "../core/settings";
import { idleRecording, recordingActive, type AudioDevice, type CaptureTarget, type Crop, type RecordingStatus } from "../core/recording";
import * as bridge from "../desktop/bridge";

export function useRecording(settings: Settings, ready: boolean) {
  const [status, setStatus] = useState(idleRecording);
  const [targets, setTargets] = useState<CaptureTarget[]>([]);
  const [devices, setDevices] = useState<AudioDevice[]>([]);
  const [targetId, setTargetId] = useState("");
  const [crop, setCrop] = useState<Crop | null>(null);
  const [outputDevice, setOutputDevice] = useState("default");
  const [inputDevice, setInputDevice] = useState("default");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [hotkeyEditing, setHotkeyEditing] = useState(false);
  const [hotkeyCaptureReady, setHotkeyCaptureReady] = useState(false);
  const hotkeyQueue = useRef<Promise<unknown>>(Promise.resolve());
  function configureHotkeys(record: string | null, pause: string | null): Promise<void> {
    const task = hotkeyQueue.current.catch(() => {}).then(() => bridge.desktop ? bridge.setRecordingHotkeys(record, pause) : undefined);
    hotkeyQueue.current = task;
    return task;
  }
  const statusRef = useRef(status);
  statusRef.current = status;
  const startRef = useRef<() => void>(() => {});
  const mounted = useRef(false);
  const epoch = useRef(0);
  const previousMode = useRef(settings.mode);
  const targetRef = useRef(targetId);
  const modeRef = useRef(settings.mode);
  targetRef.current = targetId;
  modeRef.current = settings.mode;
  const pendingAction = useRef(false);
  const regionClear = useRef<Promise<void>>(Promise.resolve());
  const clearNativeRegion = useCallback(() => {
    const task = regionClear.current.catch(() => {}).then(() => bridge.desktop ? bridge.clearRecordingRegion() : undefined);
    regionClear.current = task.catch(() => {});
    return task;
  }, []);

  const accept = useCallback((state: RecordingStatus) => {
    if (!mounted.current) return;
    setStatus(previous => state.revision >= previous.revision ? state : previous);
  }, []);

  const refresh = useCallback(async () => {
    if (!bridge.desktop) return;
    const id = ++epoch.current;
    try {
      const list = await bridge.getRecordingTargets();
      if (mounted.current && id === epoch.current) setTargets(list);
    } catch (reason) { if (mounted.current) setError(String(reason)); }
  }, []);

  useEffect(() => {
    mounted.current = true;
    if (!bridge.desktop) return () => { mounted.current = false; };
    const unsubscribers = [bridge.onRecordingState(accept), bridge.onRecordingStart(() => startRef.current()), bridge.onRecordingHotkeyError(setError), bridge.onRecordingRegion(({targetId:id,crop}) => {if(mounted.current&&!recordingActive(statusRef.current)&&modeRef.current==="region"&&targetRef.current===id)setCrop(crop);})];
    // Subscribe first, then read the snapshot; monotonic revisions reject stale responses.
    void Promise.all(unsubscribers).then(() => bridge.getRecordingStatus()).then(accept).catch(reason => { if (mounted.current) setError(String(reason)); });
    void refresh();
    void bridge.getAudioDevices().then(list => { if (mounted.current) setDevices(list); }).catch(reason => { if (mounted.current) setError(`无法枚举音频设备：${String(reason)}`); });
    return () => { mounted.current = false; for (const subscriber of unsubscribers) void subscriber.then(unlisten => unlisten()).catch(() => {}); };
  }, [accept, refresh]);

  useEffect(() => {
    if (previousMode.current !== settings.mode) {
      setCrop(null);
      if (previousMode.current === "region" && settings.mode !== "region") void clearNativeRegion().catch(reason=>setError(String(reason)));
      previousMode.current = settings.mode;
    }
    const matching = targets.filter(target => target.kind === (settings.mode === "window" ? "window" : "screen"));
    if (!matching.some(target => target.id === targetId)) {
      setTargetId(matching[0]?.id ?? "");
      setCrop(null);
      if (bridge.desktop) void clearNativeRegion().catch(reason=>setError(String(reason)));
    }
  }, [settings.mode, targets, targetId, clearNativeRegion]);

  useEffect(() => {
    if (!ready) return;
    let cancelled = false;
    setHotkeyCaptureReady(false);
    void configureHotkeys(!hotkeyEditing && settings.hotkeyEnabled ? settings.recordHotkey : null, !hotkeyEditing && settings.pauseHotkeyEnabled ? settings.pauseHotkey : null)
      .then(() => { if (!cancelled) setHotkeyCaptureReady(hotkeyEditing); })
      .catch(reason => { if (!cancelled) setError(String(reason)); });
    return () => { cancelled = true; };
  }, [ready, hotkeyEditing, settings.hotkeyEnabled, settings.pauseHotkeyEnabled, settings.recordHotkey, settings.pauseHotkey]);

  async function applyHotkeys(next: Pick<Settings, "recordHotkey" | "pauseHotkey" | "hotkeyEnabled" | "pauseHotkeyEnabled">) {
    await configureHotkeys(next.hotkeyEnabled ? next.recordHotkey : null, next.pauseHotkeyEnabled ? next.pauseHotkey : null);
  }

  async function chooseRegion() {
    if (!targetId || pendingAction.current || recordingActive(status)) return;
    pendingAction.current = true; setBusy(true); setError("");
    try { await regionClear.current; const selected = await bridge.pickRecordingRegion(targetId); if (selected) setCrop(selected); }
    catch (reason) { setError(String(reason)); }
    finally { pendingAction.current = false; setBusy(false); }
  }
  async function chooseWindow() {
    if (!bridge.desktop || !ready || settings.mode !== "window" || pendingAction.current || recordingActive(status)) return;
    pendingAction.current = true; setBusy(true); setError("");
    // Invalidate any outstanding refresh: a picked window may have just been opened.
    ++epoch.current;
    try {
      const selected = await bridge.pickRecordingWindow();
      if (selected && mounted.current) {
        setTargets(previous => [...previous.filter(target => target.id !== selected.id), selected]);
        setTargetId(selected.id); setCrop(null); void clearNativeRegion().catch(reason=>setError(String(reason)));
      }
    } catch (reason) { if (mounted.current) setError(String(reason)); }
    finally { pendingAction.current = false; if (mounted.current) setBusy(false); }
  }
  async function toggle() {
    if (!bridge.desktop || !ready || pendingAction.current) return;
    if (!recordingActive(status) && document.querySelector("dialog[open]")) return;
    pendingAction.current = true; setError(""); setBusy(true);
    try {
      if (recordingActive(status)) { if (status.phase !== "stopping") accept(await bridge.stopRecording()); return; }
      let region = settings.mode === "region" ? crop : null;
      if (!targetId) throw new Error("请先选择录制目标。");
      if (settings.mode === "region" && !region) {
        await regionClear.current;
        region = await bridge.pickRecordingRegion(targetId);
        if (!region) return;
        setCrop(region);
      }
      accept(await bridge.startRecording({ settings, targetId, crop: region, outputDevice, inputDevice }));
    } catch (reason) { setError(String(reason)); }
    finally { pendingAction.current = false; setBusy(false); }
  }
  startRef.current = () => { void toggle(); };
  async function pause() {
    if (pendingAction.current) return;
    pendingAction.current = true; setBusy(true);
    try { accept(await bridge.pauseRecording()); }
    catch (reason) { setError(String(reason)); }
    finally { pendingAction.current = false; setBusy(false); }
  }
  const active = recordingActive(status);
  const locked = active || busy;
  const availableTargets = targets.filter(target => target.kind === (settings.mode === "window" ? "window" : "screen"));
  return {
    status, active, locked, busy, targets: availableTargets, devices, targetId, crop,
    outputDevice, inputDevice, hotkeyEditing, hotkeyCaptureReady, setHotkeyEditing, applyHotkeys,
    error: error || status.error || "", refresh, chooseRegion, chooseWindow, toggle, pause,
    setTargetId: (id: string) => { setTargetId(id); setCrop(null); if(bridge.desktop)void clearNativeRegion().catch(reason=>setError(String(reason))); },
    setOutputDevice, setInputDevice,
  };
}
export type RecordingController = ReturnType<typeof useRecording>;
