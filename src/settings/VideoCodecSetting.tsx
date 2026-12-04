import { useEffect, useRef, useState } from "react";
import { encoderModeLabels, type EncoderMode, type RateControl, type VideoCodec } from "../core/settings";
import { desktop, getVideoCodecs, type CodecSupport } from "../desktop/bridge";
import Dropdown from "../ui/Dropdown";

type Props = { value: VideoCodec; encoderMode: EncoderMode; mode: RateControl; disabled: boolean; onChange: (codec: VideoCodec) => void; onEncoderModeChange: (mode: EncoderMode) => void };
export default function VideoCodecSetting({ value, encoderMode, mode, disabled, onChange, onEncoderModeChange }: Props) {
  const [capabilities, setCapabilities] = useState<CodecSupport[] | null>(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(desktop);
  const cache = useRef(new Map<EncoderMode, CodecSupport[]>());
  const generation = useRef(0);
  async function probe(backend: EncoderMode) {
    const cached = cache.current.get(backend);
    if (cached) return cached;
    const result = await getVideoCodecs(backend);
    cache.current.set(backend, result);
    return result;
  }
  useEffect(() => {
    const id = ++generation.current;
    if (!desktop) return;
    setLoading(true); setError(""); setCapabilities(null);
    void probe(encoderMode).then(result => { if (generation.current === id) setCapabilities(result); })
      .catch(reason => { if (generation.current === id) setError(`编码能力检测失败：${String(reason)}`); })
      .finally(() => { if (generation.current === id) setLoading(false); });
    return () => { ++generation.current; };
  }, [encoderMode]);
  const supported = (codec: VideoCodec) => capabilities?.find(item => item.codec === codec)?.[mode];
  const selected = supported(value);
  async function chooseEncoderMode(backend: EncoderMode) {
    if (!desktop) { onEncoderModeChange(backend); return; }
    const id = ++generation.current;
    setLoading(true); setError("");
    try {
      const result = await probe(backend);
      if (generation.current !== id) return;
      const support = result.find(item => item.codec === value)?.[mode];
      if (!support?.supported) { setError(support?.reason ?? `本机不支持所选 ${encoderModeLabels[backend]}编码方式。`); return; }
      setCapabilities(result); onEncoderModeChange(backend);
    } catch (reason) { if (generation.current === id) setError(`编码能力检测失败：${String(reason)}`); }
    finally { if (generation.current === id) setLoading(false); }
  }
  return <>
    <div className="setting-field"><span><strong>视频编码器</strong><small>{loading ? "正在检测本机原生编码能力…" : "H.264 兼容优先；H.265 压缩效率优先"}</small></span><span className="setting-control"><Dropdown label="视频编码器" value={value} options={(["h264", "h265"] as VideoCodec[]).map(codec => ({ value: codec, label: codec === "h264" ? "H.264 / AVC" : "H.265 / HEVC", description: desktop && supported(codec)?.supported === false ? "本机当前策略不可用" : codec === "h264" ? "播放与剪辑兼容性更好" : "需要系统编码支持，播放兼容性较弱" }))} disabled={disabled || loading} align="end" onChange={codec => {
      const support = supported(codec);
      if (desktop && (!support || !support.supported)) { setError(support?.reason ?? "尚未确认本机支持该编码器，请稍后重试。"); return; }
      setError(""); onChange(codec);
    }} /></span></div>
    <div className="setting-field"><span><strong>编码方式</strong></span><span className="setting-control"><Dropdown label="编码方式" value={encoderMode} options={([
      { value: "auto", label: "自动", description: "优先硬件，不可用时使用软件" },
      { value: "hardware", label: "硬件 · GPU", description: "必须使用硬件编码，不允许回退" },
      { value: "software", label: "软件 · CPU", description: "仅使用软件编码器" },
    ] as const).map(option => ({ ...option }))} disabled={disabled || loading} align="end" onChange={backend => void chooseEncoderMode(backend)} /></span></div>
    {(error || selected?.supported === false) && <p className="codec-error" role="alert">{error || selected?.reason} 不会自动替换编码格式，请改选可用编码器或策略。</p>}
    {selected?.supported && selected.encoder && <p className="encoder-detected">本机检测：{selected.encoder.name} · {selected.encoder.hardware ? "硬件" : "软件"}</p>}
  </>;
}
