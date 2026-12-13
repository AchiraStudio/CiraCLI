import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  ArrowUp,
  AtSign,
  ChevronDown,
  FileText,
  ListTodo,
  Pencil,
  Plug,
  Plus,
  Shield,
  Square,
} from "lucide-react";
import { api, FileEntry } from "../api";
import { ChatMode, useStore } from "../store";
import { providerLabel } from "../labels";
import { spring } from "../ui/motion";

const MODES: { id: ChatMode; label: string; hint: string; Icon: typeof Pencil }[] = [
  { id: "chat", label: "Accept Edits", hint: "Normal turn, the agent may edit files", Icon: Pencil },
  { id: "plan", label: "Plan", hint: "Explore and plan without changing files", Icon: Shield },
  { id: "auto", label: "Autonomous", hint: "Work through the task with fewer stops", Icon: ListTodo },
];

interface Props {
  draft: string;
  setDraft: (next: string) => void;
  onSubmit: () => void;
}

export default function Composer({ draft, setDraft, onSubmit }: Props) {
  const {
    selectedProjectId,
    providers,
    activeProvider,
    activeModel,
    chatMode,
    runningId,
    selectedConversationId,
    mcpServers,
    setModelModalOpen,
    setChatMode,
    cancelRun,
    setCenterView,
    trackFile,
  } = useStore();

  const [menuOpen, setMenuOpen] = useState(false);
  const [files, setFiles] = useState<FileEntry[]>([]);
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const boxRef = useRef<HTMLDivElement>(null);

  const provider = providers.find((p) => p.id === activeProvider);
  const modelLabel = provider?.models.find((m) => m.id === activeModel)?.label ?? activeModel;
  const tools = mcpServers.filter((m) => m.enabled && m.targets.includes(activeProvider));
  const runningHere = runningId !== null && (runningId === "new" || runningId === selectedConversationId);
  const busyElsewhere = runningId !== null && !runningHere;
  const canSend = draft.trim().length > 0 && runningId === null;

  useLayoutEffect(() => {
    const el = inputRef.current!;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 180)}px`;
  }, [draft]);

  useEffect(() => {
    inputRef.current?.focus();
  }, [selectedConversationId, selectedProjectId]);

  useEffect(() => {
    if (!menuOpen) return;
    setFiles([]);
    if (selectedProjectId) {
      api
        .projectListDir(selectedProjectId, "")
        .then((all) => setFiles(all.filter((f) => !f.isDir).slice(0, 8)), () => {});
    }
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      setMenuOpen(false);
      inputRef.current?.focus();
    };
    const onDown = (e: MouseEvent) => {
      if (!boxRef.current?.contains(e.target as Node)) setMenuOpen(false);
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("mousedown", onDown);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("mousedown", onDown);
    };
  }, [menuOpen, selectedProjectId]);

  function insert(mention: string) {
    const base = draft.replace(/@$/, "");
    setDraft(`${base}${base === "" || base.endsWith(" ") ? "" : " "}${mention} `);
    setMenuOpen(false);
    inputRef.current?.focus();
  }

  return (
    <div className="composer" ref={boxRef}>
      <AnimatePresence>
        {menuOpen && (
          <motion.div
            className="mention-popover"
            role="group"
            aria-label="Add to your message"
            initial={{ opacity: 0, y: 8, scale: 0.97 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 6, transition: { duration: 0.1 } }}
            transition={spring}
          >
            <div className="popover-label">MCP tools for {providerLabel(activeProvider)}</div>
            {tools.map((m) => (
              <button key={m.id} type="button" className="popover-item" onClick={() => insert(`@mcp:${m.name}`)}>
                <span className="popover-row-left">
                  <AtSign size={13} aria-hidden="true" />
                  {m.name}
                </span>
                <span className="popover-tag">{m.transport}</span>
              </button>
            ))}
            {tools.length === 0 && (
              <button type="button" className="popover-item" onClick={() => setCenterView("mcp")}>
                <span className="popover-row-left">
                  <Plug size={13} aria-hidden="true" />
                  No tools yet. Add one in the MCP Hub
                </span>
              </button>
            )}
            {files.length > 0 && <div className="popover-label">Project files</div>}
            {files.map((f) => (
              <button
                key={f.relPath}
                type="button"
                className="popover-item"
                onClick={() => {
                  insert(`@${f.relPath}`);
                  trackFile(f.relPath, "referenced");
                }}
              >
                <span className="popover-row-left">
                  <FileText size={13} aria-hidden="true" />
                  {f.name}
                </span>
              </button>
            ))}
          </motion.div>
        )}
      </AnimatePresence>

      <div className="composer-box">
        <label htmlFor="chat-input" className="sr-only">
          Message
        </label>
        <textarea
          id="chat-input"
          ref={inputRef}
          rows={1}
          value={draft}
          placeholder={
            selectedProjectId ? "Describe a change, or ask about the code" : "Ask anything. No folder is attached."
          }
          onChange={(e) => {
            setDraft(e.target.value);
            if (e.target.value.endsWith("@")) setMenuOpen(true);
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              if (canSend) onSubmit();
            }
          }}
        />

        <div className="composer-bar">
          <button
            type="button"
            className="composer-plus"
            onClick={() => setMenuOpen((v) => !v)}
            aria-label="Add a tool or file"
            title="Add a tool or file (@)"
            aria-expanded={menuOpen}
          >
            <Plus size={17} aria-hidden="true" />
          </button>

          <button
            type="button"
            className="model-trigger"
            onClick={() => setModelModalOpen(true)}
            title="Choose agent and model (Ctrl+M)"
          >
            <span className={`cli-dot ${provider?.installed ? "ok" : "missing"}`} aria-hidden="true" />
            <span className="model-trigger-cli">{providerLabel(activeProvider)}</span>
            <span className="model-trigger-name">{modelLabel}</span>
            {provider && !provider.installed && <span className="model-trigger-warn">not installed</span>}
            <ChevronDown size={13} aria-hidden="true" />
          </button>

          <div className="mode-seg" role="radiogroup" aria-label="Execution mode">
            {MODES.map(({ id, label, hint, Icon }) => (
              <button
                key={id}
                type="button"
                role="radio"
                aria-checked={chatMode === id}
                aria-label={label}
                className={chatMode === id ? "on" : ""}
                onClick={() => setChatMode(id)}
                title={`${label}: ${hint}`}
              >
                {chatMode === id && <motion.span layoutId="mode-pill" className="seg-pill" transition={spring} />}
                <Icon size={12} aria-hidden="true" />
                <span className="mode-label">{label}</span>
              </button>
            ))}
          </div>

          {runningHere ? (
            <motion.button
              key="stop"
              type="button"
              className="send-btn stop"
              onClick={cancelRun}
              aria-label="Stop the running agent"
              title="Stop"
              initial={{ scale: 0.6 }}
              animate={{ scale: 1 }}
              transition={spring}
            >
              <Square size={13} fill="currentColor" aria-hidden="true" />
            </motion.button>
          ) : (
            <motion.button
              key="send"
              type="button"
              className="send-btn"
              onClick={onSubmit}
              disabled={!canSend}
              aria-label="Send message"
              title={busyElsewhere ? "Another chat is still running" : "Send (Enter)"}
              whileHover={canSend ? { scale: 1.08 } : undefined}
              whileTap={canSend ? { scale: 0.9 } : undefined}
              transition={spring}
            >
              <ArrowUp size={17} aria-hidden="true" />
            </motion.button>
          )}
        </div>
      </div>

      <p className="composer-hint">
        {busyElsewhere
          ? "Another chat is still running. You can write here and send when it finishes."
          : "Enter to send, Shift+Enter for a new line, Ctrl+K for everything else."}
      </p>
    </div>
  );
}
