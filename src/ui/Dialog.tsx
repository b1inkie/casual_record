import { useEffect, useId, useRef, type CSSProperties, type ReactNode } from "react";
import { Icon } from "../icons";

type DialogAction = { label: string; onClick?: () => void; variant?: "primary" | "secondary"; close?: boolean };
type DialogProps = {
  open: boolean;
  onClose: () => void;
  title: string;
  description?: string;
  eyebrow?: string;
  children?: ReactNode;
  actions?: DialogAction[];
  width?: number;
  dismissible?: boolean;
  className?: string;
};

export default function Dialog({ open, onClose, title, description, eyebrow, children, actions, width = 460, dismissible = true, className = "" }: DialogProps) {
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const lastFocus = useRef<HTMLElement | null>(null);

  useEffect(() => {
    const dialog = ref.current;
    if (!dialog) return;
    if (open && !dialog.open) {
      lastFocus.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);

  useEffect(() => {
    const dialog = ref.current;
    if (!dialog) return;
    const onCloseEvent = () => {
      // close is queued: a prior session may finish closing after the same dialog reopens.
      if (dialog.open) return;
      (lastFocus.current?.isConnected ? lastFocus.current : null)?.focus();
      onClose();
    };
    dialog.addEventListener("close", onCloseEvent);
    return () => dialog.removeEventListener("close", onCloseEvent);
  }, [onClose]);

  return <dialog
    ref={ref}
    className={`dialog ${className}`}
    style={{ "--dialog-width": `${width}px` } as CSSProperties}
    aria-labelledby={titleId}
    onCancel={event => { if (!dismissible) event.preventDefault(); }}
    onClick={event => {
      if (!dismissible || event.target !== event.currentTarget) return;
      const bounds = ref.current?.getBoundingClientRect();
      if (bounds && (event.clientX < bounds.left || event.clientX > bounds.right || event.clientY < bounds.top || event.clientY > bounds.bottom)) onClose();
    }}
  >
    <div className="dialog-header">
      <div>
        {eyebrow && <p className="eyebrow">{eyebrow}</p>}
        <h2 id={titleId}>{title}</h2>
      </div>
      {dismissible && <button type="button" className="icon-button" aria-label="关闭" onClick={onClose}><Icon name="close" /></button>}
    </div>
    {(description || children) && <div className="dialog-body">
      {description && <p className="dialog-description">{description}</p>}
      {children}
    </div>}
    {actions && actions.length > 0 && <div className="dialog-footer">
      <span className="dialog-footer-note">按 Esc 关闭</span>
      {actions.map(action => <button key={action.label} type="button" className={action.variant === "primary" ? "primary-button" : "secondary-button"} onClick={() => { action.onClick?.(); if (action.close !== false) onClose(); }}>{action.label}</button>)}
    </div>}
  </dialog>;
}
