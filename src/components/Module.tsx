import { ReactNode, useState } from "react";
import { ChevronRight } from "lucide-react";

interface Props {
  /** Persists the open/collapsed state across restarts. */
  id: string;
  title: string;
  summary?: ReactNode;
  summaryTone?: "default" | "accent" | "warn" | "ok";
  action?: ReactNode;
  defaultOpen?: boolean;
  children: ReactNode;
}

/** A clean collapsible inspector section with a compact header and summary pill. */
export default function Module({
  id,
  title,
  summary,
  summaryTone = "default",
  action,
  defaultOpen = false,
  children,
}: Props) {
  const key = `ciracli.acc.${id}`;
  const [open, setOpen] = useState(() => {
    try {
      const saved = localStorage.getItem(key);
      if (saved === "1") return true;
      if (saved === "0") return false;
    } catch {}
    return defaultOpen;
  });

  function toggle() {
    const next = !open;
    try {
      localStorage.setItem(key, next ? "1" : "0");
    } catch {}
    setOpen(next);
  }

  return (
    <section className={`acc-module ${open ? "is-open" : ""}`}>
      <div className="acc-head">
        <button
          type="button"
          className="acc-trigger"
          onClick={toggle}
          aria-expanded={open}
        >
          <ChevronRight
            size={13}
            aria-hidden="true"
            className={open ? "acc-chev open" : "acc-chev"}
          />
          <span className="acc-title">{title}</span>
          {summary !== undefined && (
            <span className={`acc-badge tone-${summaryTone}`}>{summary}</span>
          )}
        </button>
        {action && <div className="acc-action">{action}</div>}
      </div>
      {open && <div className="acc-body">{children}</div>}
    </section>
  );
}
