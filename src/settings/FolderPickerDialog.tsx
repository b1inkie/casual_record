import { useEffect, useRef, useState } from "react";
import { browseFolders, createFolder, type FolderListing } from "../desktop/bridge";
import { Icon } from "../icons";
import Dialog from "../ui/Dialog";
import Hint from "../ui/Hint";

type Props = { open: boolean; initialPath: string; onClose: () => void; onSelect: (path: string) => void };

export default function FolderPickerDialog({ open, initialPath, onClose, onSelect }: Props) {
  const [listing, setListing] = useState<FolderListing | null>(null);
  const [path, setPath] = useState("");
  const [selected, setSelected] = useState<string | null>(null);
  const [filter, setFilter] = useState("");
  const [newFolder, setNewFolder] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [writing, setWriting] = useState(false);
  const [error, setError] = useState("");
  const generation = useRef(0);
  const active = useRef(false);
  const action = useRef(false);
  const pathInput = useRef<HTMLInputElement>(null);
  const initial = useRef(initialPath);
  initial.current = initialPath;

  async function navigate(directory: string | null) {
    const id = ++generation.current;
    setBusy(true); setError("");
    try {
      const result = await browseFolders(directory);
      if (!active.current || generation.current !== id) return;
      setListing(result); setPath(result.path ?? ""); setSelected(null); setFilter(""); setNewFolder(null);
    } catch (reason) { if (active.current && generation.current === id) setError(String(reason)); }
    finally { if (active.current && generation.current === id) setBusy(false); }
  }

  useEffect(() => {
    active.current = open;
    if (open) {
      const id = ++generation.current;
      setListing(null); setPath(initial.current); setSelected(null); setFilter(""); setNewFolder(null); setError("");
      void (async () => {
        setBusy(true);
        try {
          const result = await browseFolders(initial.current || null);
          if (active.current && generation.current === id) { setListing(result); setPath(result.path ?? ""); }
        } catch (reason) {
          try { const roots = await browseFolders(null); if (active.current && generation.current === id) setListing(roots); } catch { /* Keep the original actionable error. */ }
          if (active.current && generation.current === id) setError(`无法打开原保存位置，请选择其他文件夹：${String(reason)}`);
        } finally { if (active.current && generation.current === id) setBusy(false); }
      })();
    }
    return () => { active.current = false; ++generation.current; };
  }, [open]);

  async function confirm() {
    if (action.current || busy) return;
    const directory = path.trim() !== (listing?.path ?? "") ? path.trim() : selected ?? listing?.path;
    if (!directory) { setError("请先选择一个文件夹。"); return; }
    action.current = true; setWriting(true); setError("");
    try {
      // Revalidate before saving: the folder may have disappeared since it was listed.
      const result = await browseFolders(directory);
      if (!result.path) throw new Error("请选择文件夹，而不是“此电脑”。");
      if (active.current) { onSelect(result.path); onClose(); }
    } catch (reason) { if (active.current) setError(String(reason)); }
    finally { action.current = false; setWriting(false); }
  }

  async function makeFolder() {
    if (action.current || busy || !listing?.path || !newFolder?.trim()) return;
    action.current = true; setWriting(true); setError("");
    try {
      const created = await createFolder(listing.path, newFolder.trim());
      if (active.current) await navigate(created);
    } catch (reason) { if (active.current) setError(String(reason)); }
    finally { action.current = false; setWriting(false); }
  }

  const locked = busy || writing;
  const entries = listing?.entries.filter(entry => entry.name.toLocaleLowerCase().includes(filter.toLocaleLowerCase())) ?? [];
  const choice = selected ?? listing?.path;
  useEffect(() => {
    if (open && !locked && !pathInput.current?.closest("dialog")?.contains(document.activeElement)) {
      pathInput.current?.focus();
    }
  }, [open, locked, listing]);
  return <Dialog open={open} onClose={onClose} title="选择保存文件夹" width={650} className="folder-picker-dialog" dismissible={!writing}>
    <form className="folder-path-bar" onSubmit={event => { event.preventDefault(); if (!locked) void navigate(path.trim() || null); }}>
      <Hint content="返回上级"><button type="button" className="icon-button" aria-label="返回上级文件夹" disabled={locked || !listing?.path} onClick={() => void navigate(listing?.parent ?? null)}><Icon name="arrow" size={17} style={{ transform: "rotate(-90deg)" }} /></button></Hint>
      <input ref={pathInput} aria-label="文件夹路径" placeholder="输入完整路径，按 Enter 前往" value={path} onChange={event => { setPath(event.target.value); setSelected(null); }} disabled={locked} autoComplete="off" spellCheck={false} />
      <button type="submit" className="secondary-button" disabled={locked}>前往</button>
    </form>
    <div className="folder-browser">
      <nav className="folder-shortcuts" aria-label="文件夹快捷位置">
        <button type="button" className={listing?.path === null ? "selected" : ""} disabled={locked} onClick={() => void navigate(null)}><Icon name="screen" size={14} />此电脑</button>
        {listing?.shortcuts.map(entry => <button type="button" key={entry.path} className={listing.path === entry.path ? "selected" : ""} disabled={locked} onClick={() => void navigate(entry.path)}><Icon name="folder" size={14} />{entry.name}</button>)}
      </nav>
      <section className="folder-directory" aria-label="文件夹列表" aria-busy={busy}>
        <div className="folder-list-toolbar"><input aria-label="筛选当前文件夹" placeholder="筛选文件夹…" value={filter} onChange={event => { setFilter(event.target.value); setSelected(null); }} disabled={locked} /><button type="button" className="secondary-button" disabled={locked || !listing?.path} onClick={() => setNewFolder("")}>新建文件夹</button></div>
        <div className="folder-entries" onKeyDown={event => {
          if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(event.key)) return;
          const buttons = Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>(".folder-entry"));
          const index = buttons.indexOf(document.activeElement as HTMLButtonElement);
          const next = event.key === "Home" ? 0 : event.key === "End" ? buttons.length - 1 : Math.max(0, Math.min(buttons.length - 1, index + (event.key === "ArrowDown" ? 1 : -1)));
          if (buttons[next]) { event.preventDefault(); buttons[next].focus(); }
        }}>
          {busy ? <p className="folder-empty" role="status">正在读取文件夹…</p> : entries.map(entry => <button key={entry.path} type="button" className={`folder-entry ${selected === entry.path ? "selected" : ""}`} aria-pressed={selected === entry.path} disabled={writing} onClick={() => { setSelected(entry.path); setPath(listing?.path ?? ""); }} onDoubleClick={() => { if (!locked) void navigate(entry.path); }} onKeyDown={event => { if (event.key === "Enter") { event.preventDefault(); if (!locked) void navigate(entry.path); } }}><Icon name="folder" size={15} /><span>{entry.name}</span><Icon name="arrow" size={12} /></button>)}
          {!busy && entries.length === 0 && <p className="folder-empty">{filter ? "没有匹配的文件夹" : listing ? "当前文件夹为空" : "输入路径前往，或选择“此电脑”浏览磁盘"}</p>}
        </div>
      </section>
    </div>
    {newFolder !== null && <form className="folder-create" onSubmit={event => { event.preventDefault(); void makeFolder(); }}><input aria-label="新文件夹名称" placeholder="输入新文件夹名称" value={newFolder} onChange={event => setNewFolder(event.target.value)} disabled={locked} maxLength={120} autoFocus /><button type="submit" className="secondary-button" disabled={locked || !newFolder.trim()}>创建</button><button type="button" className="icon-button" aria-label="取消新建文件夹" disabled={locked} onClick={() => setNewFolder(null)}><Icon name="close" size={16} /></button></form>}
    {error && <p className="folder-error" role="alert">{error}</p>}
    <div className="folder-picker-footer"><div className="folder-selected"><span>保存到</span><strong>{path.trim() !== (listing?.path ?? "") ? path.trim() || "尚未选择文件夹" : choice ?? "尚未选择文件夹"}</strong><small>单击选择 · 双击/Enter 进入</small></div><button type="button" className="secondary-button" disabled={writing} onClick={onClose}>取消</button><button type="button" className="primary-button" disabled={locked || (!path.trim() && !choice)} onClick={() => void confirm()}>{writing ? "处理中…" : "选择文件夹"}</button></div>
  </Dialog>;
}
