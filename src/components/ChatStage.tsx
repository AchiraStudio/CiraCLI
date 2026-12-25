import { Fragment, memo, ReactNode, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  ArrowDown,
  Bug,
  Check,
  FolderGit2,
  FolderPlus,
  GitBranch,
  GitFork,
  GitCompare,
  Layers,
  Lightbulb,
  Map,
  MessageSquare,
  PenLine,
  Plus,
  RefreshCw,
  RotateCcw,
  Scale,
  Trash2,
  Copy,
} from "lucide-react";
import {
  api,
  Attachment,
  ChatMessage,
  Conversation,
  errorMessage,
  Part, Usage,
  TaskDiff,
} from "../api";
import { usePick } from "../store";
import { providerLabel } from "../labels";
import { rise, softSpring, spring } from "../ui/motion";
import AttachmentStrip, { ResponseGallery } from "./AttachmentStrip";
import Composer from "./Composer";
import ScheduledMessages from "./ScheduledMessages";
import QueuedMessages from "./QueuedMessages";
import Markdown from "./Markdown";
import Timeline, { unplacedFiles } from "./Timeline";
import { usageText } from "../usage";
import ContextModal from "./ContextModal";
import { isAssistant } from "../remote-bridge";

const PROJECT_STARTERS = [
  { Icon: Map, title: "Map the codebase", prompt: "Explain how this project is organised and where to start reading." },
  { Icon: GitCompare, title: "Review my changes", prompt: "Review the uncommitted git changes and point out real problems." },
  { Icon: Bug, title: "Hunt a bug", prompt: "Help me track down a bug. Here is what happens: " },
];

const GENERAL_STARTERS = [
  { Icon: Lightbulb, title: "Explain an idea", prompt: "Explain this to me simply, with one example: " },
  { Icon: Scale, title: "Compare options", prompt: "Compare these options and recommend one: " },
  { Icon: PenLine, title: "Draft some text", prompt: "Help me write " },
];

/** "4 minutes ago" under a message. */
function ago(iso: string) {
  const at = new Date(iso.includes("T") ? iso : `${iso.replace(" ", "T")}Z`).getTime();
  if (Number.isNaN(at)) return "";
  const seconds = Math.round((at - Date.now()) / 1000);
  const format = new Intl.RelativeTimeFormat("en", { numeric: "auto" });
  if (seconds > -45) return "just now";
  if (seconds > -3600) return format.format(Math.round(seconds / 60), "minute");
  if (seconds > -86400) return format.format(Math.round(seconds / 3600), "hour");
  return format.format(Math.round(seconds / 86400), "day");
}

/** An icon-only action under a message. */
function Action({
  label,
  onClick,
  disabled,
  danger,
  onBlur,
  children,
}: {
  label: string;
  onClick: () => void;
  disabled?: boolean;
  danger?: boolean;
  onBlur?: () => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      className={danger ? "msg-action danger" : "msg-action"}
      title={label}
      aria-label={label}
      disabled={disabled}
      onClick={onClick}
      onBlur={onBlur}
    >
      {children}
    </button>
  );
}

function CopyAction({ text }: { text: string }) {
  const [done, setDone] = useState(false);
  return (
    <Action
      label={done ? "Copied" : "Copy"}
      onClick={() =>
        void navigator.clipboard.writeText(text).then(
          () => {
            setDone(true);
            setTimeout(() => setDone(false), 1500);
          },
          () => {},
        )
      }
    >
      {done ? <Check size={14} aria-hidden="true" /> : <Copy size={14} aria-hidden="true" />}
    </Action>
  );
}

