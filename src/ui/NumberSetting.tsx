import { useEffect, useId, useState } from "react";

type NumberSettingProps = {
  label: string;
  description: string;
  value: number;
  min: number;
  max: number;
  unit: string;
  integer?: boolean;
  disabled: boolean;
  onCommit: (value: number) => void;
};

export default function NumberSetting({ label, description, value, min, max, unit, integer = false, disabled, onCommit }: NumberSettingProps) {
  const id = useId();
  const [draft, setDraft] = useState(String(value));
  const [error, setError] = useState("");

  useEffect(() => {
    setDraft(String(value));
    setError("");
  }, [value]);

  function commit() {
    const next = Number(draft);
    if (draft.trim() === "" || !Number.isFinite(next) || next < min || next > max || (integer && !Number.isInteger(next))) {
      setError(`请输入 ${min}–${max} 之间的${integer ? "整数" : "数值"}`);
      return;
    }
    setError("");
    if (next !== value) onCommit(next);
    else setDraft(String(value));
  }

  return <div className="setting-field">
    <label htmlFor={id}><strong>{label}</strong><small id={`${id}-description`}>{description}</small></label>
    <div className="setting-input-stack">
      <div className={`number-setting ${error ? "invalid" : ""}`}>
        <input id={id} aria-label={label} aria-describedby={error ? `${id}-error` : `${id}-description`} aria-invalid={Boolean(error)} type="number" inputMode={integer ? "numeric" : "decimal"} min={min} max={max} step={integer ? 1 : "any"} required value={draft} disabled={disabled} onChange={event => { setDraft(event.target.value); setError(""); }} onBlur={commit} onKeyDown={event => { if (event.key === "Enter") { event.preventDefault(); commit(); } }} />
        <span>{unit}</span>
      </div>
      {error && <span className="setting-validation" id={`${id}-error`} role="alert">{error}</span>}
    </div>
  </div>;
}
