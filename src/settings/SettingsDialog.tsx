import { useState, type RefObject } from "react";
import { audioBitrateOptions, audioChannelsLabels, audioFormatLabels, audioSampleRateOptions, bitrateKbpsRange, defaultSettings, frameRateRange, type AudioChannels, type AudioFormat, type Quality, type RateControl, type Settings } from "../core/settings";
import { Icon } from "../icons";
import NumberSetting from "../ui/NumberSetting";
import Dropdown from "../ui/Dropdown";

type SettingsDialogProps = {
  dialogRef: RefObject<HTMLDialogElement | null>;
  settings: Settings;
  ready: boolean;
  onUpdate: (patch: Partial<Settings>) => void;
};

export default function SettingsDialog({ dialogRef, settings, ready, onUpdate }: SettingsDialogProps) {
  const [resetRevision, setResetRevision] = useState(0);

  function finish() {
    const invalid = dialogRef.current?.querySelector<HTMLInputElement>("input:invalid");
    if (invalid) {
      invalid.reportValidity();
      invalid.focus();
      return;
    }
    dialogRef.current?.close();
  }
  return <dialog ref={dialogRef} className="settings-dialog" aria-labelledby="settings-title" onClick={e => { if (e.target === e.currentTarget) dialogRef.current?.close(); }}>
    <div className="dialog-header"><div><p className="eyebrow">MAKE IT YOURS</p><h2 id="settings-title">自定义输出</h2></div><button type="button" className="icon-button" aria-label="关闭设置" onClick={() => dialogRef.current?.close()}><Icon name="close" /></button></div>
    <div className="settings-fields">
      <div className="setting-group-title">视频</div>
      <NumberSetting key={`frame-rate-${resetRevision}`} label="帧率" description="自定义 1–240 FPS，回车或移开焦点保存" value={settings.frameRate} min={frameRateRange.min} max={frameRateRange.max} unit="FPS" integer disabled={!ready} onCommit={frameRate => onUpdate({ frameRate })} />
      <SelectField label="编码策略" description="优先保证画质，或控制目标码率" value={settings.rateControl} options={["quality", "bitrate"] as RateControl[]} labels={{ quality: "品质优先", bitrate: "码率优先" }} onChange={rateControl => onUpdate({ rateControl })} disabled={!ready} />
      {settings.rateControl === "bitrate"
        ? <NumberSetting key={`bitrate-${resetRevision}`} label="目标比特率" description="支持小数，100–500000 kbps" value={settings.bitrate / 1_000} min={bitrateKbpsRange.min} max={bitrateKbpsRange.max} unit="kbps" disabled={!ready} onCommit={kbps => onUpdate({ bitrate: Math.round(kbps * 1_000) })} />
        : <SelectField label="画质偏好" description="以选定画质为目标，码率由编码器调节" value={settings.quality} options={["compact", "balanced", "high"] as Quality[]} labels={{ compact: "小体积", balanced: "均衡画质", high: "高画质" }} onChange={quality => onUpdate({ quality })} disabled={!ready} />}
      <div className="setting-group-title">音频</div>
      <SelectField label="音频格式" description="容器内使用的音频编码" value={settings.audioFormat} options={Object.keys(audioFormatLabels) as AudioFormat[]} labels={audioFormatLabels} onChange={audioFormat => onUpdate({ audioFormat })} disabled={!ready} />
      <SelectField label="比特率" description="越高越清晰，文件也越大" value={String(settings.audioBitrate)} options={audioBitrateOptions.map(String)} labels={Object.fromEntries(audioBitrateOptions.map(value => [String(value), String(value)]))} unit="kbps" onChange={value => onUpdate({ audioBitrate: Number(value) })} disabled={!ready} />
      <SelectField label="声道" description="立体声保留左右声道" value={settings.audioChannels} options={Object.keys(audioChannelsLabels) as AudioChannels[]} labels={audioChannelsLabels} onChange={audioChannels => onUpdate({ audioChannels })} disabled={!ready} />
      <SelectField label="采样率" description="人声 44100 Hz 足够，音乐建议 48000 Hz" value={String(settings.audioSampleRate)} options={audioSampleRateOptions.map(String)} labels={Object.fromEntries(audioSampleRateOptions.map(value => [String(value), value.toLocaleString("en-US")]))} unit="Hz" onChange={value => onUpdate({ audioSampleRate: Number(value) })} disabled={!ready} />
    </div>
    <div className="dialog-footer"><span>更改自动保存</span><button type="button" className="secondary-button" disabled={!ready} onClick={() => { onUpdate({ ...defaultSettings, theme: settings.theme }); setResetRevision(value => value + 1); }}>恢复默认</button><button type="button" className="primary-button" onClick={finish}>完成</button></div>
  </dialog>;
}

type SelectFieldProps<T extends string> = { label: string; description?: string; value: T; options: T[]; labels: Record<T, string>; unit?: string; onChange: (value: T) => void; disabled?: boolean };
function SelectField<T extends string>({ label, description, value, options, labels, unit, onChange, disabled }: SelectFieldProps<T>) {
  return <div className="setting-field"><span><strong>{label}</strong>{description && <small>{description}</small>}</span><span className="setting-control"><Dropdown label={label} value={value} options={options.map(option => ({ value: option, label: labels[option] }))} onChange={onChange} disabled={disabled} align="end" />{unit && <span className="setting-unit">{unit}</span>}</span></div>;
}
