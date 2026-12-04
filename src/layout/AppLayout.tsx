import type { MouseEvent as ReactMouseEvent, ReactNode } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Icon } from "../icons";
import { desktop } from "../desktop/bridge";
import type { SaveStatus } from "../settings/useRecorderSettings";

const statusLabels: Record<SaveStatus, string> = {
  loading: "加载配置中",
  saved: "配置已保存",
  saving: "正在保存",
  error: "配置未保存",
  preview: "浏览器预览",
};

type AppLayoutProps = {
  children: ReactNode;
  status: SaveStatus;
};

export default function AppLayout({ children, status }: AppLayoutProps) {
  // Frameless window: the header is the drag region. Tauri 2 has no built-in listener for data-tauri-drag-region
  // in the JS API bundle, so start the native drag explicitly on left mousedown (buttons keep their own clicks).
  const startDrag = (event: ReactMouseEvent<HTMLElement>) => {
    if (!desktop || event.button !== 0) return;
    if ((event.target as HTMLElement).closest("button")) return;
    void getCurrentWindow().startDragging();
  };
  return <div className="app-shell">
    <header className="app-header" onMouseDown={startDrag}>
      <div className="brand"><span className="brand-mark"><span /></span><strong>轻录<span className="brand-en">Casual Record</span></strong><span className="portable-badge">PORTABLE</span></div>
      <div className="header-actions"><span className="preview-label">{desktop ? "本地录制" : "浏览器预览"}</span>{desktop && <div className="window-controls"><button type="button" className="window-button" aria-label="最小化" title="最小化" onClick={() => void getCurrentWindow().minimize()}><Icon name="minimize" size={14} /></button><button type="button" className="window-button window-close" aria-label="关闭" title="关闭" onClick={() => void getCurrentWindow().close()}><Icon name="close" size={14} /></button></div>}</div>
    </header>
    {children}
    <footer className="app-footer"><div><span><Icon name="shield" size={12} />本地保存</span><span className="footer-note">{desktop ? "WGC 采集 · Windows 原生编码" : "浏览器仅预览界面 · 请在桌面版录制"}</span></div><span className={`save-state ${status === "error" ? "failed" : ""}`}><span />{statusLabels[status]}</span></footer>
  </div>;
}
