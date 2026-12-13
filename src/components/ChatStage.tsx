import { Fragment, useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  ArrowDown,
  Bug,
  FolderGit2,
  FolderPlus,
  GitBranch,
  GitCompare,
  Lightbulb,
  Map,
  MessageSquare,
  PenLine,
  Plus,
  Scale,
} from "lucide-react";
import { ChatMessage } from "../api";
import { useStore } from "../store";
import { providerLabel } from "../labels";
import { rise, softSpring, spring } from "../ui/motion";
import Composer from "./Composer";
import Markdown, { CopyButton } from "./Markdown";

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

function Message({ message }: { message: ChatMessage }) {
  const mine = message.role === "user";
  const tokens = message.inputTokens + message.outputTokens;
  return (
    <motion.article
      className={mine ? "msg user" : "msg assistant"}
      {...rise}
      aria-label={mine ? "You" : providerLabel(message.provider)}
    >
      {!mine && (
        <div className="msg-meta">
          <span className="msg-author">{providerLabel(message.provider)}</span>
          {message.model && <span>{message.model}</span>}
        </div>
      )}
      <div className="msg-body">{mine ? message.content : <Markdown text={message.content} />}</div>
      <div className="msg-tools">
        <CopyButton label="Copy message" text={() => message.content} />
        {tokens > 0 && <span title="Estimated unless the CLI reported usage">{tokens} tokens</span>}
      </div>
    </motion.article>
  );
}

function Working({ text, provider, startedAt }: { text: string; provider: string; startedAt: number }) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(t);
  }, []);
  return (
    <motion.article className="msg assistant" {...rise}>
      <div className="msg-meta">
        <span className="msg-author">{providerLabel(provider)}</span>
        <span className="typing" aria-hidden="true">
          <i />
          <i />
          <i />
        </span>
        <span role="status">working</span>
        <span aria-hidden="true">{Math.max(0, Math.round((now - startedAt) / 1000))}s</span>
      </div>
      {text && (
        <div className="msg-body">
          <Markdown text={text} />
        </div>
      )}
    </motion.article>
  );
}

export default function ChatStage() {
  const {
    bootstrapping,
    projects,
    selectedProjectId,
    projectStats,
    gitChanges,
    conversations,
    selectedConversationId,
    messages,
    activeProvider,
    runningId,
    runStartedAt,
    streamingText,
    sendPrompt,
    newChat,
    selectProject,
    openFolder,
    setPalette,
  } = useStore();

  const [drafts, setDrafts] = useState<Record<string, string>>({});
  const [atBottom, setAtBottom] = useState(true);
  const scrollRef = useRef<HTMLDivElement>(null);

  const project = projects.find((p) => p.id === selectedProjectId);
  const conversation = conversations.find((c) => c.id === selectedConversationId);
  const working = runningId !== null && (runningId === "new" || runningId === selectedConversationId);
  const empty = messages.length === 0 && !working;

  // Each chat (and each workspace's blank chat) keeps its own unsent text.
  const draftKey = selectedConversationId ?? `new:${selectedProjectId ?? "general"}`;
  const draft = drafts[draftKey] ?? "";
  const setDraft = (next: string) => setDrafts((d) => ({ ...d, [draftKey]: next }));

  const toBottom = (behavior: ScrollBehavior) => {
    const el = scrollRef.current;
    el?.scrollTo({ top: el.scrollHeight, behavior });
  };

  useEffect(() => {
    setAtBottom(true);
    toBottom("instant");
  }, [selectedConversationId]);

  // Follow new output only while the reader is already at the end.
  useEffect(() => {
    if (atBottom) toBottom("smooth");
  }, [messages.length, working, streamingText]);

  async function submit() {
    const text = draft;
    setDraft("");
    setAtBottom(true);
    const { ok, conversationId } = await sendPrompt(text);
    // A first message creates the chat, so give the text back under its new id.
    const key = conversationId ?? draftKey;
    if (!ok) setDrafts((d) => ({ ...d, [key]: d[key] || text }));
  }

  const starters = project ? PROJECT_STARTERS : GENERAL_STARTERS;
  const recent = projects.slice(0, 3);

  return (
    <div className={empty ? "chat-stage is-empty" : "chat-stage"}>
      <header className="chat-head">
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
              </>
            ) : (
              <>
                <MessageSquare size={12} aria-hidden="true" />
                <span>General chat, runs in an empty folder</span>
              </>
            )}
          </p>
        </div>
        <button type="button" className="btn-ghost" onClick={newChat} title="New chat (Ctrl+N)">
          <Plus size={14} aria-hidden="true" />
          <span>New chat</span>
        </button>
      </header>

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
                {bootstrapping
                  ? "Loading your workspace..."
                  : project
                    ? gitChanges.length > 0
                      ? `${gitChanges.length} uncommitted ${gitChanges.length === 1 ? "file" : "files"} waiting for review.`
                      : "The agent can read this folder and work in it."
                    : "Nothing here touches your projects."}
              </p>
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
                <Message message={m} />
              </Fragment>
            ))}
            {working && <Working text={streamingText} provider={activeProvider} startedAt={runStartedAt} />}
          </div>
        </div>
      )}

      <motion.div layout="position" transition={softSpring} className="composer-wrap">
        <AnimatePresence>
          {!empty && !atBottom && (
            <motion.button
              type="button"
              className="jump-btn"
              onClick={() => toBottom("smooth")}
              initial={{ opacity: 0, y: 10, x: "-50%" }}
              animate={{ opacity: 1, y: 0, x: "-50%" }}
              exit={{ opacity: 0, y: 8, x: "-50%" }}
              transition={spring}
            >
              <ArrowDown size={13} aria-hidden="true" />
              Latest
            </motion.button>
          )}
        </AnimatePresence>
        <Composer draft={draft} setDraft={setDraft} onSubmit={submit} />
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
