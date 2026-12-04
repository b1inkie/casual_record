import { useEffect, useState } from "react";
import { audioBitrateOptions, audioChannelsLabels, audioFormatLabels, audioSampleRateOptions, type AudioChannels, type AudioFormat, type Settings } from "../core/settings";
import { desktop, getAudioFormats, type AudioFormatSupport } from "../desktop/bridge";
import Dropdown from "../ui/Dropdown";

type Props = { settings: Settings; ready: boolean; onUpdate: (patch: Partial<Settings>) => void };
export default function AudioSettingsFields({ settings, ready, onUpdate }: Props) {
  const [capabilities, setCapabilities] = useState<AudioFormatSupport[] | null>(null);
  const [loading, setLoading] = useState(desktop);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  useEffect(() => {
    if (!desktop) return;
    let active = true;
    getAudioFormats().then(result => { if (active) setCapabilities(result); }).catch(reason => { if (active) setError(`音频能力检测失败：${String(reason)}`); }).finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, []);
  const support = capabilities?.find(item => item.format === settings.audioFormat);
  const modes = support?.modes ?? [];
  const compatible = modes.filter(mode => mode.sampleRate === settings.audioSampleRate && mode.channels === settings.audioChannels);
  const supportedBitrates = [...new Set(compatible.map(mode => mode.bitrate))].sort((a, b) => a - b);
  const rates = [...new Set(modes.filter(mode => mode.channels === settings.audioChannels).map(mode => mode.sampleRate))].sort((a, b) => a - b);
  const channels = [...new Set(modes.map(mode => mode.channels))];
  const invalid = desktop && capabilities !== null && !compatible.some(mode => mode.bitrate === settings.audioBitrate);
  const locked = !ready || loading;
  function update(patch: Partial<Settings>) {
    setError(""); setNotice("");
    if (!desktop) { onUpdate(patch); return; }
    const next = { ...settings, ...patch };
    if (patch.audioBitrate !== undefined && !supportedBitrates.includes(patch.audioBitrate)) { setError("当前采样率与声道不支持该比特率，请选择列表中的可用值。"); return; }
    const candidates = capabilities?.find(item => item.format === next.audioFormat)?.modes.filter(mode =>
      (patch.audioSampleRate === undefined || mode.sampleRate === next.audioSampleRate) &&
      (patch.audioChannels === undefined || mode.channels === next.audioChannels) &&
      (patch.audioBitrate === undefined || mode.bitrate === next.audioBitrate)) ?? [];
    if (!candidates.length) { setError("本机编码器不支持该音频组合，请选择列表中的可用参数。"); return; }
    // On a format/channel/rate switch, retain other values wherever possible.
    candidates.sort((a,b) => Number(b.channels === next.audioChannels) - Number(a.channels === next.audioChannels) || Number(b.sampleRate === next.audioSampleRate) - Number(a.sampleRate === next.audioSampleRate) || Math.abs(a.bitrate-next.audioBitrate)-Math.abs(b.bitrate-next.audioBitrate));
    const selected = candidates[0];
    if (selected.bitrate !== next.audioBitrate || selected.sampleRate !== next.audioSampleRate || selected.channels !== next.audioChannels) setNotice(`已同步为兼容参数：${selected.bitrate} kbps / ${selected.sampleRate.toLocaleString("en-US")} Hz / ${audioChannelsLabels[selected.channels]}`);
    onUpdate({ ...patch, audioBitrate: selected.bitrate, audioSampleRate: selected.sampleRate, audioChannels: selected.channels });
  }
  function field(label: string, description: string, value: string, values: { value: string; label: string; description?: string }[], onChange: (value: string) => void, unit?: string) {
    const options = values.some(item => item.value === value) ? values : [{ value, label: `${value} · 不支持` }, ...values];
    return <div className="setting-field"><span><strong>{label}</strong><small>{description}</small></span><span className="setting-control"><Dropdown label={label} value={value} options={options} disabled={locked || (desktop && capabilities === null)} align="end" onChange={onChange} />{unit && <span className="setting-unit">{unit}</span>}</span></div>;
  }
  return <>
    {field("音频格式", loading ? "正在检测本机音频编码器…" : "选项随本机编码器能力变化", settings.audioFormat, Object.entries(audioFormatLabels).map(([value,label]) => ({ value, label, description: desktop && !capabilities?.find(item => item.format === value)?.modes.length ? "本机编码器不可用" : undefined })), audioFormat => update({ audioFormat: audioFormat as AudioFormat }))}
    {field("比特率", desktop ? "仅列出当前采样率与声道支持的码率" : "越高越清晰，文件也越大", String(settings.audioBitrate), (desktop ? supportedBitrates : audioBitrateOptions).map(value => ({ value: String(value), label: String(value) })), value => update({ audioBitrate: Number(value) }), "kbps")}
    {field("声道", "切换时会同步调整不兼容参数", settings.audioChannels, (desktop ? channels : Object.keys(audioChannelsLabels) as AudioChannels[]).map(value => ({ value, label: audioChannelsLabels[value] })), value => update({ audioChannels: value as AudioChannels }))}
    {field("采样率", desktop ? "本机编码器支持的输出频率" : "人声 44100 Hz 足够，音乐建议 48000 Hz", String(settings.audioSampleRate), (desktop ? rates : audioSampleRateOptions).map(value => ({ value: String(value), label: value.toLocaleString("en-US") })), value => update({ audioSampleRate: Number(value) }), "Hz")}
    {(error || invalid) && <p className="codec-error audio-format-error" role="alert">{error || `${audioFormatLabels[settings.audioFormat]} / ${settings.audioSampleRate.toLocaleString("en-US")} Hz / ${audioChannelsLabels[settings.audioChannels]} 不支持 ${settings.audioBitrate} kbps。${supportedBitrates.length ? `可用：${supportedBitrates.join(" / ")} kbps。` : support?.reason ?? "请更改采样率、声道或音频格式。"}`}</p>}
    {notice && <p className="quality-explanation" role="status">{notice}</p>}
  </>;
}
