import { useState } from "react";
import { audioFormatLabels, shortDemoPreset, deliveryVideoPreset, describeOutput, encoderModeLabels, encodingSummary, outputParamsOf, sameOutput, videoCodecLabels, type CaptureMode, type OutputParams, type Settings, type UserPreset } from "../core/settings";
import { Icon, type IconName } from "../icons";
import Toggle from "../ui/Toggle";
import Dialog from "../ui/Dialog";
import Dropdown, { DropdownField } from "../ui/Dropdown";
import Hint from "../ui/Hint";
import ThemeDialog from "../settings/ThemeDialog";
import { formatDuration, formatFileSize, phaseLabels } from "../core/recording";
import type { RecordingController } from "./useRecording";
import HotkeyDialog from "../settings/HotkeyDialog";
import { displayHotkey } from "../core/hotkeys";
import AutomationSettings from "../settings/AutomationSettings";
import AboutPage from "../update/AboutPage";
import type { AppUpdateController } from "../update/useAppUpdate";

const previewOutputs = [
  { value: "default", label: "系统默认设备" },
  { value: "speakers", label: "扬声器 · Realtek Audio", description: "界面演示" },
  { value: "headphones", label: "耳机 · USB Audio", description: "界面演示" },
];
const previewInputs = [
  { value: "default", label: "系统默认麦克风" },
  { value: "microphone", label: "麦克风 · Realtek Audio", description: "界面演示" },
  { value: "headset", label: "耳麦 · USB Audio", description: "界面演示" },
];

const builtInPresets: { name: string; description: string; params: OutputParams }[] = [
  { name: "小段演示", description: "用于录制简短操作演示", params: shortDemoPreset },
  { name: "交付视频", description: "用于成片交付与正式展示", params: deliveryVideoPreset },
];

type Page = "recording" | "audio" | "settings" | "about";
const modes: { id: CaptureMode; icon: IconName; title: string }[] = [
  { id: "screen", icon: "screen", title: "全屏" },
  { id: "window", icon: "window", title: "窗口" },
  { id: "region", icon: "region", title: "区域" },
];
const navigation: { id: Page; icon: IconName; label: string }[] = [
  { id: "recording", icon: "video", label: "录制" },
  { id: "audio", icon: "speaker", label: "声音" },
  { id: "settings", icon: "gear", label: "设置" },
];
const pageCopy: Record<Page, { title: string; description: string }> = {
  recording: { title: "录制", description: "每个细节，按你的习惯。" },
  audio: { title: "声音", description: "留下屏幕里的声音，也留下你的讲解。" },
  settings: { title: "设置", description: "自动结束与分段录制。" },
  about: { title: "关于轻录", description: "轻装上阵，随手记录。" },
};

function parentDirectory(filePath: string): string | undefined {
  const index = Math.max(filePath.lastIndexOf("/"), filePath.lastIndexOf("\\"));
  if (index <= 0) return undefined;
  return /^[A-Za-z]:$/.test(filePath.slice(0, index)) ? filePath.slice(0, index + 1) : filePath.slice(0, index);
}
type RecordingWorkspaceProps = {
  settings: Settings;
  version: string;
  ready: boolean;
  desktop: boolean;
  recording: RecordingController;
  update: AppUpdateController;
  output: string;
  error: string;
  warning: string | null;
  onUpdate: (patch: Partial<Settings>) => void;
  onChooseFolder: () => Promise<void>;
  onOpenFolder: (directory?: string) => Promise<void>;
  openingFolder: boolean;
  onOpenSettings: () => void;
};

