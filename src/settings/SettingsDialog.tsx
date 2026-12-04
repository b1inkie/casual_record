import { useState, type RefObject } from "react";
import { bitrateKbpsRange, defaultSettings, outputParamsOf, frameRateRange, qualityPresetValues, qualityValueOf, type Quality, type RateControl, type Settings } from "../core/settings";
import { Icon } from "../icons";
import NumberSetting from "../ui/NumberSetting";
import Dropdown from "../ui/Dropdown";
import VideoCodecSetting from "./VideoCodecSetting";
import AudioSettingsFields from "./AudioSettingsFields";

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
      <VideoCodecSetting value={settings.videoCodec ?? "h264"} encoderMode={settings.encoderMode ?? "auto"} mode={settings.rateControl} disabled={!ready} onChange={videoCodec => onUpdate({ videoCodec })} onEncoderModeChange={encoderMode => onUpdate({ encoderMode })} />
      <NumberSetting key={`frame-rate-${resetRevision}`} label="帧率" description="自定义 1–240 FPS，回车或移开焦点保存" value={settings.frameRate} min={frameRateRange.min} max={frameRateRange.max} unit="FPS" integer disabled={!ready} onCommit={frameRate => onUpdate({ frameRate })} />
      <SelectField label="编码策略" description="优先保证画质，或控制目标码率" value={settings.rateControl} options={["quality", "bitrate"] as RateControl[]} labels={{ quality: "品质优先", bitrate: "码率优先" }} onChange={rateControl => onUpdate({ rateControl })} disabled={!ready} />
      {settings.rateControl === "bitrate"
        ? <NumberSetting key={`bitrate-${resetRevision}`} label="目标比特率" description="支持小数，100–500000 kbps" value={settings.bitrate / 1_000} min={bitrateKbpsRange.min} max={bitrateKbpsRange.max} unit="kbps" disabled={!ready} onCommit={kbps => onUpdate({ bitrate: Math.round(kbps * 1_000) })} />
        : <>
          <SelectField label="画质偏好" description="快捷参考档位；也可以直接输入品质值" value={Object.keys(qualityPresetValues).find(key => qualityPresetValues[key as Quality] === qualityValueOf(settings)) ?? "custom"} options={["compact", "balanced", "high", "custom"]} labels={{ compact: "小体积 · Q55", balanced: "均衡画质 · Q75", high: "高画质 · Q90", custom: "自定义" }} onChange={value => { if (value !== "custom") onUpdate({ quality: value as Quality, qualityValue: qualityPresetValues[value as Quality] }); }} disabled={!ready} />
          <NumberSetting key={`quality-${resetRevision}`} label="品质值" description="0–100 整数，越高越清晰、通常也越大。55 省空间 / 75 均衡 / 90 高画质" value={qualityValueOf(settings)} min={0} max={100} unit="/ 100" integer disabled={!ready} onCommit={qualityValue => onUpdate({ qualityValue })} />
          <p className="quality-explanation">这是所选编码器的品质参数，不是画质百分比，也不是 CRF；100 不代表无损，不同编码器相同 Q 不代表相同画质。文件大小随画面变化、分辨率和帧率改变，不能按分数换算。需要控制大小时请用码率优先。</p>
        </>}
      <div className="setting-group-title">音频</div>
      <AudioSettingsFields settings={settings} ready={ready} onUpdate={onUpdate} />
    </div>
    <div className="dialog-footer"><span>更改自动保存</span><button type="button" className="secondary-button" disabled={!ready} onClick={() => { onUpdate(outputParamsOf(defaultSettings)); setResetRevision(value => value + 1); }}>恢复默认</button><button type="button" className="primary-button" onClick={finish}>完成</button></div>
  </dialog>;
}

type SelectFieldProps<T extends string> = { label: string; description?: string; value: T; options: T[]; labels: Record<T, string>; unit?: string; onChange: (value: T) => void; disabled?: boolean };
function SelectField<T extends string>({ label, description, value, options, labels, unit, onChange, disabled }: SelectFieldProps<T>) {
  return <div className="setting-field"><span><strong>{label}</strong>{description && <small>{description}</small>}</span><span className="setting-control"><Dropdown label={label} value={value} options={options.map(option => ({ value: option, label: labels[option] }))} onChange={onChange} disabled={disabled} align="end" />{unit && <span className="setting-unit">{unit}</span>}</span></div>;
}
