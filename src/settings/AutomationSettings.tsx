import { useEffect, useState } from "react";
import { defaultAutoStop, type AutoStopOptions, type Settings } from "../core/settings";
import NumberSetting from "../ui/NumberSetting";

export function durationText(seconds: number): string {
  return [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60].map(n => String(n).padStart(2, "0")).join(":");
}
export function durationSeconds(text: string): number | null {
  if (!/^\d{1,3}:[0-5]\d:[0-5]\d$/.test(text)) return null;
  const [h,m,s] = text.split(":").map(Number); const value = h * 3600 + m * 60 + s;
  return value >= 1 && value <= 604800 ? value : null;
}
export default function AutomationSettings({ settings, disabled, onUpdate }: { settings: Settings; disabled: boolean; onUpdate: (patch: Partial<Settings>) => void }) {
  const options = { ...defaultAutoStop, ...settings.autoStop };
  const update = (patch: Partial<AutoStopOptions>) => onUpdate({ autoStop: { ...options, ...patch } });
  const [duration, setDuration] = useState(durationText(options.seconds));
  const [error, setError] = useState("");
  useEffect(() => { setDuration(durationText(options.seconds)); setError(""); }, [options.seconds]);
  function commitDuration() {
    const seconds = durationSeconds(duration);
    if (seconds === null) { setError("请输入 00:00:01–168:00:00 格式的时长。"); return; }
    setError("");setDuration(durationText(seconds));update({ seconds });
  }
  return <div className="automation-page">
    <section className="settings-section"><h2 className="section-heading">自动结束录制<span /></h2>
      <fieldset className="automation-options" disabled={disabled} aria-label="自动结束录制">
        <label className="automation-mode"><input type="radio" name="auto-stop" checked={options.mode === "disabled"} onChange={() => update({ mode: "disabled" })} /><span>禁用</span><small>仅手动停止</small></label>
        <div className="automation-option"><label className="automation-mode"><input type="radio" name="auto-stop" checked={options.mode === "duration"} onChange={() => update({ mode: "duration" })} /><span>按录制时长</span></label><div className="automation-value"><span>最长</span><input aria-label="最长录制时长" className="automation-duration" value={duration} placeholder="01:00:00" disabled={disabled || options.mode !== "duration"} aria-invalid={!!error} onChange={event => { setDuration(event.target.value); setError(""); }} onBlur={commitDuration} onKeyDown={event => { if (event.key === "Enter") { event.preventDefault(); commitDuration(); } }} /></div></div>
        <div className="automation-option"><label className="automation-mode"><input type="radio" name="auto-stop" checked={options.mode === "size"} onChange={() => update({ mode: "size" })} /><span>按录制文件大小</span></label><NumberSetting label="最大文件大小" description="实际文件大小" value={options.sizeMb} min={1} max={1000000} integer unit="MB" disabled={disabled || options.mode !== "size"} onCommit={sizeMb => update({ sizeMb })} /></div>
        <div className="automation-option"><label className="automation-mode"><input type="radio" name="auto-stop" checked={options.mode === "silence"} onChange={() => update({ mode: "silence" })} /><span>按持续静默时间</span></label><NumberSetting label="持续静默时间" description="音频静默" value={options.silenceSeconds} min={1} max={3600} integer unit="秒" disabled={disabled || options.mode !== "silence"} onCommit={silenceSeconds => update({ silenceSeconds })} /></div>
      </fieldset>
      {error && <p className="setting-validation" role="alert">{error}</p>}
      <p className="panel-note">时长不计暂停时间。大小按实际写入检测，编码缓冲和保存收尾可能使最终文件略超限。</p>
      {options.mode === "silence" && <p className="panel-note">静默阈值为 −50 dBFS，检测所录音频；暂停时不累计。{!settings.systemAudio && !settings.microphone ? "请先在声音页开启系统声音或麦克风，否则无法开录。" : "有底噪时可优先关闭不需要的音源。"}</p>}
    </section>
    <section className="settings-section"><h2 className="section-heading">达到条件后<span /></h2>
      <fieldset className="automation-options" aria-label="自动结束后的动作" disabled={disabled || options.mode === "disabled"}>
        <label className="automation-mode"><input type="radio" name="auto-action" checked={options.action === "stop"} onChange={() => update({ action: "stop" })} /><span>不执行任何操作</span><small>保存并结束</small></label>
        <label className="automation-mode"><input type="radio" name="auto-action" checked={options.action === "restart"} onChange={() => update({ action: "restart" })} /><span>录制新视频</span><small>保存本段，继续下一段</small></label>
      </fieldset>
      <p className="panel-note">仅自动达到条件时续录，手动停止或发生错误不会重新开始。续录沿用当前目标及输出参数，每段单独保存；切换时可能有短暂缺口，不保证无缝。</p>
      {disabled && <p className="panel-note">录制期间设置已锁定，停止后可修改。</p>}
    </section>
  </div>;
}
