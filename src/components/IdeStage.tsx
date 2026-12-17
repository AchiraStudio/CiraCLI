/** CiraCode inside the window: its local server, shown in a frame. */
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { LoaderCircle } from "lucide-react";
import { api } from "../api";
import { editorSrc, phaseText } from "../ide";
import { useStore, usePick } from "../store";

/** Runs one of CiraCode's commands, from a button that belongs to CiraCLI. */
export function tellEditor(command: string) {
  void api.ciracodeTell(useStore.getState().theme, command);
  // So typing goes to what was just opened.
  document.querySelector<HTMLIFrameElement>(".ide-stage iframe")?.focus();
}

export default function IdeStage() {
  const { mode, ciracode, projects, selectedProjectId, switchMode, theme } = usePick("mode", "ciracode", "projects", "selectedProjectId", "switchMode", "theme");
  const frame = useRef<HTMLIFrameElement>(null);
  // Not loaded until first asked for, then kept so the editor is as it was after a visit to Chat.
  const [opened, setOpened] = useState(false);
  if (mode === "code" && !opened) setOpened(true);

  const url = ciracode?.url;
  const src = url && editorSrc(url, projects.find((p) => p.id === selectedProjectId)?.root);

  useEffect(() => {
    if (ciracode?.installed) void api.ciracodeTell(theme);
  }, [theme, ciracode?.installed]);

  // The editor's title bar reports its height, and asks to move the window.
  useEffect(() => {
    useStore.setState({ editorBar: 0, editorTone: null });
    const win = getCurrentWindow();
    // How much of each end of the row CiraCLI's controls cover.
    const room = () => {
      const left = document.querySelector<HTMLElement>(".merged .titlebar-left");
      const right = document.querySelector<HTMLElement>(".merged .titlebar-right");
      if (!left || !right) return;
      frame.current?.contentWindow?.postMessage(
        { type: "ciracli:room", left: left.offsetLeft + left.offsetWidth + 4, right: window.innerWidth - right.offsetLeft + 4 },
        "*",
      );
    };
    const onMessage = (event: MessageEvent) => {
      if (!frame.current || event.source !== frame.current.contentWindow) return;
      if (event.data?.type === "ciracli:shell") {
        const height = Number(event.data.height) || 0;
        const first = !useStore.getState().editorBar && height > 0;
        useStore.setState({ editorBar: height, editorTop: Number(event.data.top) || 0, editorTone: event.data.tone === "dark" || event.data.tone === "light" ? event.data.tone : null });
        // The controls change shape once they share the editor's row.
        if (first) requestAnimationFrame(room);
      } else if (event.data?.type === "ciracli:drag") {
        void invoke("window_drag_reset").then(() => win.startDragging());
      } else if (event.data?.type === "ciracli:maximize") {
        void win.toggleMaximize();
      }
    };
    const sizes = new ResizeObserver(room);
    document.querySelectorAll(".titlebar-left, .titlebar-right").forEach((side) => sizes.observe(side));
    window.addEventListener("message", onMessage);
    return () => {
      sizes.disconnect();
      window.removeEventListener("message", onMessage);
    };
  }, [src]);

  if (!opened) return null;

  const busy = !!ciracode && ciracode.phase !== "idle" && ciracode.phase !== "checking";
  return (
    <main className="ide-stage" style={mode === "code" ? undefined : { display: "none" }}>
      {src ? (
        <iframe ref={frame} title="CiraCode" src={src} allow="clipboard-read; clipboard-write" />
      ) : (
        <div className="ide-wait" role="status">
          {busy ? (
            <>
              <LoaderCircle size={20} aria-hidden="true" className="spin" />
              <p>{phaseText(ciracode)} CiraCode</p>
            </>
          ) : (
            <>
              <p>{ciracode?.error || "CiraCode is stopped."}</p>
              <button type="button" className="btn-primary" onClick={() => void switchMode("code")}>
                Start CiraCode
              </button>
            </>
          )}
        </div>
      )}
    </main>
  );
}
