import { useEffect, useId, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { Icon } from "../icons";

type DropdownOption<T extends string> = { value: T; label: string; description?: string };
type DropdownProps<T extends string> = {
  options: DropdownOption<T>[];
  value: T;
  onChange: (value: T) => void;
  label: string;
  disabled?: boolean;
  align?: "start" | "end";
};

export default function Dropdown<T extends string>({ options, value, onChange, label, disabled = false, align = "start" }: DropdownProps<T>) {
  const [open, setOpen] = useState(false);
  const [highlight, setHighlight] = useState(-1);
  const rootRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const labelId = useId();

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: PointerEvent) => { if (!rootRef.current?.contains(event.target as Node)) close(); };
    const onFocusIn = (event: FocusEvent) => { if (!rootRef.current?.contains(event.target as Node)) close(); };
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("focusin", onFocusIn);
    return () => { document.removeEventListener("pointerdown", onPointerDown); document.removeEventListener("focusin", onFocusIn); };
  }, [open]);

  function close() {
    setOpen(false);
    setHighlight(-1);
  }

  function choose(option: DropdownOption<T>) {
    onChange(option.value);
    close();
    triggerRef.current?.focus();
  }

  function focusOption(index: number) {
    setHighlight(index);
    listRef.current?.querySelectorAll<HTMLElement>("[role=option]")[index]?.focus();
  }

  function activeIndex() {
    const items = Array.from(listRef.current?.querySelectorAll<HTMLElement>("[role=option]") ?? []);
    const index = items.indexOf(document.activeElement as HTMLElement);
    return index >= 0 ? index : highlight;
  }

  return <div ref={rootRef} className={`dropdown dropdown-${align}`} onPointerLeave={() => setHighlight(-1)} style={{ "--dropdown-align": align } as CSSProperties}>
    <button
      ref={triggerRef}
      type="button"
      className="dropdown-trigger"
      aria-haspopup="listbox"
      aria-expanded={open}
      aria-labelledby={labelId}
      disabled={disabled}
      onClick={() => { if (open) close(); else { setOpen(true); setHighlight(options.findIndex(option => option.value === value)); } }}
      onKeyDown={event => {
        if (event.key === "ArrowDown" || event.key === "ArrowUp") { event.preventDefault(); const current = options.findIndex(option => option.value === value); setOpen(true); focusOption(event.key === "ArrowDown" ? (current < 0 ? 0 : Math.min(current + 1, options.length - 1)) : (current < 0 ? options.length - 1 : Math.max(current - 1, 0))); }
        else if (event.key === "Enter" || event.key === " ") { event.preventDefault(); setOpen(true); focusOption(Math.max(0, options.findIndex(option => option.value === value))); }
        else if (event.key === "Escape" && open) { event.preventDefault(); close(); }
      }}
    >
      <span className="dropdown-value">{options.find(option => option.value === value)?.label ?? value}</span>
      <Icon name="chevron" size={14} />
    </button>
    {open && <ul ref={listRef} className="dropdown-menu" role="listbox" aria-labelledby={labelId} onKeyDown={event => {
      if (event.key === "Escape") { event.preventDefault(); event.stopPropagation(); close(); triggerRef.current?.focus(); }
      else if (event.key === "Tab") close();
      else if (event.key === "ArrowDown") { event.preventDefault(); focusOption(Math.min(activeIndex() + 1, options.length - 1)); }
      else if (event.key === "ArrowUp") { event.preventDefault(); focusOption(Math.max(activeIndex() - 1, 0)); }
      else if (event.key === "Home" || event.key === "End") { event.preventDefault(); focusOption(event.key === "Home" ? 0 : options.length - 1); }
      else if (event.key === "Enter" || event.key === " ") { event.preventDefault(); const option = options[activeIndex()]; if (option) choose(option); }
    }}>
      {options.map((option, index) => <li
        key={option.value}
        role="option"
        aria-selected={option.value === value}
        tabIndex={-1}
        onPointerEnter={() => setHighlight(index)}
        onClick={() => choose(option)}
      >
        <span className="dropdown-option-copy">
          <span className="dropdown-option-label">{option.label}</span>
          {option.description && <span className="dropdown-option-description">{option.description}</span>}
        </span>
        {option.value === value && <span className="dropdown-option-check"><Icon name="check" size={14} /></span>}
      </li>)}
    </ul>}
  </div>;
}

export function DropdownField<T extends string>({ label, description, children }: { label: string; description?: string; children: ReactNode }) {
  return <div className="dropdown-field">
    <span className="dropdown-field-copy"><span className="dropdown-field-label">{label}</span>{description && <span className="dropdown-field-description">{description}</span>}</span>
    {children}
  </div>;
}
