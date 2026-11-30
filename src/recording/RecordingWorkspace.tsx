import { useState } from "react";
import { audioFormatLabels, deliveryPreset, describeOutput, encodingSummary, outputParamsOf, sameOutput, type CaptureMode, type OutputParams, type Settings, type UserPreset } from "../core/settings";
import { Icon, type IconName } from "../icons";
import Toggle from "../ui/Toggle";
import Dialog from "../ui/Dialog";
import Dropdown, { DropdownField } from "../ui/Dropdown";
import Hint from "../ui/Hint";
import ThemeDialog from "../settings/ThemeDialog";

type AudioDevice = "default" | "speakers" | "headphones" | "microphone" | "headset";
const outputDevices: { value: AudioDevice; label: string; description?: string }[] = [
  { value: "default", label: "系统默认设备" },
  { value: "speakers", label: "扬声器 · Realtek Audio", description: "默认输出" },
  { value: "headphones", label: "耳机 · USB Audio" },
];
const inputDevices: { value: AudioDevice; label: string; description?: string }[] = [
  { value: "default", label: "系统默认麦克风" },
  { value: "microphone", label: "麦克风 · Realtek Audio" },
  { value: "headset", label: "耳麦 · USB Audio", description: "默认输入" },
];

const builtInPresets: { name: string; description: string; params: OutputParams }[] = [
  { name: "交付 / 演示", description: "发给客户或上台演示用，体积适中", params: deliveryPreset },
];

type Page = "recording" | "audio" | "about";
const modes: { id: CaptureMode; icon: IconName; title: string }[] = [
  { id: "screen", icon: "screen", title: "全屏" },
  { id: "window", icon: "window", title: "窗口" },
  { id: "region", icon: "region", title: "区域" },
];
const navigation: { id: Page; icon: IconName; label: string }[] = [
  { id: "recording", icon: "video", label: "录制" },
  { id: "audio", icon: "speaker", label: "声音" },
];
const pageCopy: Record<Page, { title: string; description: string }> = {
  recording: { title: "录制", description: "每个细节，按你的习惯。" },
  audio: { title: "声音", description: "留下屏幕里的声音，也留下你的讲解。" },
  about: { title: "关于轻录", description: "轻装上阵，随手记录。" },
};

type RecordingWorkspaceProps = {
  settings: Settings;
  version: string;
  ready: boolean;
  desktop: boolean;
  output: string;
  error: string;
  warning: string | null;
  onUpdate: (patch: Partial<Settings>) => void;
  onChooseFolder: () => Promise<void>;
  onOpenSettings: () => void;
};

