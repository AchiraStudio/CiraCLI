/** Chat and CiraCode: the two ways of working, always one click apart. */
import { motion } from "motion/react";
import { Code2, LoaderCircle, MessageSquare } from "lucide-react";
import { phaseText } from "../ide";
import { usePick } from "../store";
import { spring } from "../ui/motion";

export default function ModeSwitch() {
  const { mode, switchMode, ciracode } = usePick("mode", "switchMode", "ciracode");
  if (!ciracode?.supported) return null;
  const busy = ciracode.phase !== "idle" && ciracode.phase !== "checking";
  const code = busy ? phaseText(ciracode) : "Code";
  const title = !ciracode.installed
    ? "Download CiraCode, the editor, and open this project in it"
    : ciracode.running
      ? `CiraCode is open${ciracode.workspace ? ` on ${ciracode.workspace}` : ""}. Switch to it.`
      : "Open this project in CiraCode";

  return (
    <div className="mode-switch" role="group" aria-label="Mode">
      {(["chat", "code"] as const).map((id) => (
        <button
          key={id}
          type="button"
          className={mode === id ? "seg-btn on" : "seg-btn"}
          aria-pressed={mode === id}
          disabled={id === "code" && busy}
          title={id === "code" ? title : "CiraCLI Chat"}
          onClick={() => void switchMode(id)}
        >
          {mode === id && <motion.span layoutId="app-mode-pill" className="seg-pill" transition={spring} />}
          {id === "chat" ? (
            <MessageSquare size={12} aria-hidden="true" />
          ) : busy ? (
            <LoaderCircle size={12} aria-hidden="true" className="spin" />
          ) : (
            <Code2 size={12} aria-hidden="true" />
          )}
          <span className="seg-label">{id === "chat" ? "Chat" : code}</span>
          {id === "code" && ciracode.running && <i className="mode-live" aria-label="running" />}
        </button>
      ))}
    </div>
  );
}
