/** What CiraCode sends along with the next message. Each part can be left out. */
import { AlertTriangle, FileText, Files, TextSelect } from "lucide-react";
import type { ContextKey } from "../ide";
import { usePick } from "../store";

const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

export default function ContextChips() {
  const { editorContext: context, contextOff, toggleContext } = usePick("editorContext", "contextOff", "toggleContext");
  if (!context) return null;
  const chips: { key: ContextKey; Icon: typeof FileText; text: string }[] = [];
  if (context.file) chips.push({ key: "file", Icon: FileText, text: fileName(context.file) });
  if (context.selection) {
    const { start, end } = context.selection;
    chips.push({ key: "selection", Icon: TextSelect, text: start === end ? `line ${start}` : `lines ${start}-${end}` });
  }
  const problems = context.problems.length;
  if (problems > 0) chips.push({ key: "problems", Icon: AlertTriangle, text: problems === 1 ? "1 problem" : `${problems} problems` });
  const others = context.openFiles.filter((f) => f !== context.file).length;
  if (others > 0) chips.push({ key: "openFiles", Icon: Files, text: `${others} more open` });
  if (chips.length === 0) return null;

  return (
    <div className="context-chips" role="group" aria-label="Sent with your message">
      {chips.map(({ key, Icon, text }) => {
        const on = !contextOff.includes(key);
        return (
          <button
            key={key}
            type="button"
            className={on ? "context-chip" : "context-chip off"}
            aria-pressed={on}
            title={on ? "Sent with your next message. Click to leave it out." : "Left out. Click to send it."}
            onClick={() => toggleContext(key)}
          >
            <Icon size={11} aria-hidden="true" />
            <span>{text}</span>
          </button>
        );
      })}
    </div>
  );
}
