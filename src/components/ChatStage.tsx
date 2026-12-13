import { useEffect, useRef, useState } from "react";
import {
  ArrowUp,
  AtSign,
  ChevronDown,
  Copy,
  FileCode2,
  ListTodo,
  Loader2,
  MessageSquare,
  Plug,
  Plus,
  Shield,
  Square,
} from "lucide-react";
import { ChatMode, useStore } from "../store";

const STARTERS = [
  "Summarize this repository architecture",
  "Review uncommitted git changes",
  "Check available unified MCP tools",
];

function providerLabel(id: string) {
  if (id === "agy") return "Antigravity CLI";
  if (id === "claude_code") return "Claude Code";
  if (id === "gemini_cli") return "Gemini CLI";
  if (id === "codex") return "Codex CLI";
  if (id === "opencode") return "OpenCode";
  return id;
}

const MODE_META: { id: ChatMode; label: string; Icon: typeof MessageSquare }[] = [
  { id: "chat", label: "Accept Edits", Icon: MessageSquare },
  { id: "plan", label: "Plan", Icon: Shield },
  { id: "auto", label: "Autonomous", Icon: ListTodo },
];

export default function ChatStage() {
  const {
    projects,
    selectedProjectId,
    messages,
    providers,
    activeProvider,
    activeModel,
    chatMode,
    sending,
    streamingText,
    mcpServers,
    setModelModalOpen,
    setChatMode,
    sendPrompt,
    cancelRun,
    setCenterView,
    trackFile,
  } = useStore();

  const [draft, setDraft] = useState("");
  const [mentionOpen, setMentionOpen] = useState(false);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const endRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLTextAreaElement>(null);

  const project = projects.find((p) => p.id === selectedProjectId);
  const currentProv = providers.find((p) => p.id === activeProvider) ?? providers[0];
  const currentModelObj = currentProv?.models.find((m) => m.id === activeModel);
  const modelLabel = currentModelObj?.label ?? activeModel;

  const activeMcps = mcpServers.filter(
    (m) => m.enabled && m.targets.includes(activeProvider),
  );

  useEffect(() => {
    endRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [messages.length, sending, streamingText]);

  useEffect(() => {
    const onShortcut = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "m") {
        e.preventDefault();
        setModelModalOpen(true);
      }
    };
    window.addEventListener("keydown", onShortcut);
    return () => window.removeEventListener("keydown", onShortcut);
  }, [setModelModalOpen]);

  async function handleSubmit() {
    if (!draft.trim() || sending) return;
    const text = draft;
    setDraft("");
    setMentionOpen(false);
    await sendPrompt(text);
  }

  function insertMention(text: string) {
    setDraft((d) => `${d}${d.endsWith(" ") || d === "" ? "" : " "}${text} `);
    setMentionOpen(false);
    inputRef.current?.focus();
  }

  function copyMsg(id: string, content: string) {
    navigator.clipboard.writeText(content).catch(() => {});
    setCopiedId(id);
    setTimeout(() => setCopiedId((x) => (x === id ? null : x)), 1500);
  }

  const composer = (floating: boolean) => (
    <div className={floating ? "composer-wrap hero" : "composer-wrap docked"}>
      <div className="composer-glass">
        <div className="composer-row">
          <button
            type="button"
            className="composer-plus"
            title="Insert MCP tool or file reference"
            onClick={() => setMentionOpen((v) => !v)}
            aria-label="Insert MCP tool or file reference"
            aria-expanded={mentionOpen}
          >
            <Plus size={16} aria-hidden="true" />
          </button>

          <label htmlFor="chat-prompt-input" className="sr-only">
            Prompt input
          </label>
          <textarea
            id="chat-prompt-input"
            ref={inputRef}
            rows={1}
            value={draft}
            placeholder="Ask an agent CLI, or type @ for unified MCP tools..."
            onChange={(e) => {
              const v = e.target.value;
              setDraft(v);
              if (v.endsWith("@")) setMentionOpen(true);
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                handleSubmit();
              }
            }}
          />

          <div className="composer-controls">
            <button
              type="button"
              className="model-trigger"
              onClick={() => setModelModalOpen(true)}
              title="Open Agent & Model Selection (Ctrl+M)"
            >
              <span
                className={`cli-dot ${currentProv?.installed ? "ok" : "missing"}`}
                aria-hidden="true"
              />
              <span className="model-trigger-cli">{providerLabel(activeProvider)}</span>
              <span className="model-trigger-name">{modelLabel}</span>
              <ChevronDown size={13} aria-hidden="true" />
            </button>

            {sending ? (
              <button
                type="button"
                className="send-btn stop"
                onClick={cancelRun}
                aria-label="Stop running agent"
                title="Cancel active run"
              >
                <Square size={14} aria-hidden="true" />
              </button>
            ) : (
              <button
                type="button"
                className={`send-btn ${draft.trim() ? "ready" : ""}`}
                onClick={handleSubmit}
                disabled={!draft.trim()}
                aria-label="Send prompt"
              >
                <ArrowUp size={16} aria-hidden="true" />
              </button>
            )}
          </div>
        </div>

        {mentionOpen && (
          <div className="mention-popover" role="menu" aria-label="Quick references">
            <div className="popover-label">
              Unified MCP Tools ({activeMcps.length} active for {providerLabel(activeProvider)})
            </div>
            {activeMcps.length === 0 ? (
              <button
                type="button"
                className="popover-item"
                onClick={() => {
                  setMentionOpen(false);
                  setCenterView("mcp");
                }}
              >
                <span className="popover-row-left">
                  <Plug size={13} aria-hidden="true" />
                  <span>Install or import MCP servers</span>
                </span>
              </button>
            ) : (
              activeMcps.map((m) => (
                <button
                  key={m.id}
                  type="button"
                  className="popover-item"
                  onClick={() => insertMention(`@mcp:${m.name}`)}
                >
                  <span className="popover-row-left">
                    <AtSign size={13} aria-hidden="true" />
                    <span>mcp:{m.name}</span>
                  </span>
                  <span className="popover-tag">{m.transport}</span>
                </button>
              ))
            )}
            {project && (
              <>
                <div className="popover-label">Workspace</div>
                <button
                  type="button"
                  className="popover-item"
                  onClick={() => {
                    trackFile("README.md", "referenced");
                    insertMention("@README.md");
                  }}
                >
                  <span className="popover-row-left">
                    <FileCode2 size={13} aria-hidden="true" />
                    <span>Reference README.md</span>
                  </span>
                  <span className="popover-tag">file</span>
                </button>
              </>
            )}
          </div>
        )}
      </div>

      <div className="composer-footer">
        <div className="mode-capsule" role="radiogroup" aria-label="Execution mode">
          {MODE_META.map(({ id, label, Icon }) => (
            <button
              key={id}
              type="button"
              role="radio"
              aria-checked={chatMode === id}
              className={chatMode === id ? "on" : ""}
              onClick={() => setChatMode(id)}
            >
              <Icon size={12} aria-hidden="true" />
              <span>{label}</span>
            </button>
          ))}
        </div>

        <button
          type="button"
          className="mcp-link-btn"
          onClick={() => setCenterView("mcp")}
        >
          <Plug size={12} aria-hidden="true" />
          <span>{activeMcps.length} unified MCP active</span>
        </button>
      </div>
    </div>
  );

  if (messages.length === 0) {
    return (
      <div className="chat-stage empty-stage">
        <div className="hero-stack">
          <h1 className="hero-title">Where should we start?</h1>
          <p className="hero-sub">
            {project
              ? `Project: ${project.name} (${activeMcps.length} unified MCP tools linked to ${providerLabel(activeProvider)})`
              : "Open a project on the left or run a general workspace session."}
          </p>

          {composer(true)}

          <div className="starter-row">
            {STARTERS.map((s) => (
              <button
                key={s}
                type="button"
                className="starter-btn"
                onClick={() => setDraft(s)}
              >
                {s}
              </button>
            ))}
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="chat-stage thread-stage">
      <div className="messages-scroll">
        <div className="messages-inner">
          {messages.map((m) => (
            <article key={m.id} className={`msg ${m.role}`}>
              <div className="msg-avatar" aria-hidden="true">
                {m.role === "user" ? "U" : providerLabel(m.provider).slice(0, 2).toUpperCase()}
              </div>
              <div className="msg-body">
                <div className="msg-meta">
                  <span className="msg-author">
                    {m.role === "user" ? "You" : providerLabel(m.provider)}
                  </span>
                  {m.model && <span className="msg-chip">{m.model}</span>}
                  {m.inputTokens + m.outputTokens > 0 && (
                    <span className="msg-tokens">{m.inputTokens + m.outputTokens} tok</span>
                  )}
                  <button
                    type="button"
                    className="icon-btn msg-copy"
                    onClick={() => copyMsg(m.id, m.content)}
                    aria-label="Copy message"
                  >
                    <Copy size={12} aria-hidden="true" />
                    {copiedId === m.id && <span className="copied-label">Copied</span>}
                  </button>
                </div>
                <div className="msg-content">{m.content}</div>
              </div>
            </article>
          ))}

          {sending && (
            <article className="msg assistant streaming">
              <div className="msg-avatar" aria-hidden="true">
                <Loader2 size={14} className="spin" />
              </div>
              <div className="msg-body">
                <div className="msg-meta">
                  <span className="msg-author">{providerLabel(activeProvider)}</span>
                  <span className="msg-chip">Running {modelLabel}</span>
                </div>
                <div className="msg-content">
                  {streamingText ? streamingText : "Running CLI task..."}
                </div>
              </div>
            </article>
          )}
          <div ref={endRef} />
        </div>
      </div>
      {composer(false)}
    </div>
  );
}
