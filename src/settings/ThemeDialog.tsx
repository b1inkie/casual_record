import { useId } from "react";
import { themes, type ThemeId } from "../core/themes";
import { Icon } from "../icons";
import Dialog from "../ui/Dialog";

type ThemeDialogProps = {
  open: boolean;
  theme: ThemeId;
  disabled?: boolean;
  onClose: () => void;
  onChange: (theme: ThemeId) => void;
};

export default function ThemeDialog({ open, theme, disabled, onClose, onChange }: ThemeDialogProps) {
  const groupId = useId();
  return <Dialog open={open} onClose={onClose} title="更换主题" description="选一个舒服的配色，更改立即生效并自动保存。" width={480} className="theme-dialog">
    <div className="theme-grid" role="radiogroup" aria-label="界面主题">
      {themes.map(option => <label key={option.id} className={`theme-choice ${option.id === "apollo" ? "theme-choice-apollo" : ""} ${theme === option.id ? "selected" : ""}`}>
        <input type="radio" name={groupId} value={option.id} checked={theme === option.id} disabled={disabled} onChange={() => onChange(option.id)} aria-label={option.name} />
        <span className="theme-preview" data-theme={option.id} aria-hidden="true">
          <span className="theme-preview-header"><i /><i /><i /></span>
          <span className="theme-preview-body"><span className="theme-preview-sidebar"><i /><i /><i /></span><span className="theme-preview-content">{option.id === "apollo" && <span className="theme-preview-sun" />}<i /><i /></span></span>
        </span>
        <span className="theme-choice-heading"><strong>{option.name}</strong><span className="theme-choice-check" aria-hidden="true">{theme === option.id && <Icon name="check" size={13} />}</span></span>
        <span className="theme-choice-description">{option.description}</span>
      </label>)}
    </div>
  </Dialog>;
}