// Memoized: streaming must not re-render (and re-parse) every earlier message.
const Message = memo(function Message({
  message,
  busy,
  onRetry,
  onRegenerate,
  onDelete,
  onFork,
  onViewChanges,
}: {
  message: ChatMessage;
  busy: boolean;
  onRetry: (id: string) => void;
  onRegenerate: (id: string) => void;
  onDelete: (id: string) => void;
  onFork: (id: string) => void;
  onViewChanges?: () => void;
}) {
  const [confirmDel, setConfirmDel] = useState(false);
  const mine = message.role === "user";
  const tokens = message.inputTokens + message.outputTokens;
  const attachments = message.attachments ?? [];
  const pending = message.id.startsWith("pending-");
  const remove = (
    <Action
      label={confirmDel ? "Click again to delete" : "Delete message"}
      disabled={busy}
      danger={confirmDel}
      onClick={() => (confirmDel ? onDelete(message.id) : setConfirmDel(true))}
      onBlur={() => setConfirmDel(false)}
    >
      <Trash2 size={14} aria-hidden="true" />
    </Action>
  );
  const fork = (
    <Action label="Branch a new chat from here" disabled={busy || pending} onClick={() => onFork(message.id)}>
      <GitFork size={14} aria-hidden="true" />
    </Action>
  );

  if (mine) {
    return (
      <motion.article className="msg user" {...rise} aria-label="You">
        {attachments.length > 0 && (
          <ResponseGallery images={attachments}>
            <AttachmentStrip attachments={attachments} />
          </ResponseGallery>
        )}
        {message.content && <div className="msg-body">{message.content}</div>}
        <div className="msg-tools">
          <span>{ago(message.createdAt)}</span>
          {fork}
          <Action label="Retry from this message" disabled={busy || pending} onClick={() => onRetry(message.id)}>
            <RotateCcw size={14} aria-hidden="true" />
          </Action>
          <CopyAction text={message.content} />
          {remove}
        </div>
      </motion.article>
    );
  }

  const parts = message.parts ?? [];
  const rest = unplacedFiles(parts, attachments, message.content);
  return (
    <motion.article className="msg assistant" {...rise} aria-label={providerLabel(message.provider)}>
      <ResponseGallery images={attachments}>
        {parts.length > 0 ? (
          <Timeline parts={parts} attachments={attachments} onViewChanges={onViewChanges} />
        ) : (
          <div className="msg-body">
            <Markdown text={message.content} attachments={message.attachments} />
          </div>
        )}
        <AttachmentStrip attachments={rest} gallery />
      </ResponseGallery>
      <div className="msg-tools">
        <CopyAction text={message.content} />
        {fork}
        <Action label="Regenerate this reply" disabled={busy} onClick={() => onRegenerate(message.id)}>
          <RefreshCw size={14} aria-hidden="true" />
        </Action>
        {remove}
        <span>
          {providerLabel(message.provider)}
          {message.model ? ` · ${message.model}` : ""} · {ago(message.createdAt)}
          {tokens > 0 ? (
            <span
              title={`${message.inputTokens.toLocaleString()} in${
                message.cachedTokens ? ` (${message.cachedTokens.toLocaleString()} cached)` : ""
              }, ${message.outputTokens.toLocaleString()} out`}
            >
              {` · ${message.usageEstimated ? "about " : ""}${tokens.toLocaleString()} tokens`}
            </span>
          ) : null}
        </span>
      </div>
    </motion.article>
  );
});

/** `42s`, `3:07`, `1:02:09`: long runs stay readable. */
function elapsed(seconds: number) {
  if (seconds < 60) return `${seconds}s`;
  const two = (n: number) => String(n).padStart(2, "0");
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  return h > 0 ? `${h}:${two(m)}:${two(seconds % 60)}` : `${m}:${two(seconds % 60)}`;
}

