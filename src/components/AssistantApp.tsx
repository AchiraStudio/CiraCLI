/** The chat as it appears in CiraCode's sidebar. */
import { useEffect } from "react";
import { AnimatePresence, MotionConfig } from "motion/react";
import { AlertTriangle, FileText, Files, Plus, TextSelect } from "lucide-react";
import type { ContextKey } from "../ide";
import { usePick } from "../store";
import ChatStage from "./ChatStage";
import ContextMenu from "./ContextMenu";
import ModelSelectorModal from "./ModelSelectorModal";

const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

function ContextBar() {
  const { editorContext: context, contextOff, toggleContext } = usePick("editorContext", "contextOff", "toggleContext");
  if (!context) return null;
  const chips: { key: ContextKey; Icon: typeof FileText; text: string }[] = [];
  if (context.file) chips.push({ key: "file", Icon: FileText, text: fileName(context.file) });
  if (context.selection) {
    const { start, end } = context.selection;
    chips.push({ key: "selection", Icon: TextSelect, text: start === end ? `line ${start}` : `lines ${start}-${end}` });
  }
  if (context.problems.length > 0) {
    chips.push({ key: "problems", Icon: AlertTriangle, text: `${context.problems.length} problems` });
  }
  const others = context.openFiles.filter((f) => f !== context.file).length;
  if (others > 0) chips.push({ key: "openFiles", Icon: Files, text: `${others} open` });
  if (chips.length === 0) return null;

  return (
    <div className="assistant-context" role="group" aria-label="Sent with your message">
      {chips.map(({ key, Icon, text }) => {
        const on = !contextOff.includes(key);
        return (
          <button
            key={key}
            type="button"
            className={on ? "chip-btn on" : "chip-btn off"}
            aria-pressed={on}
            title={on ? "Sent with your next message. Click to leave it out." : "Left out. Click to send it."}
            onClick={() => toggleContext(key)}
          >
            <Icon size={11} aria-hidden="true" />
            {text}
          </button>
        );
      })}
    </div>
  );
}

export default function AssistantApp() {
  const state = usePick(
    "conversations",
    "selectedConversationId",
    "selectConversation",
    "newChat",
    "projects",
    "selectedProjectId",
    "error",
    "notice",
    "clearError",
    "clearNotice",
  );
  const project = state.projects.find((p) => p.id === state.selectedProjectId);

  useEffect(() => {
    if (!state.notice) return;
    const t = setTimeout(state.clearNotice, 3800);
    return () => clearTimeout(t);
  }, [state.notice, state.clearNotice]);

  return (
    <MotionConfig reducedMotion="user">
      <div className="assistant">
        <header className="assistant-head">
          <select
            className="assistant-chats"
            aria-label="Conversation"
            title={project?.root ?? "General chat"}
            value={state.selectedConversationId ?? ""}
            onChange={(e) => (e.target.value ? void state.selectConversation(e.target.value) : state.newChat())}
          >
            <option value="">New chat in {project?.name ?? "General"}</option>
            {state.conversations
              .filter((c) => !c.archived)
              .map((c) => (
                <option key={c.id} value={c.id}>
                  {c.title}
                </option>
              ))}
          </select>
          <button type="button" className="icon-btn" aria-label="New chat" title="New chat" onClick={state.newChat}>
            <Plus size={15} aria-hidden="true" />
          </button>
        </header>
        <ContextBar />
        <main className="assistant-stage">
          <AnimatePresence>
            {(state.error || state.notice) && (
              <button
                key="toast"
                type="button"
                className={state.error ? "assistant-toast error" : "assistant-toast"}
                role={state.error ? "alert" : "status"}
                onClick={state.error ? state.clearError : state.clearNotice}
              >
                {state.error || state.notice}
              </button>
            )}
          </AnimatePresence>
          <ChatStage />
        </main>
        <ModelSelectorModal />
        <ContextMenu />
      </div>
    </MotionConfig>
  );
}
