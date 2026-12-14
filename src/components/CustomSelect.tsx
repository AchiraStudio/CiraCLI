import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "motion/react";
import { Check, ChevronDown } from "lucide-react";
import { spring } from "../ui/motion";

export interface SelectOption {
  value: string;
  label: string;
  hint?: string;
  disabled?: boolean;
}

interface Props {
  id?: string;
  value: string;
  options: SelectOption[];
  onChange: (value: string) => void;
  placeholder?: string;
  disabled?: boolean;
  className?: string;
  "aria-label"?: string;
  title?: string;
  compact?: boolean;
}

export default function CustomSelect({
  id,
  value,
  options,
  onChange,
  placeholder = "Select...",
  disabled = false,
  className = "",
  "aria-label": ariaLabel,
  title,
  compact = false,
}: Props) {
  const [open, setOpen] = useState(false);
  const [activeIdx, setActiveIdx] = useState(0);
  const [coords, setCoords] = useState<{ left: number; top: number; width: number; up: boolean }>({
    left: 0,
    top: 0,
    width: 180,
    up: false,
  });

  const triggerRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);

  const selected = options.find((o) => o.value === value);

  useEffect(() => {
    if (!open) return;
    const idx = Math.max(
      0,
      options.findIndex((o) => o.value === value && !o.disabled),
    );
    setActiveIdx(idx);
  }, [open, value, options]);

  useLayoutEffect(() => {
    if (!open || !triggerRef.current) return;
    const rect = triggerRef.current.getBoundingClientRect();
    const estHeight = Math.min(260, options.length * 34 + 16);
    const spaceBelow = window.innerHeight - rect.bottom - 10;
    const up = spaceBelow < estHeight && rect.top > estHeight;
    const width = Math.max(rect.width, 160);
    const left = Math.min(rect.left, window.innerWidth - width - 8);
    const top = up ? Math.max(8, rect.top - 6) : rect.bottom + 6;
    setCoords({ left: Math.max(8, left), top, width, up });
  }, [open, options.length]);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      const t = e.target as Node;
      if (triggerRef.current?.contains(t) || menuRef.current?.contains(t)) return;
      setOpen(false);
    };
    const onScroll = (e: Event) => {
      if (menuRef.current?.contains(e.target as Node)) return;
      setOpen(false);
    };
    const onResize = () => setOpen(false);
    window.addEventListener("mousedown", onDown);
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("resize", onResize);
    return () => {
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("resize", onResize);
    };
  }, [open]);

  function pick(opt: SelectOption) {
    if (opt.disabled) return;
    onChange(opt.value);
    setOpen(false);
    triggerRef.current?.focus();
  }

  function handleKey(e: React.KeyboardEvent<HTMLButtonElement>) {
    if (disabled) return;
    if (!open) {
      if (e.key === "ArrowDown" || e.key === "ArrowUp" || e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        setOpen(true);
      }
      return;
    }
    if (e.key === "Escape") {
      e.preventDefault();
      setOpen(false);
      return;
    }
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setActiveIdx((i) => (i + 1) % Math.max(1, options.length));
      return;
    }
    if (e.key === "ArrowUp") {
      e.preventDefault();
      setActiveIdx((i) => (i - 1 + options.length) % Math.max(1, options.length));
      return;
    }
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      const opt = options[activeIdx];
      if (opt) pick(opt);
    }
  }

  return (
    <>
      <button
        ref={triggerRef}
        id={id}
        type="button"
        role="combobox"
        aria-expanded={open}
        aria-haspopup="listbox"
        aria-label={ariaLabel}
        title={title}
        disabled={disabled}
        className={`cselect-trigger ${compact ? "compact" : ""} ${open ? "open" : ""} ${className}`}
        onClick={() => !disabled && setOpen((v) => !v)}
        onKeyDown={handleKey}
      >
        <span className="cselect-value">
          {selected ? selected.label : <span className="cselect-placeholder">{placeholder}</span>}
        </span>
        <ChevronDown size={13} className="cselect-chevron" aria-hidden="true" />
      </button>

      {createPortal(
        <AnimatePresence>
          {open && (
            <motion.div
              ref={menuRef}
              className="cselect-menu"
              role="listbox"
              style={{
                left: coords.left,
                top: coords.top,
                minWidth: coords.width,
                transformOrigin: coords.up ? "bottom left" : "top left",
              }}
              initial={{ opacity: 0, scale: 0.96, y: coords.up ? "-100%" : 0 }}
              animate={{ opacity: 1, scale: 1, y: coords.up ? "-100%" : 0 }}
              exit={{ opacity: 0, scale: 0.97, y: coords.up ? "-100%" : 0, transition: { duration: 0.1 } }}
              transition={spring}
            >
              {options.map((opt, idx) => {
                const isSel = opt.value === value;
                const isAct = idx === activeIdx;
                return (
                  <button
                    key={opt.value}
                    type="button"
                    role="option"
                    aria-selected={isSel}
                    disabled={opt.disabled}
                    className={`cselect-item ${isSel ? "selected" : ""} ${isAct ? "active" : ""}`}
                    onMouseEnter={() => setActiveIdx(idx)}
                    onClick={() => pick(opt)}
                  >
                    <span className="cselect-item-label">{opt.label}</span>
                    <span className="cselect-item-right">
                      {opt.hint && <span className="cselect-item-hint">{opt.hint}</span>}
                      {isSel && <Check size={13} className="cselect-check" aria-hidden="true" />}
                    </span>
                  </button>
                );
              })}
            </motion.div>
          )}
        </AnimatePresence>,
        document.body,
      )}
    </>
  );
}
