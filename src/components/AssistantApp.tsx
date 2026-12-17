/** The chat as it appears in CiraCode's sidebar. */
import { useEffect, useState } from "react";
import { AnimatePresence, MotionConfig } from "motion/react";
import { Layers, Plus } from "lucide-react";
import { usePick } from "../store";
import ChatPicker from "./ChatPicker";
import ChatStage from "./ChatStage";
import ContextMenu from "./ContextMenu";
import ContextModal from "./ContextModal";
import ModelSelectorModal from "./ModelSelectorModal";

export default function AssistantApp() {
  const state = usePick("newChat", "error", "notice", "clearError", "clearNotice");
  const [contextOpen, setContextOpen] = useState(false);

  useEffect(() => {
    if (!state.notice) return;
    const t = setTimeout(state.clearNotice, 3800);
    return () => clearTimeout(t);
  }, [state.notice, state.clearNotice]);

  return (
    <MotionConfig reducedMotion="user">
      <div className="assistant-app">
        <header className="assistant-head">
          <ChatPicker />
          <button type="button" className="icon-btn" aria-label="Context" title="See and control what is sent with your message" onClick={() => setContextOpen(true)}>
            <Layers size={14} aria-hidden="true" />
          </button>
          <button type="button" className="icon-btn" aria-label="New chat" title="New chat" onClick={state.newChat}>
            <Plus size={15} aria-hidden="true" />
          </button>
        </header>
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
        <ContextModal open={contextOpen} onClose={() => setContextOpen(false)} />
        <ModelSelectorModal />
        <ContextMenu />
      </div>
    </MotionConfig>
  );
}
