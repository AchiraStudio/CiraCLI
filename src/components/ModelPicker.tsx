import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Check, ChevronDown, ChevronRight } from "lucide-react";
import type { ProviderStatus } from "../api";
import { groupModels, ModelGroup, variantFor } from "../models";

const WIDTH = 232;
const FLYOUT = 136;

interface Flyout {
  group: ModelGroup;
  top: number;
  /** Opens to the left when there is no room on the right. */
  left: boolean;
}

/**
 * A compact model list. Picking a row keeps the current effort; the arrow on a
 * row opens its effort levels.
 */
export default function ModelPicker({
  provider,
  value,
  onChange,
}: {
  provider: ProviderStatus;
  value: string;
  onChange: (modelId: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const [place, setPlace] = useState({ top: 0, left: 0, maxHeight: 300 });
  const [flyout, setFlyout] = useState<Flyout | null>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const groups = useMemo(() => groupModels(provider.models), [provider.models]);
  const current = provider.models.find((m) => m.id === value);
  const currentGroup = groups.find((g) => g.variants.some((v) => v.id === value));

  const close = (refocus = true) => {
    setOpen(false);
    setFlyout(null);
    if (refocus) trigger.current?.focus();
  };

  const pick = (modelId: string) => {
    onChange(modelId);
    close();
  };

  // Fixed to the window, so a scrolling page cannot clip the list.
  useLayoutEffect(() => {
    if (!open) return;
    const box = trigger.current!.getBoundingClientRect();
    const height = Math.min(menu.current!.scrollHeight, 320);
    const below = window.innerHeight - box.bottom - 12;
    const up = below < height && box.top > below;
    const room = up ? box.top - 12 : below;
    const maxHeight = Math.min(320, room);
    setPlace({
      top: up ? box.top - Math.min(height, maxHeight) - 4 : box.bottom + 4,
      left: Math.max(8, Math.min(box.right - WIDTH, window.innerWidth - WIDTH - 8)),
      maxHeight,
    });
    const rows = menu.current!.querySelectorAll<HTMLButtonElement>(".mp-model");
    (menu.current!.querySelector<HTMLButtonElement>(".mp-model.on") ?? rows[0])?.focus();
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const outside = (e: Event) => {
      const target = e.target as Node;
      if (!menu.current?.parentElement?.contains(target) && !trigger.current?.contains(target)) close(false);
    };
    const resized = () => close(false);
    window.addEventListener("pointerdown", outside, true);
    window.addEventListener("wheel", outside, true);
    window.addEventListener("resize", resized);
    return () => {
      window.removeEventListener("pointerdown", outside, true);
      window.removeEventListener("wheel", outside, true);
      window.removeEventListener("resize", resized);
    };
  }, [open]);

  function showEfforts(group: ModelGroup, row: HTMLElement, focus = false) {
    if (group.variants.length < 2) return setFlyout(null);
    const list = menu.current!;
    const room = window.innerWidth - (place.left + WIDTH);
    setFlyout({ group, top: row.offsetTop - list.scrollTop, left: room < FLYOUT + 8 });
    if (focus) {
      requestAnimationFrame(() =>
        list.parentElement?.querySelector<HTMLButtonElement>(".mp-flyout button[aria-checked='true'], .mp-flyout button")?.focus(),
      );
    }
  }

  function onKeyDown(e: React.KeyboardEvent) {
    const target = e.target as HTMLElement;
    const inFlyout = Boolean(target.closest(".mp-flyout"));
    const items = Array.from(
      menu.current!.parentElement!.querySelectorAll<HTMLButtonElement>(inFlyout ? ".mp-flyout button" : ".mp-model"),
    );
    const at = items.indexOf(target as HTMLButtonElement);
    const backToRow = () => {
      const name = flyout?.group.name;
      setFlyout(null);
      menu.current!.querySelector<HTMLButtonElement>(`.mp-model[data-name="${CSS.escape(name ?? "")}"]`)?.focus();
    };
    if (e.key === "Escape") {
      e.stopPropagation();
      if (inFlyout) backToRow();
      else close();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      items[(at + (e.key === "ArrowDown" ? 1 : items.length - 1)) % items.length]?.focus();
      if (!inFlyout) setFlyout(null);
    } else if (e.key === "ArrowRight" && !inFlyout) {
      const group = groups.find((g) => g.name === target.dataset.name);
      if (group) {
        e.preventDefault();
        showEfforts(group, target.parentElement!, true);
      }
    } else if (e.key === "ArrowLeft" && inFlyout) {
      e.preventDefault();
      backToRow();
    } else if (e.key === "Tab") {
      close(false);
    }
  }

  return (
    <>
      <button
        ref={trigger}
        type="button"
        className="mp-trigger"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={`Model for ${provider.name}`}
        onClick={() => (open ? close() : setOpen(true))}
      >
        <span className="mp-name">{currentGroup?.name ?? (value || "Choose a model")}</span>
        {current?.effort && <span className="mp-effort">{current.effort}</span>}
        <ChevronDown size={13} aria-hidden="true" />
      </button>
      {open &&
        createPortal(
          <div className="mp-pop" style={{ top: place.top, left: place.left, width: WIDTH }} onKeyDown={onKeyDown}>
            <div
              ref={menu}
              className="mp-menu"
              role="menu"
              style={{ maxHeight: place.maxHeight }}
              onScroll={() => setFlyout(null)}
            >
              {groups.map((g) => {
                const on = g === currentGroup;
                return (
                  <div
                    key={g.name}
                    className={flyout?.group === g ? "mp-row open" : "mp-row"}
                    onPointerEnter={() => flyout && flyout.group !== g && setFlyout(null)}
                  >
                    <button
                      type="button"
                      role="menuitemradio"
                      aria-checked={on}
                      data-name={g.name}
                      className={on ? "mp-model on" : "mp-model"}
                      onClick={() => pick(variantFor(g, current?.effort).id)}
                    >
                      <span className="mp-name">{g.name}</span>
                      {on && <Check size={13} aria-hidden="true" />}
                    </button>
                    {g.variants.length > 1 && (
                      <button
                        type="button"
                        tabIndex={-1}
                        className="mp-arrow"
                        aria-label={`Effort levels for ${g.name}`}
                        onPointerEnter={(e) => showEfforts(g, e.currentTarget.parentElement!)}
                        onClick={(e) => showEfforts(g, e.currentTarget.parentElement!, true)}
                      >
                        <ChevronRight size={13} aria-hidden="true" />
                      </button>
                    )}
                  </div>
                );
              })}
            </div>
            {flyout && (
              <div
                className="mp-flyout"
                role="menu"
                aria-label={`Effort for ${flyout.group.name}`}
                style={{ top: flyout.top, width: FLYOUT, ...(flyout.left ? { right: WIDTH + 4 } : { left: WIDTH + 4 }) }}
              >
                <div className="mp-label">Effort</div>
                {flyout.group.variants.map((v) => (
                  <button
                    key={v.id}
                    type="button"
                    role="menuitemradio"
                    aria-checked={v.id === value}
                    className={v.id === value ? "mp-level on" : "mp-level"}
                    onClick={() => pick(v.id)}
                  >
                    <span>{v.effort ?? "Default"}</span>
                    {v.id === value && <Check size={13} aria-hidden="true" />}
                  </button>
                ))}
              </div>
            )}
          </div>,
          document.body,
        )}
    </>
  );
}