export default function RecordingWorkspace({ settings, version, ready, desktop, recording, update, output, error, warning, onUpdate, onChooseFolder, onOpenFolder, openingFolder, onOpenSettings }: RecordingWorkspaceProps) {
  const [page, setPage] = useState<Page>("recording");
  const [showClicks, setShowClicks] = useState(false);
  const { outputDevice, inputDevice, setOutputDevice, setInputDevice } = recording;
  const { hotkeyEnabled, pauseHotkeyEnabled } = settings;
  const [editingHotkey, setEditingHotkey] = useState<"recordHotkey" | "pauseHotkey" | null>(null);
  const [shortcutError, setShortcutError] = useState("");
  const [shortcutBusy, setShortcutBusy] = useState(false);
  async function enableShortcut(patch: Partial<Settings>) {
    if (shortcutBusy) return;
    setShortcutBusy(true); setShortcutError("");
    try { await recording.applyHotkeys({ ...settings, ...patch }); onUpdate(patch); }
    catch (reason) { setShortcutError(String(reason)); }
    finally { setShortcutBusy(false); }
  }
  function editShortcut(field: "recordHotkey" | "pauseHotkey") { setShortcutError(""); recording.setHotkeyEditing(true); setEditingHotkey(field); }
  function closeShortcut() { setEditingHotkey(null); recording.setHotkeyEditing(false); }
  const outputDevices = desktop ? [{ value: "default", label: "系统默认设备" }, ...recording.devices.filter(device => !device.input).map(device => ({ value: device.id, label: device.name }))] : previewOutputs;
  const inputDevices = desktop ? [{ value: "default", label: "系统默认麦克风" }, ...recording.devices.filter(device => device.input).map(device => ({ value: device.id, label: device.name }))] : previewInputs;
  const editable = ready && !recording.locked;
  const target = recording.targets.find(item => item.id === recording.targetId);
  const statusLabel = desktop ? phaseLabels[recording.status.phase] : "桌面端可录制";
  const [dialog, setDialog] = useState<"none" | "reset" | "notice" | "presets">("none");
  const [themeOpen, setThemeOpen] = useState(false);
  const copy = pageCopy[page];

  const outputLocation = <div className="output-location">
    <Hint content="打开保存文件夹" disabled={!ready || !desktop || openingFolder}><button type="button" className="icon-button output-location-icon" aria-label="打开保存文件夹" disabled={!ready || !desktop || openingFolder} onClick={() => void onOpenFolder()}><Icon name="folder" size={16} /></button></Hint>
    <div className="output-copy"><span>保存位置</span><Hint content={output} placement="top"><strong>{output}</strong></Hint></div>
    <Hint content="更改保存位置" disabled={!editable || !desktop}><button type="button" className="icon-button" disabled={!editable || !desktop} aria-label="更改保存位置" onClick={onChooseFolder}><Icon name="pen" size={16} /></button></Hint>
  </div>;

  return <>
    <section className="record-toolbar" aria-label="录制控制栏">
      <div className="capture-modes" role="group" aria-label="录制范围">
        {modes.map(mode => <button type="button" key={mode.id} className={`capture-mode ${settings.mode === mode.id ? "selected" : ""}`} disabled={!editable} aria-pressed={settings.mode === mode.id} onClick={() => onUpdate({ mode: mode.id })}><Icon name={mode.icon} size={19} /><span>{mode.title}</span></button>)}
      </div>
      <span className="toolbar-divider" />
      <div className="record-timer"><span className="timer-value">{formatDuration(recording.status.elapsedMs)}</span><span className={`timer-caption timer-${recording.status.phase}`}><span />{statusLabel}{recording.status.output && <small className="timer-file-size" aria-label="当前文件大小">· {formatFileSize(recording.status.fileSizeBytes)}</small>}</span></div>
      <div className="toolbar-spacer" />
      <div className="toolbar-devices">
        <Hint content={`系统声音：${settings.systemAudio ? "开启" : "关闭"}`} placement="bottom"><button type="button" className={`device-button ${settings.systemAudio ? "enabled" : ""}`} aria-label="切换系统声音" aria-pressed={settings.systemAudio} disabled={!editable} onClick={() => onUpdate({ systemAudio: !settings.systemAudio })}><Icon name="speaker" size={18} /><span className="device-indicator" /></button></Hint>
        <Hint content={`麦克风：${settings.microphone ? "开启" : "关闭"}`} placement="bottom"><button type="button" className={`device-button ${settings.microphone ? "enabled" : ""}`} aria-label="切换麦克风" aria-pressed={settings.microphone} disabled={!editable} onClick={() => onUpdate({ microphone: !settings.microphone })}><Icon name="mic" size={18} /><span className="device-indicator" /></button></Hint>
      </div>
      <span className="toolbar-divider action-divider" />
      <Hint content={`${recording.status.phase === "paused" ? "继续录制" : "暂停录制"}${pauseHotkeyEnabled ? ` · ${displayHotkey(settings.pauseHotkey)}` : ""}`} placement="bottom"><button type="button" className="pause-button icon-button" aria-label={recording.status.phase === "paused" ? "继续录制" : "暂停录制"} disabled={!desktop || recording.busy || !["recording", "paused"].includes(recording.status.phase)} onClick={() => void recording.pause()}>{recording.status.phase === "paused" ? <span className="resume-symbol" /> : <Icon name="pause" size={17} />}</button></Hint>
      <Hint content={desktop ? `${recording.active ? "停止并保存" : "开始录制"}${hotkeyEnabled ? ` · ${displayHotkey(settings.recordHotkey)}` : ""}` : "请在桌面版中录制"} placement="bottom"><button type="button" className={`record-button ${recording.active ? "record-active" : ""}`} disabled={!desktop || !ready || recording.busy || recording.status.phase === "stopping"} aria-label={recording.active ? "停止录制" : "开始录制"} onClick={() => void recording.toggle()}>{settings.theme === "apollo" && <svg className="apollo-dial" viewBox="0 0 64 64" fill="none" aria-hidden="true"><circle className="apollo-dial-track" cx="32" cy="32" r="29" /><g className="apollo-dial-ticks">{Array.from({ length: 12 }, (_, index) => <path key={index} d={index % 3 === 0 ? "M32 3v5" : "M32 3v3"} transform={`rotate(${index * 30} 32 32)`} />)}</g><path className="apollo-dial-arc" d="M11.5 11.5a29 29 0 0 1 41 0" /></svg>}<span className="record-core">{recording.active ? <span className="stop-symbol" /> : "REC"}</span></button></Hint>
    </section>

    <div className="workspace">
      <aside className="sidebar" aria-label="主导航">
        <nav>{navigation.map(item => <button type="button" key={item.id} className={`nav-item ${page === item.id ? "active" : ""}`} aria-current={page === item.id ? "page" : undefined} aria-label={item.label} onClick={() => setPage(item.id)}><Icon name={item.icon} size={17} /><span>{item.label}</span>{page === item.id && <span className="nav-active-mark" />}</button>)}</nav>
        <div className="sidebar-bottom">
          <button type="button" className={`nav-item ${themeOpen ? "active" : ""}`} aria-label="更换主题" aria-haspopup="dialog" aria-expanded={themeOpen} onClick={() => setThemeOpen(true)}><Icon name="palette" size={17} /><span>更换主题</span></button>
          <button type="button" className={`nav-item ${page === "about" ? "active" : ""}`} aria-label="关于轻录" aria-current={page === "about" ? "page" : undefined} onClick={() => setPage("about")}><Icon name="info" size={17} /><span>关于轻录</span>{update.available && <i className="update-dot" role="img" aria-label="有可用更新" />}</button>
        </div>
      </aside>

      <main className="workspace-main" aria-label={copy.title}>

        {page === "recording" && <div className="recording-content">
          {desktop && <div className="recording-target">
            <div className="recording-target-picker"><span>录制目标</span><Dropdown label="录制目标" value={recording.targetId} options={recording.targets.map(item => ({ value: item.id, label: item.name, description: `${item.width} × ${item.height}` }))} disabled={!editable || recording.targets.length === 0} onChange={recording.setTargetId} /></div>
            <div className="recording-target-actions">{settings.mode === "region" && <button type="button" className="section-button" disabled={!editable || !target} onClick={() => void recording.chooseRegion()}>{recording.crop ? `重新框选 · ${recording.crop.width} × ${recording.crop.height}` : "框选区域"}</button>}<Hint content={settings.mode === "window" ? "点选目标窗口 · Esc / 右键取消" : "刷新录制目标"}><button type="button" className="icon-button" aria-label={settings.mode === "window" ? "点选目标窗口" : "刷新录制目标"} disabled={!editable} onClick={() => void (settings.mode === "window" ? recording.chooseWindow() : recording.refresh())}><Icon name="region" size={16} /></button></Hint></div>
          </div>}
          {recording.status.output && <div className={`recording-result ${recording.active ? "" : "recording-complete"}`} role="status"><Hint content="打开所在文件夹" disabled={!ready || !desktop || openingFolder}><button type="button" className="icon-button output-location-icon" aria-label="打开所在文件夹" disabled={!ready || !desktop || openingFolder} onClick={() => void onOpenFolder(parentDirectory(recording.status.output!))}><Icon name="folder" size={16} /></button></Hint><span className="recording-result-copy"><span className="recording-result-heading">{recording.active ? "正在写入" : recording.status.phase === "error" ? "临时文件" : "已保存"}<span className="recording-file-size" aria-label={recording.active ? "已写入文件大小" : "录像文件大小"}>{formatFileSize(recording.status.fileSizeBytes)}</span></span><strong>{recording.status.output}</strong></span></div>}
          {recording.status.encoder && <div className="recording-encoder" aria-label="实际编码器"><span className={`encoder-kind ${recording.status.encoder.hardware ? "is-hardware" : ""}`}>{recording.status.encoder.hardware ? "硬件编码" : "软件编码"}</span><span className="encoder-name">{recording.status.encoder.name}</span>{recording.status.encoder.fallbackReason && <Hint content={recording.status.encoder.fallbackReason}><span className="encoder-fallback" tabIndex={0}>自动已回退</span></Hint>}</div>}
          {recording.status.stopReason && <p className="panel-note" role="status">{recording.status.stopReason}</p>}
          {(recording.status.segmentIndex ?? 1) > 1 && <p className="panel-note">当前为第 {recording.status.segmentIndex} 段，之前的录像已单独保存在同一目录。</p>}
          <section className="settings-section" aria-labelledby="capture-options-title">
            <h2 className="section-heading" id="capture-options-title">录制选项<span /></h2>
            <div className="capture-options">
              <div className="check-setting"><label><input type="checkbox" checked={hotkeyEnabled} disabled={!editable || shortcutBusy} onChange={event => void enableShortcut({ hotkeyEnabled: event.target.checked })} /><span>录制 / 停止热键</span></label><div className="check-setting-end"><span className="draft-label">{desktop ? "全局" : "预览"}</span><Hint content="点击修改快捷键"><button type="button" className="hotkey-button" aria-label="修改录制停止快捷键" disabled={!editable || shortcutBusy} onClick={() => editShortcut("recordHotkey")}><kbd className={!hotkeyEnabled ? "muted-key" : ""}>{displayHotkey(settings.recordHotkey)}</kbd><Icon name="pen" size={12} /></button></Hint></div></div>
              <div className="check-setting"><label><input type="checkbox" checked={pauseHotkeyEnabled} disabled={!editable || shortcutBusy} onChange={event => void enableShortcut({ pauseHotkeyEnabled: event.target.checked })} /><span>暂停 / 继续录制</span></label><div className="check-setting-end"><span className="draft-label">{desktop ? "全局" : "预览"}</span><Hint content="点击修改快捷键"><button type="button" className="hotkey-button" aria-label="修改暂停继续快捷键" disabled={!editable || shortcutBusy} onClick={() => editShortcut("pauseHotkey")}><kbd className={!pauseHotkeyEnabled ? "muted-key" : ""}>{displayHotkey(settings.pauseHotkey)}</kbd><Icon name="pen" size={12} /></button></Hint></div></div>
              {shortcutError && <p className="hotkey-error" role="alert">{shortcutError}</p>}
              <div className="check-setting"><label><input type="checkbox" checked={settings.showCursor} disabled={!editable} onChange={event => onUpdate({ showCursor: event.target.checked })} /><span>显示鼠标指针</span></label><span className="row-description">保留操作轨迹</span></div>
              <div className="check-setting"><label><input type="checkbox" checked={showClicks} disabled={desktop} onChange={event => setShowClicks(event.target.checked)} /><span>鼠标点击效果</span></label><span className="draft-label">{desktop ? "暂未支持" : "预览"}</span></div>
            </div>
          </section>

          <section className="settings-section format-section" aria-labelledby="format-title">
            <h2 className="section-heading" id="format-title">输出格式<span /><span className="format-badge">MP4</span><span className="section-actions"><button type="button" className="section-button" disabled={!editable} onClick={() => setDialog("presets")}>预设</button><button type="button" className="section-button" disabled={!editable} onClick={onOpenSettings}>自定义</button></span></h2>
            <div className="format-row"><div className="format-row-label"><Icon name="video" size={16} /><span>视频</span></div><div className="format-card"><div className="format-card-title"><strong>{videoCodecLabels[settings.videoCodec ?? "h264"]}</strong><span>{encoderModeLabels[settings.encoderMode ?? "auto"]} · {settings.videoCodec === "h265" ? "HEVC" : "AVC"}</span></div><div className="format-summary"><span>全尺寸<span className="separator">/</span>{settings.frameRate} FPS<span className="separator">/</span>{encodingSummary(settings)}</span></div></div></div>
            <div className="format-row"><div className="format-row-label"><Icon name="speaker" size={16} /><span>音频</span></div><div className="format-card"><div className="format-card-title"><strong>{audioFormatLabels[settings.audioFormat]}</strong><span>{settings.audioChannels === "stereo" ? "立体声" : "单声道"}</span></div><div className="format-summary"><span>{settings.audioBitrate} kbps<span className="separator">/</span>{settings.audioSampleRate.toLocaleString("en-US")} Hz</span></div></div></div>
          </section>
          {outputLocation}
        </div>}

        {page === "audio" && <div className="audio-page">
          <section className="settings-section"><h2 className="section-heading">音频来源<span /></h2>
            <div className="audio-source-card"><Toggle label="系统声音" description="录制电脑与应用播放的声音" icon="speaker" checked={settings.systemAudio} disabled={!editable} onChange={() => onUpdate({ systemAudio: !settings.systemAudio })} /><DropdownField label="输出设备"><Dropdown label="输出设备" value={outputDevice} options={outputDevices} onChange={setOutputDevice} disabled={!editable} align="end" /></DropdownField></div>
            <div className="audio-source-card"><Toggle label="麦克风" description="为录制画面加上你的讲解" icon="mic" checked={settings.microphone} disabled={!editable} onChange={() => onUpdate({ microphone: !settings.microphone })} /><DropdownField label="输入设备"><Dropdown label="输入设备" value={inputDevice} options={inputDevices} onChange={setInputDevice} disabled={!editable} align="end" /></DropdownField></div>
          </section><p className="panel-note"><Icon name="info" size={14} />{desktop ? "选择实际设备后，下次录制使用该来源。录制中不更换音频设备。" : "设备列表为浏览器界面演示；桌面端显示实际设备。"}</p>
        </div>}
        {page === "settings" && <AutomationSettings settings={settings} disabled={!editable} onUpdate={onUpdate} />}
        {page === "about" && <AboutPage version={version} desktop={desktop} recording={recording.active} update={update} onNotice={() => setDialog("notice")} />}

        {editingHotkey && <HotkeyDialog label={editingHotkey === "recordHotkey" ? "录制/停止" : "暂停/继续"} value={settings[editingHotkey]} other={settings[editingHotkey === "recordHotkey" ? "pauseHotkey" : "recordHotkey"]} ready={recording.hotkeyCaptureReady} onClose={closeShortcut} onSave={async value => { const patch = { [editingHotkey]: value }; await recording.applyHotkeys({ ...settings, ...patch }); onUpdate(patch); }} />}
        <ThemeDialog open={themeOpen} theme={settings.theme} disabled={!ready} onClose={() => setThemeOpen(false)} onChange={theme => onUpdate({ theme })} />
        <Dialog open={dialog === "notice"} onClose={() => setDialog("none")} eyebrow="QUICK NOTE" title="关于轻录" description="轻录是一款 Windows 便携录屏工具。配置和 WebView 缓存随程序目录携带，录制文件默认保存在程序旁的 Recordings 文件夹。" width={440} />
        <Dialog open={dialog === "reset"} onClose={() => setDialog("none")} title="恢复默认设置？" description="这会把帧率、编码策略和画质偏好恢复为默认值。此操作可以撤回，当前只是界面演示。" width={430} actions={[{ label: "取消", variant: "secondary" }, { label: "恢复默认", variant: "primary", onClick: () => setDialog("none") }]} />
        <Dialog open={dialog === "presets"} onClose={() => setDialog("none")} eyebrow="OUTPUT PRESETS" title="选择预设" description="一键应用一组输出参数，之后仍可在自定义中微调。" width={470}>
          <div className="preset-group-label">内置</div>
          <div className="preset-list" role="radiogroup" aria-label="内置预设">{builtInPresets.map(preset => { const active = sameOutput(outputParamsOf(settings), preset.params); return <PresetItem key={preset.name} name={preset.name} description={preset.description} meta={describeOutput(preset.params)} active={active} onApply={() => { onUpdate(outputParamsOf(preset.params)); setDialog("none"); }} />; })}</div>
          <div className="preset-group-label preset-group-label-spaced">我的预设{settings.userPresets.length > 0 && <span>{settings.userPresets.length}</span>}</div>
          {settings.userPresets.length === 0
            ? <p className="preset-empty">还没有自己的预设。把当前方案保存下来，下次一键套用。</p>
            : <div className="preset-list" role="radiogroup" aria-label="我的预设">{settings.userPresets.map(preset => { const { name, createdAt: _createdAt, ...params } = preset; return <PresetItem key={`${preset.name}-${preset.createdAt}`} name={preset.name} meta={describeOutput(params)} active={sameOutput(outputParamsOf(settings), params)} onApply={() => { onUpdate(outputParamsOf(params)); setDialog("none"); }} onRemove={() => onUpdate({ userPresets: settings.userPresets.filter(item => item !== preset) })} />; })}</div>}
          <form className="preset-save" onSubmit={event => { event.preventDefault(); const name = new FormData(event.currentTarget).get("name"); if (typeof name !== "string" || !name.trim()) return; onUpdate({ userPresets: [...settings.userPresets.filter(item => item.name !== name.trim()), { name: name.trim(), createdAt: Date.now(), ...outputParamsOf(settings) }] }); event.currentTarget.reset(); }}>
            <input name="name" aria-label="预设名称" placeholder="给当前方案起个名字" maxLength={30} autoComplete="off" disabled={!ready} />
            <button type="submit" className="secondary-button preset-save-button" disabled={!ready}>保存当前方案</button>
          </form>
          <p className="preset-current">当前：{describeOutput(outputParamsOf(settings))}</p>
        </Dialog>
        {error && <div className="error-message" role="alert">{error}</div>}
        {recording.error && <div className="error-message" role="alert">{recording.error}</div>}
        {warning && <div className="error-message" role="alert">{warning}</div>}
      </main>
    </div>
  </>;
}


type PresetItemProps = { name: string; description?: string; meta: string; active: boolean; onApply: () => void; onRemove?: () => void };
function PresetItem({ name, description, meta, active, onApply, onRemove }: PresetItemProps) {
  return <div className={`preset-item ${active ? "active" : ""}`} role="radio" aria-checked={active}>
    <button type="button" className="preset-item-main" onClick={onApply}>
      <span className="preset-radio" />
      <span className="preset-copy"><strong>{name}</strong>{(description ?? meta) && <small>{description ?? meta}</small>}</span>
      {description && <span className="preset-meta">{meta}</span>}
    </button>
    {onRemove && <button type="button" className="preset-remove" aria-label={`删除预设 ${name}`} title="删除" onClick={onRemove}><Icon name="close" size={13} /></button>}
  </div>;
}
