import { useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { Check, Clock, Paperclip, Pencil, Play, Trash2, X } from "lucide-react";
import { usePick } from "../store";
import { spring } from "../ui/motion";

export default function QueuedMessages({
  conversationId,
  working,
}: {
  conversationId: string;
  working: boolean;
}) {
  const {
    messageQueues,
    pausedQueues,
    editQueuedMessage,
    removeQueuedMessage,
    clearQueuedMessages,
    dispatchNextQueued,
  } = usePick(
    "messageQueues",
    "pausedQueues",
    "editQueuedMessage",
    "removeQueuedMessage",
    "clearQueuedMessages",
    "dispatchNextQueued",
  );

  const queue = messageQueues[conversationId] ?? [];
  const paused = Boolean(pausedQueues[conversationId]);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editText, setEditText] = useState("");

  if (queue.length === 0) return null;

  function startEdit(id: string, prompt: string) {
    setEditingId(id);
    setEditText(prompt);
  }

  function saveEdit(id: string) {
    editQueuedMessage(conversationId, id, editText);
    setEditingId(null);
    setEditText("");
  }

  return (
    <div className="queue-panel" role="region" aria-label="Queued messages">
      <div className="queue-head">
        <div className="queue-head-left">
          <Clock size={12} aria-hidden="true" />
          <span>Queued ({queue.length})</span>
          {paused && !working && <span className="queue-paused-tag">Paused</span>}
        </div>
        <div className="queue-head-actions">
          {!working && (
            <button
              type="button"
              className="queue-head-btn primary"
              onClick={() => void dispatchNextQueued(conversationId)}
              title="Send next queued message now"
            >
              <Play size={11} aria-hidden="true" />
              <span>{paused ? "Resume" : "Send next"}</span>
            </button>
          )}
          {queue.length > 1 && (
            <button
              type="button"
              className="queue-head-btn"
              onClick={() => clearQueuedMessages(conversationId)}
              title="Abort all queued messages"
            >
              <Trash2 size={11} aria-hidden="true" />
              <span>Clear all</span>
            </button>
          )}
        </div>
      </div>

      <div className="queue-list">
        <AnimatePresence initial={false}>
          {queue.map((item, idx) => {
            const isEditing = editingId === item.id;
            return (
              <motion.div
                key={item.id}
                className="queue-item"
                initial={{ opacity: 0, y: 6 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, height: 0, marginBottom: 0, paddingTop: 0, paddingBottom: 0 }}
                transition={spring}
              >
                <span className={idx === 0 ? "queue-idx next" : "queue-idx"}>
                  {idx === 0 ? "Next" : `#${idx + 1}`}
                </span>

                {isEditing ? (
                  <div className="queue-edit-wrap">
                    <textarea
                      className="queue-edit-input"
                      rows={2}
                      autoFocus
                      value={editText}
                      onChange={(e) => setEditText(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
                          e.preventDefault();
                          saveEdit(item.id);
                        } else if (e.key === "Escape") {
                          e.preventDefault();
                          setEditingId(null);
                        }
                      }}
                    />
                    <div className="queue-item-actions">
                      <button
                        type="button"
                        className="queue-icon-btn save"
                        onClick={() => saveEdit(item.id)}
                        title="Save (Enter)"
                        aria-label="Save queued message"
                      >
                        <Check size={13} aria-hidden="true" />
                      </button>
                      <button
                        type="button"
                        className="queue-icon-btn"
                        onClick={() => setEditingId(null)}
                        title="Cancel (Esc)"
                        aria-label="Cancel editing"
                      >
                        <X size={13} aria-hidden="true" />
                      </button>
                    </div>
                  </div>
                ) : (
                  <>
                    <div className="queue-item-body">
                      <span className="queue-item-text" title={item.prompt}>
                        {item.prompt || "(attachments only)"}
                      </span>
                      {item.attachments.length > 0 && (
                        <span className="queue-item-att">
                          <Paperclip size={10} aria-hidden="true" />
                          {item.attachments.length}
                        </span>
                      )}
                    </div>
                    <div className="queue-item-actions">
                      <button
                        type="button"
                        className="queue-icon-btn"
                        onClick={() => startEdit(item.id, item.prompt)}
                        title="Edit queued message"
                        aria-label="Edit queued message"
                      >
                        <Pencil size={12} aria-hidden="true" />
                      </button>
                      <button
                        type="button"
                        className="queue-icon-btn danger"
                        onClick={() => removeQueuedMessage(conversationId, item.id)}
                        title="Abort queued message"
                        aria-label="Abort queued message"
                      >
                        <X size={13} aria-hidden="true" />
                      </button>
                    </div>
                  </>
                )}
              </motion.div>
            );
          })}
        </AnimatePresence>
      </div>
    </div>
  );
}
