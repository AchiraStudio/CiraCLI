import { ReactNode, useEffect, useRef } from "react";
import { AnimatePresence, motion } from "motion/react";
import { spring } from "../ui/motion";

interface Props {
  open: boolean;
  onClose: () => void;
  className: string;
  labelledBy?: string;
  label?: string;
  /** Sit near the top instead of the middle. */
  top?: boolean;
  children: ReactNode;
}

const FOCUSABLE =
  'button:not(:disabled):not([tabindex="-1"]), input, select, textarea, a[href]';

function Panel({ onClose, className, labelledBy, label, children }: Omit<Props, "open" | "top">) {
  const ref = useRef<HTMLDivElement>(null);
  const close = useRef(onClose);
  close.current = onClose;
  // Read during the first render, before any autofocus inside moves focus.
  const opener = useRef(document.activeElement as HTMLElement | null);

  // Keep focus inside while open, close on Escape, hand focus back afterwards.
  useEffect(() => {
    const panel = ref.current!;
    if (!panel.contains(document.activeElement)) {
      (panel.querySelector<HTMLElement>("[data-autofocus]") ?? panel).focus();
    }
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        close.current();
        return;
      }
      if (e.key !== "Tab") return;
      const items = panel.querySelectorAll<HTMLElement>(FOCUSABLE);
      const first = items[0];
      const last = items[items.length - 1];
      if (e.shiftKey && (document.activeElement === first || document.activeElement === panel)) {
        e.preventDefault();
        last?.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first?.focus();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      opener.current?.focus?.();
    };
  }, []);

  return (
    <motion.div
      ref={ref}
      className={className}
      role="dialog"
      aria-modal="true"
      aria-labelledby={labelledBy}
      aria-label={label}
      tabIndex={-1}
      initial={{ opacity: 0, scale: 0.95, y: 14 }}
      animate={{ opacity: 1, scale: 1, y: 0 }}
      exit={{ opacity: 0, scale: 0.97, y: 8, transition: { duration: 0.14 } }}
      transition={spring}
    >
      {children}
    </motion.div>
  );
}

export default function Modal({ open, top, ...panel }: Props) {
  return (
    <AnimatePresence>
      {open && (
        <motion.div
          className={top ? "modal-scrim top" : "modal-scrim"}
          role="presentation"
          onMouseDown={(e) => e.target === e.currentTarget && panel.onClose()}
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.16 }}
        >
          <Panel {...panel} />
        </motion.div>
      )}
    </AnimatePresence>
  );
}
