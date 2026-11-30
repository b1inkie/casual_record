import { Icon, type IconName } from "../icons";

type ToggleProps = {
  label: string;
  description: string;
  icon: IconName;
  checked: boolean;
  disabled: boolean;
  onChange: () => void;
};

export default function Toggle({ label, description, icon, checked, disabled, onChange }: ToggleProps) {
  return <button type="button" className="toggle-row" role="switch" aria-label={label} aria-checked={checked} disabled={disabled} onClick={onChange}>
    <span className={`option-icon ${checked ? "enabled" : ""}`}><Icon name={icon} /></span>
    <span className="toggle-copy"><strong>{label}</strong><small>{description}</small></span>
    <span className={`switch ${checked ? "on" : ""}`}><span /></span>
  </button>;
}