export default function RecordingWorkspace({ settings, version, ready, desktop, output, error, warning, onUpdate, onChooseFolder, onOpenSettings }: RecordingWorkspaceProps) {
  const [page, setPage] = useState<Page>("recording");
  const [showClicks, setShowClicks] = useState(false);
  const [hotkeyEnabled, setHotkeyEnabled] = useState(true);
  const [pauseHotkeyEnabled, setPauseHotkeyEnabled] = useState(true);
  const [outputDevice, setOutputDevice] = useState<AudioDevice>("default");
  const [inputDevice, setInputDevice] = useState<AudioDevice>("default");
  const [dialog, setDialog] = useState<"none" | "reset" | "notice" | "presets">("none");
  const [themeOpen, setThemeOpen] = useState(false);
  const copy = pageCopy[page];

  const outputLocation = <div className="output-location">
    <span className="output-location-icon"><Icon name="folder" size={16} /></span>
    <div className="output-copy"><span>保存位置</span><Hint content={output} placement="top"><strong>{output}</strong></Hint></div>
    <Hint content="更改保存位置" disabled={!ready || !desktop}><button type="button" className="icon-button" disabled={!ready || !desktop} aria-label="更改保存位置" onClick={onChooseFolder}><Icon name="arrow" size={16} /></button></Hint>
  </div>;

  return <>
    <section className="record-toolbar" aria-label="录制控制栏">
      <div className="capture-modes" role="group" aria-label="录制范围">
        {modes.map(mode => <button type="button" key={mode.id} className={`capture-mode ${settings.mode === mode.id ? "selected" : ""}`} disabled={!ready} aria-pressed={settings.mode === mode.id} onClick={() => onUpdate({ mode: mode.id })}><Icon name={mode.icon} size={19} /><span>{mode.title}</span></button>)}
      </div>
      <span className="toolbar-divider" />
      <div className="record-timer"><span className="timer-value">00:00:00</span><span className="timer-caption"><span />尚未开始录制</span></div>
      <div className="toolbar-spacer" />
      <div className="toolbar-devices">
        <Hint content={`系统声音：${settings.systemAudio ? "开启" : "关闭"}`} placement="bottom"><button type="button" className={`device-button ${settings.systemAudio ? "enabled" : ""}`} aria-label="切换系统声音" aria-pressed={settings.systemAudio} disabled={!ready} onClick={() => onUpdate({ systemAudio: !settings.systemAudio })}><Icon name="speaker" size={18} /><span className="device-indicator" /></button></Hint>
        <Hint content={`麦克风：${settings.microphone ? "开启" : "关闭"}`} placement="bottom"><button type="button" className={`device-button ${settings.microphone ? "enabled" : ""}`} aria-label="切换麦克风" aria-pressed={settings.microphone} disabled={!ready} onClick={() => onUpdate({ microphone: !settings.microphone })}><Icon name="mic" size={18} /><span className="device-indicator" /></button></Hint>
      </div>
      <span className="toolbar-divider action-divider" />
      <Hint content="录制功能尚未接入" placement="bottom"><button type="button" className="pause-button icon-button" aria-label="暂停录制" disabled><Icon name="pause" size={17} /></button></Hint>
      <Hint content="界面设计预览，录制功能尚未接入" placement="bottom"><button type="button" className="record-button" disabled aria-label="开始录制（尚未接入）">{settings.theme === "apollo" && <svg className="apollo-dial" viewBox="0 0 64 64" fill="none" aria-hidden="true"><circle className="apollo-dial-track" cx="32" cy="32" r="29" /><g className="apollo-dial-ticks">{Array.from({ length: 12 }, (_, index) => <path key={index} d={index % 3 === 0 ? "M32 3v5" : "M32 3v3"} transform={`rotate(${index * 30} 32 32)`} />)}</g><path className="apollo-dial-arc" d="M11.5 11.5a29 29 0 0 1 41 0" /></svg>}<span className="record-core">REC</span></button></Hint>
    </section>

    <div className="workspace">
      <aside className="sidebar" aria-label="主导航">
        <nav>{navigation.map(item => <button type="button" key={item.id} className={`nav-item ${page === item.id ? "active" : ""}`} aria-current={page === item.id ? "page" : undefined} aria-label={item.label} onClick={() => setPage(item.id)}><Icon name={item.icon} size={17} /><span>{item.label}</span>{page === item.id && <span className="nav-active-mark" />}</button>)}</nav>
        <div className="sidebar-bottom">
          <button type="button" className={`nav-item ${themeOpen ? "active" : ""}`} aria-label="更换主题" aria-haspopup="dialog" aria-expanded={themeOpen} onClick={() => setThemeOpen(true)}><Icon name="palette" size={17} /><span>更换主题</span></button>
          <button type="button" className={`nav-item ${page === "about" ? "active" : ""}`} aria-label="关于轻录" aria-current={page === "about" ? "page" : undefined} onClick={() => setPage("about")}><Icon name="info" size={17} /><span>关于轻录</span></button>
        </div>
      </aside>

      <main className="workspace-main" aria-label={copy.title}>

        {page === "recording" && <div className="recording-content">
          <section className="settings-section" aria-labelledby="capture-options-title">
            <h2 className="section-heading" id="capture-options-title">录制选项<span /></h2>
            <div className="capture-options">
              <div className="check-setting"><label><input type="checkbox" checked={hotkeyEnabled} onChange={event => setHotkeyEnabled(event.target.checked)} /><span>录制 / 停止热键</span></label><div className="check-setting-end"><span className="draft-label">预览</span><kbd className={!hotkeyEnabled ? "muted-key" : ""}>F9</kbd></div></div>
              <div className="check-setting"><label><input type="checkbox" checked={pauseHotkeyEnabled} onChange={event => setPauseHotkeyEnabled(event.target.checked)} /><span>暂停 / 继续录制</span></label><div className="check-setting-end"><span className="draft-label">预览</span><kbd className={!pauseHotkeyEnabled ? "muted-key" : ""}>Shift + F12</kbd></div></div>
              <div className="check-setting"><label><input type="checkbox" checked={settings.showCursor} disabled={!ready} onChange={event => onUpdate({ showCursor: event.target.checked })} /><span>显示鼠标指针</span></label><span className="row-description">保留操作轨迹</span></div>
              <div className="check-setting"><label><input type="checkbox" checked={showClicks} onChange={event => setShowClicks(event.target.checked)} /><span>鼠标点击效果</span></label><span className="draft-label">预览</span></div>
            </div>
          </section>

          <section className="settings-section format-section" aria-labelledby="format-title">
            <h2 className="section-heading" id="format-title">输出格式<span /><span className="format-badge">MP4</span><span className="section-actions"><button type="button" className="section-button" onClick={() => setDialog("presets")}>预设</button><button type="button" className="section-button" onClick={onOpenSettings}>自定义</button></span></h2>
            <div className="format-row"><div className="format-row-label"><Icon name="video" size={16} /><span>视频</span></div><div className="format-card"><div className="format-card-title"><strong>H.264</strong><span>MPEG-4 AVC</span></div><div className="format-summary"><span>全尺寸<span className="separator">/</span>{settings.frameRate} FPS<span className="separator">/</span>{encodingSummary(settings)}</span></div></div></div>
            <div className="format-row"><div className="format-row-label"><Icon name="speaker" size={16} /><span>音频</span></div><div className="format-card"><div className="format-card-title"><strong>{audioFormatLabels[settings.audioFormat]}</strong><span>{settings.audioChannels === "stereo" ? "立体声" : "单声道"}</span></div><div className="format-summary"><span>{settings.audioBitrate} kbps<span className="separator">/</span>{settings.audioSampleRate.toLocaleString("en-US")} Hz</span></div></div></div>
          </section>
          {outputLocation}
        </div>}

        {page === "audio" && <div className="audio-page">
          <section className="settings-section"><h2 className="section-heading">音频来源<span /></h2>
            <div className="audio-source-card"><Toggle label="系统声音" description="录制电脑与应用播放的声音" icon="speaker" checked={settings.systemAudio} disabled={!ready} onChange={() => onUpdate({ systemAudio: !settings.systemAudio })} /><DropdownField label="输出设备"><Dropdown label="输出设备" value={outputDevice} options={outputDevices} onChange={setOutputDevice} disabled={!ready} align="end" /></DropdownField></div>
            <div className="audio-source-card"><Toggle label="麦克风" description="为录制画面加上你的讲解" icon="mic" checked={settings.microphone} disabled={!ready} onChange={() => onUpdate({ microphone: !settings.microphone })} /><DropdownField label="输入设备"><Dropdown label="输入设备" value={inputDevice} options={inputDevices} onChange={setInputDevice} disabled={!ready} align="end" /></DropdownField></div>
          </section><p className="panel-note"><Icon name="info" size={14} />设备选择为界面预览，待音频采集接入后可用。</p>
        </div>}
        {page === "about" && <div className="about-page"><span className="about-mark"><span /></span><h2>轻录<span>Casual Record</span></h2><p>轻一点，记录就简单一点。</p><div className="about-details"><span>版本<strong>{version} · 界面预览</strong></span><span>发行方式<strong>Windows 便携版</strong></span><span>数据位置<strong>程序旁的 data 文件夹</strong></span></div><div className="about-actions"><button type="button" className="secondary-button" onClick={() => setDialog("notice")}>查看说明</button><button type="button" className="primary-button" onClick={() => setDialog("reset")}>重置示例</button></div><span className="about-footnote">Tauri + React · 为轻量记录而做</span></div>}

        <ThemeDialog open={themeOpen} theme={settings.theme} disabled={!ready} onClose={() => setThemeOpen(false)} onChange={theme => onUpdate({ theme })} />
        <Dialog open={dialog === "notice"} onClose={() => setDialog("none")} eyebrow="QUICK NOTE" title="关于轻录" description="轻录是一款 Windows 便携录屏工具。配置和 WebView 缓存随程序目录携带，录制文件默认保存在程序旁的 Recordings 文件夹。" width={440} />
        <Dialog open={dialog === "reset"} onClose={() => setDialog("none")} title="恢复默认设置？" description="这会把帧率、编码策略和画质偏好恢复为默认值。此操作可以撤回，当前只是界面演示。" width={430} actions={[{ label: "取消", variant: "secondary" }, { label: "恢复默认", variant: "primary", onClick: () => setDialog("none") }]} />
        <Dialog open={dialog === "presets"} onClose={() => setDialog("none")} eyebrow="OUTPUT PRESETS" title="选择预设" description="一键应用一组输出参数，之后仍可在自定义中微调。" width={470}>
          <div className="preset-group-label">内置</div>
          <div className="preset-list" role="radiogroup" aria-label="内置预设">{builtInPresets.map(preset => { const active = sameOutput(outputParamsOf(settings), preset.params); return <PresetItem key={preset.name} name={preset.name} description={preset.description} meta={describeOutput(preset.params)} active={active} onApply={() => { onUpdate(preset.params); setDialog("none"); }} />; })}</div>
          <div className="preset-group-label preset-group-label-spaced">我的预设{settings.userPresets.length > 0 && <span>{settings.userPresets.length}</span>}</div>
          {settings.userPresets.length === 0
            ? <p className="preset-empty">还没有自己的预设。把当前方案保存下来，下次一键套用。</p>
            : <div className="preset-list" role="radiogroup" aria-label="我的预设">{settings.userPresets.map(preset => { const { name, createdAt: _createdAt, ...params } = preset; return <PresetItem key={`${preset.name}-${preset.createdAt}`} name={preset.name} meta={describeOutput(params)} active={sameOutput(outputParamsOf(settings), params)} onApply={() => { onUpdate(params); setDialog("none"); }} onRemove={() => onUpdate({ userPresets: settings.userPresets.filter(item => item !== preset) })} />; })}</div>}
          <form className="preset-save" onSubmit={event => { event.preventDefault(); const name = new FormData(event.currentTarget).get("name"); if (typeof name !== "string" || !name.trim()) return; onUpdate({ userPresets: [...settings.userPresets.filter(item => item.name !== name.trim()), { name: name.trim(), createdAt: Date.now(), ...outputParamsOf(settings) }] }); event.currentTarget.reset(); }}>
            <input name="name" aria-label="预设名称" placeholder="给当前方案起个名字" maxLength={30} autoComplete="off" disabled={!ready} />
            <button type="submit" className="secondary-button preset-save-button" disabled={!ready}>保存当前方案</button>
          </form>
          <p className="preset-current">当前：{describeOutput(outputParamsOf(settings))}</p>
        </Dialog>
        {error && <div className="error-message" role="alert">{error}</div>}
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