/** Controls for a task chat: what its isolated workspace changed, and what to do with it. */
function TaskBar({ conversation, busy }: { conversation: Conversation; busy: boolean }) {
  const { applyTask, discardTask } = usePick("applyTask", "discardTask");
  const [diff, setDiff] = useState<TaskDiff | null>(null);
  const [confirm, setConfirm] = useState(false);
  const [error, setError] = useState("");
  const isolated = Boolean(conversation.workdir);
  // A reviewer looks at someone else's workspace, which is not its to merge or delete.
  const owns = conversation.role !== "review";

  useEffect(() => {
    setDiff(null);
    setConfirm(false);
    setError("");
  }, [conversation.id, busy]);

  async function toggleDiff() {
    if (diff) return setDiff(null);
    try {
      setDiff(await api.taskDiff(conversation.id));
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  return (
    <div className="task-bar">
      <div className="task-bar-row">
        <span className="tiny-tag accent">{conversation.role} task</span>
        <span className="muted-note" title={conversation.workdir}>
          {isolated ? "Isolated workspace (own git worktree)" : "Works in the project folder"}
        </span>
        {isolated && (
          <span className="task-bar-actions">
            <button type="button" className="chip-btn" onClick={toggleDiff}>
              <GitCompare size={12} aria-hidden="true" />
              {diff ? "Hide changes" : "View changes"}
            </button>
            {owns && (
              <>
                <button type="button" className="chip-btn" disabled={busy} onClick={() => applyTask(conversation.id)}>
                  <Check size={12} aria-hidden="true" />
                  Bring into project
                </button>
                <button
                  type="button"
                  className={confirm ? "chip-btn danger" : "chip-btn"}
                  disabled={busy}
                  onClick={() => (confirm ? discardTask(conversation.id) : setConfirm(true))}
                  onBlur={() => setConfirm(false)}
                >
                  <Trash2 size={12} aria-hidden="true" />
                  {confirm ? "Delete its changes?" : "Discard"}
                </button>
              </>
            )}
          </span>
        )}
      </div>
      {error && <div className="task-bar-error">{error}</div>}
      {diff &&
        (diff.files.length === 0 ? (
          <div className="muted-note">No changes yet.</div>
        ) : (
          <pre className="diff-pre task-diff">
            {diff.patch.split("\n").map((line, i) => (
              <div
                key={i}
                className={
                  line.startsWith("+") ? "diff-line add" : line.startsWith("-") ? "diff-line del" : "diff-line"
                }
              >
                {line || " "}
              </div>
            ))}
            {diff.truncated && <div className="diff-line hunk">Diff too long, rest hidden.</div>}
          </pre>
        ))}
    </div>
  );
}

/** Shown to someone with nothing to talk to yet. */
function Setup() {
  const { providers, bootstrapping, setCenterView, refreshProviders, refreshingProviders } = usePick(
    "providers",
    "bootstrapping",
    "setCenterView",
    "refreshProviders",
    "refreshingProviders",
  );
  if (bootstrapping || providers.some((p) => p.installed)) return null;
  return (
    <div className="setup-card">
      <p>
        No agent is available yet. Install Claude Code, Antigravity, Codex, Gemini CLI or OpenCode and sign in to it,
        or add your own API key.
      </p>
      {!isAssistant && <div>
        <button type="button" className="btn-primary" onClick={() => setCenterView("models")}>
          Add an API key
        </button>
        <button type="button" className="btn-ghost" onClick={refreshProviders} disabled={refreshingProviders}>
          {refreshingProviders ? "Looking..." : "Detect again"}
        </button>
      </div>}
    </div>
  );
}

function Working({
  parts,
  activity,
  attachments,
  provider,
  startedAt,
  usage,
}: {
  usage?: Usage;
  parts: Part[];
  activity: string | null;
  attachments: Attachment[];
  provider: string;
  startedAt: number;
}) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(t);
  }, []);
  const status = activity === "thinking" ? "thinking" : activity ? activity : "working";
  return (
    <motion.article className="msg assistant" {...rise} aria-label={providerLabel(provider)}>
      <ResponseGallery images={attachments}>
        <Timeline parts={parts} attachments={attachments} live />
        <AttachmentStrip
          attachments={unplacedFiles(
            parts,
            attachments,
            parts.map((p) => (p.type === "text" ? p.text : "")).join(""),
          )}
          gallery
        />
      </ResponseGallery>
      <div className="working-line">
        <span className="typing" aria-hidden="true">
          <i />
          <i />
          <i />
        </span>
        <span role="status" className="working-status">
          {providerLabel(provider)} · {status}
        </span>
        <span aria-hidden="true">{elapsed(Math.max(0, Math.round((now - startedAt) / 1000)))}</span>
        {usage && <span className="working-usage">{usageText(usage)}</span>}
      </div>
    </motion.article>
  );
}

