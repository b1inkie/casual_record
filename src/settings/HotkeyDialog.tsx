import { useState } from "react";
import { displayHotkey, shortcutFromKey, validateHotkey } from "../core/hotkeys";
import Dialog from "../ui/Dialog";

type Props = { label: string; value: string; other: string; ready: boolean; onClose: () => void; onSave: (value: string) => Promise<void> };
export default function HotkeyDialog({ label, value, other, ready, onClose, onSave }: Props) {
  const [draft, setDraft] = useState(value);
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const valid = !validateHotkey(draft) && draft !== other;
  async function save() {
    if (!ready || saving || !valid) return;
    setSaving(true); setError("");
    try { await onSave(draft); onClose(); }
    catch (reason) { setError(String(reason)); }
    finally { setSaving(false); }
  }
  return <Dialog open onClose={onClose} title={`修改${label}快捷键`} width={420} className="hotkey-dialog" dismissible={!saving}>
    <p className="dialog-description">点击下方按键框，按下新的组合键。支持 Ctrl、Alt、Shift；Esc 取消，Tab 切换焦点。</p>
    <input className="hotkey-capture" aria-label="新的快捷键" readOnly autoFocus disabled={saving} value={ready ? displayHotkey(draft) : "正在准备…"} onKeyDown={event => {
      if (event.key === "Tab" || event.key === "Escape") return;
      event.preventDefault(); event.stopPropagation();
      if (!ready || event.repeat) return;
      try {
        const shortcut = shortcutFromKey(event.nativeEvent);
        if (!shortcut) return;
        setDraft(shortcut); setError(shortcut === other ? "录制/停止与暂停/继续不能使用相同快捷键。" : "");
      } catch (reason) { setError(reason instanceof Error ? reason.message : String(reason)); }
    }} />
    <p className="hotkey-help">编辑期间暂停本应用的全局快捷键，避免误触录制。</p>
    {error && <p className="hotkey-error" role="alert">{error}</p>}
    <div className="hotkey-actions"><button type="button" className="secondary-button" disabled={saving} onClick={onClose}>取消</button><button type="button" className="primary-button" disabled={!ready || saving || !valid} onClick={() => void save()}>{saving ? "正在应用…" : "保存快捷键"}</button></div>
  </Dialog>;
}
