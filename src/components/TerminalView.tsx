import { useEffect, useRef } from "react";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { listen } from "@tauri-apps/api/event";
import { api, ExitEvent, OutputEvent } from "../api";
import { useStore } from "../store";
import "@xterm/xterm/css/xterm.css";

const decode = (b64: string) => Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));

// Matches --panel / --text / --accent in App.css.
const TERM_THEMES = {
  light: {
    background: "#f4ede6",
    foreground: "#231a15",
    cursor: "#c2540f",
    selectionBackground: "rgba(194, 84, 15, 0.22)",
  },
  dark: {
    background: "#1f1916",
    foreground: "#f6eee8",
    cursor: "#ff8a3d",
    selectionBackground: "rgba(255, 138, 61, 0.28)",
  },
};

interface Props {
  id: string;
  active: boolean;
  onExit: (id: string, code: number | null) => void;
}

export default function TerminalView({ id, active, onExit }: Props) {
  const host = useRef<HTMLDivElement>(null);
  const fit = useRef<FitAddon | null>(null);
  const term = useRef<Terminal | null>(null);
  const theme = useStore((s) => s.theme);

  useEffect(() => {
    const t = new Terminal({
      fontFamily: '"Cascadia Code", Consolas, monospace',
      fontSize: 13,
      cursorBlink: true,
      theme: TERM_THEMES[useStore.getState().theme],
    });
    const f = new FitAddon();
    t.loadAddon(f);
    t.open(host.current!);
    f.fit();
    term.current = t;
    fit.current = f;

    let disposed = false;
    let lastSeq = 0;
    let ready = false;
    const queue: OutputEvent[] = [];
    const unlisten: Array<() => void> = [];

    const feed = (e: OutputEvent) => {
      if (e.seq > lastSeq) {
        lastSeq = e.seq;
        t.write(decode(e.data));
      }
    };

    (async () => {
      // Listen before attaching so nothing is lost; the sequence number removes duplicates.
      unlisten.push(
        await listen<OutputEvent>("terminal:output", ({ payload }) => {
          if (payload.id !== id) return;
          ready ? feed(payload) : queue.push(payload);
        }),
        await listen<ExitEvent>("terminal:exit", ({ payload }) => {
          if (payload.id === id) onExit(id, payload.exitCode);
        }),
      );
      if (disposed) return;
      const attached = await api.terminalAttach(id, 0);
      t.write(decode(attached.data));
      lastSeq = attached.lastSeq;
      ready = true;
      queue.forEach(feed);
      if (!attached.info.running) onExit(id, attached.info.exitCode);
      api.terminalResize(id, t.cols, t.rows).catch(() => {});
    })();

    const data = t.onData((d) => api.terminalWrite(id, d).catch(() => {}));
    const resize = t.onResize(({ cols, rows }) => api.terminalResize(id, cols, rows).catch(() => {}));
    const observer = new ResizeObserver(() => {
      if (host.current && host.current.offsetParent !== null) f.fit();
    });
    observer.observe(host.current!);

    return () => {
      disposed = true;
      observer.disconnect();
      data.dispose();
      resize.dispose();
      unlisten.forEach((u) => u());
      t.dispose();
    };
  }, [id, onExit]);

  useEffect(() => {
    if (term.current) {
      term.current.options.theme = TERM_THEMES[theme];
    }
  }, [theme]);

  useEffect(() => {
    if (active) {
      fit.current?.fit();
      term.current?.focus();
    }
  }, [active]);

  return <div ref={host} className="terminal-host" style={{ display: active ? "block" : "none" }} />;
}
