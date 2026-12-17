/** One labelled row on the Settings page, and the settings the rows edit. */
import { useCallback, useEffect, useRef, useState } from "react";
import { errorMessage } from "../api";
import { usePick } from "../store";
import { AppSettings, tools } from "../tools-api";

export interface SettingsProps {
  settings: AppSettings;
  apply: (patch: Partial<AppSettings>) => void;
}

/** One copy for the whole page: saving from two copies would undo each other's changes. */
export function useSettings() {
  const { showError } = usePick("showError");
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const latest = useRef<AppSettings | null>(null);

  const keep = useCallback((next: AppSettings) => {
    latest.current = next;
    setSettings(next);
  }, []);

  useEffect(() => {
    tools.settingsGet().then(keep, (e) => showError(errorMessage(e)));
  }, [keep, showError]);

  const apply = useCallback(
    (patch: Partial<AppSettings>) => {
      if (!latest.current) return;
      const next = { ...latest.current, ...patch };
      keep(next);
      tools.settingsSet(next).catch((e) => showError(errorMessage(e)));
    },
    [keep, showError],
  );

  return { settings, apply };
}

export function SwitchSetting(props: {
  label: string;
  hint?: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
}) {
  return (
    <div className="setting">
      <div>
        <strong>{props.label}</strong>
        {props.hint && <small>{props.hint}</small>}
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={props.checked}
        aria-label={props.label}
        className={`switch-btn ${props.checked ? "on" : ""}`}
        onClick={() => props.onChange(!props.checked)}
      >
        <span />
      </button>
    </div>
  );
}

export function NumberSetting(props: {
  label: string;
  hint?: string;
  value: number;
  max?: number;
  onChange: (value: number) => void;
}) {
  return (
    <label className="setting">
      <span>
        <strong>{props.label}</strong>
        {props.hint && <small>{props.hint}</small>}
      </span>
      <input
        type="number"
        min={0}
        max={props.max}
        value={props.value}
        onChange={(e) => props.onChange(Math.max(0, Number(e.target.value) || 0))}
      />
    </label>
  );
}
