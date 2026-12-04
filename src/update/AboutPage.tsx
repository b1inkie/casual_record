import { useState } from "react";
import Dialog from "../ui/Dialog";
import { formatFileSize } from "../core/recording";
import type { AppUpdateController } from "./useAppUpdate";

type Props = { version: string; desktop: boolean; recording: boolean; update: AppUpdateController; onNotice: () => void };
export default function AboutPage({ version, desktop, recording, update, onNotice }: Props) {
  const [confirm, setConfirm] = useState(false);
  const [linkError, setLinkError] = useState("");
  const { status, busy, available } = update;
  const text = {
    idle: "启动后自动检查，也可以手动检查更新。",
    checking: "正在检查更新…",
    current: "当前已是最新版本。",
    available: `发现新版本 ${status.version ?? ""}`,
    downloading: "正在下载更新…",
    verifying: "正在校验签名与文件完整性…",
    installing: "准备退出并安装更新…",
    error: "更新未完成，可重试；当前程序不受影响。",
  }[status.phase];
  return <div className="about-page">
    <span className="about-mark"><span /></span><h2>轻录<span>Casual Record</span></h2><p>轻一点，记录就简单一点。</p>
    <div className="about-details"><span>版本<strong>{version}</strong></span><span>发行方式<strong>Windows 便携版</strong></span><span>数据位置<strong>程序旁的 data 文件夹</strong></span></div>
    <section className="app-update-card" aria-label="软件更新" aria-busy={busy}>
      <div className="app-update-heading"><strong>软件更新</strong>{available && <span className="update-version">新版本 {status.version}</span>}</div>
      <p className="app-update-status" role="status">{desktop ? text : "浏览器仅预览，更新请在桌面版操作。"}</p>
      {status.installing && status.total > 0 && <div className="update-progress"><progress aria-label="更新下载进度" max={status.total} value={status.downloaded} /><small>{formatFileSize(status.downloaded)} / {formatFileSize(status.total)}</small></div>}
      {status.notes && available && <p className="update-release-notes">{status.notes}</p>}
      {status.error && <p className="update-error" role="alert">{status.error}</p>}
      {!status.canInstall && desktop && <small className="update-install-note">开发预览仅检查版本，不替换正在运行的开发程序。</small>}
      {recording && <small className="update-install-note">请先停止录制并等待保存完成，再安装更新。</small>}
      <div className="update-actions"><button type="button" className="secondary-button" disabled={!desktop || busy} onClick={() => void update.check()}>{status.phase === "checking" ? "检查中…" : "检查更新"}</button>{available && <button type="button" className="primary-button" disabled={!desktop || !status.canInstall || busy || recording} onClick={() => setConfirm(true)}>下载并更新</button>}</div>
    </section>
    <div className="about-actions"><button type="button" className="secondary-button" onClick={onNotice}>查看说明</button><button type="button" className="secondary-button" onClick={() => { setLinkError(""); void update.openRepository().catch(reason => setLinkError(String(reason))); }}>GitHub 仓库</button></div>
    {linkError && <p className="update-error" role="alert">{linkError}</p>}
    <span className="about-footnote">Tauri + React · 为轻量记录而做</span>
    <Dialog open={confirm} onClose={() => setConfirm(false)} title={`更新到 ${status.version ?? "新版本"}？`} description="下载并校验后，轻录将退出、替换程序并重新启动。配置、预设、WebView 缓存和录像均会保留；启动失败将尝试恢复旧版。" width={440} actions={[{ label: "取消", variant: "secondary" }, { label: "下载并更新", variant: "primary", onClick: () => { setConfirm(false); if (!recording && !busy && status.canInstall) void update.install(); } }]} />
  </div>;
}