export default function ChatStage() {
  const { bootstrapping, projects, selectedProjectId, projectStats, gitChanges, conversations, selectedConversationId, messages, activeRuns, leftOpen, sendPrompt, enqueueMessage, retryMessage, regenerateMessage, deleteMessage, forkChat, newChat, selectProject, openFolder, openChangeReview, setPalette, setRemoteModalOpen } = usePick("bootstrapping", "projects", "selectedProjectId", "projectStats", "gitChanges", "conversations", "selectedConversationId", "messages", "activeRuns", "leftOpen", "sendPrompt", "enqueueMessage", "retryMessage", "regenerateMessage", "deleteMessage", "forkChat", "newChat", "selectProject", "openFolder", "openChangeReview", "setPalette", "setRemoteModalOpen");

  const [drafts, setDrafts] = useState<Record<string, string>>({});
  const [pendingFiles, setPendingFiles] = useState<Record<string, Attachment[]>>({});
  const [atBottom, setAtBottom] = useState(true);
  const [contextOpen, setContextOpen] = useState(false);
  const scrollRef = useRef<HTMLDivElement>(null);

  const project = projects.find((p) => p.id === selectedProjectId);
  const conversation = conversations.find((c) => c.id === selectedConversationId);
  const liveRun = selectedConversationId ? activeRuns[selectedConversationId] : undefined;
  const working = Boolean(liveRun);
  const empty = messages.length === 0 && !working;
  // Stable, so memoized messages are not re-rendered by it.
  const viewChanges = useCallback(() => openChangeReview(null), [openChangeReview]);

  // Each chat (and each workspace's blank chat) keeps its own unsent text.
  const draftKey = selectedConversationId ?? `new:${selectedProjectId ?? "general"}`;
  const draft = drafts[draftKey] ?? "";
  const attachments = pendingFiles[draftKey] ?? [];
  const setDraft = (next: string) => setDrafts((d) => ({ ...d, [draftKey]: next }));
  const addAttachments = (items: Attachment[]) =>
    setPendingFiles((p) => ({ ...p, [draftKey]: [...(p[draftKey] ?? []), ...items] }));
  const removeAttachment = (path: string) =>
    setPendingFiles((p) => ({ ...p, [draftKey]: (p[draftKey] ?? []).filter((a) => a.path !== path) }));

  const toBottom = (behavior: ScrollBehavior) => {
    const el = scrollRef.current;
    el?.scrollTo({ top: el.scrollHeight, behavior });
  };

  useEffect(() => {
    setAtBottom(true);
    toBottom("instant");
  }, [selectedConversationId]);

  // Follow new output only while the reader is already at the end. Jumping, not
  // animating, while streaming: a smooth scroll lags and reads as "scrolled up".
  useLayoutEffect(() => {
    if (atBottom) toBottom(working ? "instant" : "smooth");
  }, [
    messages.length,
    working,
    liveRun?.streamingParts,
    liveRun?.streamingAttachments.length,
  ]);

  async function submit() {
    const text = draft;
    const atts = attachments;
    const cmd = text.trim().toLowerCase();
    if (atts.length === 0 && (cmd === "/rc" || cmd === "/remote-control")) {
      setDraft("");
      setRemoteModalOpen(true);
      return;
    }
    if (!text.trim() && atts.length === 0) return;
    setDraft("");
    setPendingFiles((p) => ({ ...p, [draftKey]: [] }));
    if (working && selectedConversationId) {
      enqueueMessage(text, atts, selectedConversationId);
      return;
    }
    setAtBottom(true);
    const { ok, conversationId } = await sendPrompt(text, atts);
    // A first message creates the chat, so give the text back under its new id.
    const key = conversationId ?? draftKey;
    if (!ok) {
      setDrafts((d) => ({ ...d, [key]: d[key] || text }));
      if (atts.length > 0) setPendingFiles((p) => ({ ...p, [key]: p[key]?.length ? p[key] : atts }));
    }
  }

  const { scheduleMessage } = usePick("scheduleMessage");
  async function schedule(at: number) {
    const text = draft;
    const atts = attachments;
    if (await scheduleMessage(text, atts, at)) {
      setDraft("");
      setPendingFiles((p) => ({ ...p, [draftKey]: [] }));
    }
  }

  const starters = project ? PROJECT_STARTERS : GENERAL_STARTERS;
  const recent = projects.slice(0, 3);

  return (
    <div className={empty ? "chat-stage is-empty" : "chat-stage"}>
      {/* CiraCode's sidebar has its own, narrower header. */}
      {!isAssistant && <header className="chat-head">
        <div className="chat-head-text">
          <h1>{conversation?.title ?? "New chat"}</h1>
          <p>
            {project ? (
              <>
                <FolderGit2 size={12} aria-hidden="true" />
                <span className="chat-head-path" title={project.root}>
                  Runs in {project.root}
                </span>
                {projectStats?.gitBranch && (
                  <>
                    <GitBranch size={12} aria-hidden="true" />
                    <span>{projectStats.gitBranch}</span>
                  </>
                )}
                {gitChanges.length > 0 && (
                  <button
                    type="button"
                    className="uncommitted-pill"
                    onClick={() => openChangeReview(null)}
                    title="Inspect diffs, checkpoints, and commit changes"
                  >
                    <GitCompare size={11} aria-hidden="true" />
                    <span>
                      {gitChanges.length} uncommitted {gitChanges.length === 1 ? "file" : "files"}
                    </span>
                  </button>
                )}
              </>
            ) : (
              <>
                <MessageSquare size={12} aria-hidden="true" />
                <span>General chat, runs in an empty folder</span>
              </>
            )}
          </p>
        </div>
        <button
          type="button"
          className="btn-ghost"
          onClick={() => setContextOpen(true)}
          title="See and control what is sent with your message"
        >
          <Layers size={14} aria-hidden="true" />
          <span>Context</span>
        </button>
        <ContextModal open={contextOpen} onClose={() => setContextOpen(false)} />
        {!leftOpen && (
          <button type="button" className="btn-ghost" onClick={newChat} title="New chat (Ctrl+N)">
            <Plus size={14} aria-hidden="true" />
            <span>New chat</span>
          </button>
        )}
      </header>}

      {conversation?.role && <TaskBar conversation={conversation} busy={working} />}

      {empty ? (
        <div className="chat-hero">
          <AnimatePresence mode="wait">
            <motion.div key={draftKey} {...rise}>
              <h2 className="hero-title">
                {project ? (
                  <>
                    What are we building in <span className="ctx-word">{project.name}</span>?
                  </>
                ) : (
                  "What's on your mind?"
                )}
              </h2>
              <p className="hero-sub">
                {bootstrapping ? (
                  "Loading your workspace..."
                ) : project ? (
                  gitChanges.length > 0 ? (
                    <button
                      type="button"
                      className="hero-review-link"
                      onClick={() => openChangeReview(null)}
                    >
                      <GitCompare size={13} aria-hidden="true" />
                      <span>
                        {gitChanges.length} uncommitted {gitChanges.length === 1 ? "file" : "files"} waiting for review
                      </span>
                    </button>
                  ) : (
                    "The agent can read this folder and work in it."
                  )
                ) : (
                  "Nothing here touches your projects."
                )}
              </p>
              <Setup />
            </motion.div>
          </AnimatePresence>
        </div>
      ) : (
        <div
          className="messages-scroll"
          ref={scrollRef}
          onScroll={(e) => {
            const el = e.currentTarget;
            setAtBottom(el.scrollHeight - el.scrollTop - el.clientHeight < 90);
          }}
        >
          <div className="messages-inner" key={selectedConversationId ?? "new"}>
            {messages.map((m, i) => (
              <Fragment key={m.id}>
                {i > 0 && m.provider !== messages[i - 1].provider && (
                  <div className="handoff">
                    Switched to {providerLabel(m.provider)}. It gets the recent messages as context.
                  </div>
                )}
                <Message
                  message={m}
                  busy={working}
                  onRetry={retryMessage}
                  onRegenerate={regenerateMessage}
                  onDelete={deleteMessage}
                  onFork={forkChat}
                  onViewChanges={project ? viewChanges : undefined}
                />
                {conversation?.summaryUpto === m.id && (
                  <details className="compacted">
                    <summary>Messages above were compacted to save context</summary>
                    <Markdown text={conversation.summary} />
                  </details>
                )}
              </Fragment>
            ))}
            {liveRun && (
              <Working
                parts={liveRun.streamingParts}
                activity={liveRun.streamingActivity}
                attachments={liveRun.streamingAttachments}
                provider={liveRun.provider}
                startedAt={liveRun.startedAt}
                usage={liveRun.usage}
              />
            )}
          </div>
        </div>
      )}

      <motion.div layout="position" transition={softSpring} className="composer-wrap">
        <AnimatePresence>
          {!empty && !atBottom && (
            <motion.button
              type="button"
              className="jump-btn"
              aria-label="Jump to the latest message"
              title="Jump to the latest message"
              onClick={() => toBottom("smooth")}
              initial={{ opacity: 0, y: 10, x: "-50%" }}
              animate={{ opacity: 1, y: 0, x: "-50%" }}
              exit={{ opacity: 0, y: 8, x: "-50%" }}
              transition={spring}
            >
              <ArrowDown size={16} aria-hidden="true" />
            </motion.button>
          )}
        </AnimatePresence>
        {selectedConversationId && (
          <QueuedMessages conversationId={selectedConversationId} working={working} />
        )}
        <ScheduledMessages conversationId={selectedConversationId} />
        <Composer
          draft={draft}
          setDraft={setDraft}
          attachments={attachments}
          addAttachments={addAttachments}
          removeAttachment={removeAttachment}
          onSubmit={submit}
          onSchedule={schedule}
        />
      </motion.div>

      {empty && (
        <div className="chat-after">
          <div className="starter-row">
            {starters.map(({ Icon, title, prompt }, i) => (
              <motion.button
                key={title}
                type="button"
                className="starter-btn"
                onClick={() => {
                  setDraft(prompt);
                  document.getElementById("chat-input")?.focus();
                }}
                initial={{ opacity: 0, y: 14 }}
                animate={{ opacity: 1, y: 0 }}
                whileHover={{ y: -3 }}
                transition={{ ...spring, delay: i * 0.05 }}
              >
                <Icon size={15} aria-hidden="true" />
                <span>{title}</span>
              </motion.button>
            ))}
          </div>

          {!project && !bootstrapping && (
            <div className="jump-projects">
              <span>{recent.length > 0 ? "Or work on a project:" : "Want the agent to work on code?"}</span>
              {recent.map((p) => (
                <button key={p.id} type="button" className="chip-btn" onClick={() => selectProject(p.id)} title={p.root}>
                  <FolderGit2 size={12} aria-hidden="true" />
                  {p.name}
                </button>
              ))}
              <button type="button" className="chip-btn" onClick={openFolder}>
                <FolderPlus size={12} aria-hidden="true" />
                Open folder
              </button>
              {projects.length > recent.length && (
                <button type="button" className="chip-btn" onClick={() => setPalette("workspace")}>
                  All projects
                </button>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
