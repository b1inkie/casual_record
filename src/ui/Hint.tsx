import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";

type Placement = "top" | "right" | "bottom" | "left";
type HintProps = {
  content: ReactNode;
  children: ReactNode;
  placement?: Placement;
  delay?: number;
  disabled?: boolean;
};

type Point = { left: number; top: number; placement: Placement };

function candidatesFor(anchor: DOMRect, tip: DOMRect, gap: number): Point[] {
  const center = (value: number, size: number, limit: number) => Math.min(Math.max(value, 8), limit - size - 8);
  return [
    { placement: "top", left: center(anchor.left + anchor.width / 2 - tip.width / 2, tip.width, window.innerWidth), top: anchor.top - tip.height - gap },
    { placement: "bottom", left: center(anchor.left + anchor.width / 2 - tip.width / 2, tip.width, window.innerWidth), top: anchor.bottom + gap },
    { placement: "right", left: anchor.right + gap, top: center(anchor.top + anchor.height / 2 - tip.height / 2, tip.height, window.innerHeight) },
    { placement: "left", left: anchor.left - tip.width - gap, top: center(anchor.top + anchor.height / 2 - tip.height / 2, tip.height, window.innerHeight) },
  ];
}

export default function Hint({ content, children, placement = "top", delay = 350, disabled = false }: HintProps) {
  const anchorRef = useRef<HTMLSpanElement>(null);
  const tipRef = useRef<HTMLDivElement>(null);
  const timer = useRef<number | null>(null);
  const [point, setPoint] = useState<Point | null>(null);
  const [visible, setVisible] = useState(false);

  const show = () => {
    if (disabled || content === null || content === undefined || content === "") return;
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setVisible(true), delay);
  };
  const hide = () => {
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = null;
    setVisible(false);
    setPoint(null);
  };

  useLayoutEffect(() => {
    if (!visible) return;
    const anchor = anchorRef.current?.getBoundingClientRect();
    const tip = tipRef.current;
    if (!anchor || !tip) return;
    const update = () => {
      const rect = tip.getBoundingClientRect();
      const all = candidatesFor(anchor, rect, 8);
      const inside = (point: Point) => point.left >= 8 && point.top >= 8 && point.left + rect.width <= window.innerWidth - 8 && point.top + rect.height <= window.innerHeight - 8;
      const ordered = [placement, ...(["top", "bottom", "left", "right"] as Placement[]).filter(item => item !== placement)];
      const preferred = ordered.map(item => all.find(point => point.placement === item)!).find(inside);
      const chosen = preferred ?? all.reduce((best, point) => {
        const overflow = (point: Point) => Math.max(0, 8 - point.left) + Math.max(0, 8 - point.top) + Math.max(0, point.left + rect.width - (window.innerWidth - 8)) + Math.max(0, point.top + rect.height - (window.innerHeight - 8));
        return overflow(point) < overflow(best) ? point : best;
      });
      setPoint(chosen);
    };
    update();
    window.addEventListener("resize", update);
    return () => window.removeEventListener("resize", update);
  }, [visible, placement]);

  return <span ref={anchorRef} className="hint-anchor" onPointerEnter={show} onPointerLeave={hide} onPointerDown={hide} onFocusCapture={show} onBlurCapture={hide}>
    {children}
    {visible && createPortal(<div
      ref={tipRef}
      className={`hint hint-${point?.placement ?? placement} ${point ? "hint-ready" : ""}`}
      role="tooltip"
      style={{ left: point?.left ?? 0, top: point?.top ?? 0, visibility: point ? "visible" : "hidden" }}
    >{content}</div>, document.body)}
  </span>;
}
