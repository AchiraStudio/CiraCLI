import { isAssistant, isRemote } from "../remote-bridge";
import { ClipboardEvent, FormEvent, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  ArrowUp,
  AtSign,
  CalendarClock,
  Camera,
  ChevronDown,
  FileText,
  Link2,
  ListPlus,
  ListTodo,
  Paperclip,
  Pencil,
  Plug,
  Plus,
  Shield,
  Sparkles,
  Square,
  Terminal,
  Upload,
} from "lucide-react";
import { api, Attachment, errorMessage, FileEntry } from "../api";
import { ChatMode, usePick } from "../store";
import { formatContext, providerLabel, modePolicy } from "../labels";
import { spring } from "../ui/motion";
import AttachmentStrip from "./AttachmentStrip";
import ContextChips from "./ContextChips";
import { ScheduleForm } from "./ScheduledMessages";

const MODES: { id: ChatMode; label: string; hint: string; Icon: typeof Pencil }[] = [
  { id: "chat", label: "Accept Edits", hint: "Normal turn, the agent may edit files", Icon: Pencil },
  { id: "plan", label: "Plan", hint: "Explore and plan without changing files", Icon: Shield },
  { id: "auto", label: "Autonomous", hint: "Work through the task with fewer stops", Icon: ListTodo },
];

interface Props {
  draft: string;
  setDraft: (next: string) => void;
  attachments: Attachment[];
  addAttachments: (items: Attachment[]) => void;
  removeAttachment: (path: string) => void;
  onSubmit: () => void;
  onSchedule: (at: number) => void;
}

function fileToBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const result = String(reader.result ?? "");
      const idx = result.indexOf(",");
      resolve(idx >= 0 ? result.slice(idx + 1) : result);
    };
    reader.onerror = () => reject(reader.error ?? new Error("Failed to read file"));
    reader.readAsDataURL(file);
  });
}

export default function Composer({
  draft,
  setDraft,
  attachments,
  addAttachments,
  removeAttachment,
  onSubmit,
  onSchedule,
}: Props) {
  const { selectedProjectId, providers, activeProvider, activeModel, chatMode, activeRuns, selectedConversationId, mcpServers, skills, discoveredSkills, centerView, setModelModalOpen, setRemoteModalOpen, setChatMode, newChat, cancelRun, setCenterView, setRightOpen, trackFile, showError, compactNow, setNewTaskOpen } = usePick("selectedProjectId", "providers", "activeProvider", "activeModel", "chatMode", "activeRuns", "selectedConversationId", "mcpServers", "skills", "discoveredSkills", "centerView", "setModelModalOpen", "setRemoteModalOpen", "setChatMode", "newChat", "cancelRun", "setCenterView", "setRightOpen", "trackFile", "showError", "compactNow", "setNewTaskOpen");

  const [menuOpen, setMenuOpen] = useState(false);
  const [attachOpen, setAttachOpen] = useState(false);
  const [slashIndex, setSlashIndex] = useState(0);
  const [slashDismissed, setSlashDismissed] = useState(false);
  const [urlInput, setUrlInput] = useState("");
  const [scheduleOpen, setScheduleOpen] = useState(false);
  const [attaching, setAttaching] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [files, setFiles] = useState<FileEntry[]>([]);
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const boxRef = useRef<HTMLDivElement>(null);
  const addRef = useRef(addAttachments);
  addRef.current = addAttachments;

  const provider = providers.find((p) => p.id === activeProvider);
  const model = provider?.models.find((m) => m.id === activeModel);
  const modelLabel = model?.label ?? activeModel;
  const tools = mcpServers.filter((m) => m.enabled && m.targets.includes(activeProvider));
  const activeSkills = skills.filter((s) => s.enabled && s.targets.includes(activeProvider));
  const runningHere = Boolean(selectedConversationId && activeRuns[selectedConversationId]);
  const otherRunningCount = Object.keys(activeRuns).filter((id) => id !== selectedConversationId).length;
  const hasContent = draft.trim().length > 0 || attachments.length > 0;
  const canSend = hasContent;

  const slashMatch = !slashDismissed && /^\/([^\s]*)$/.exec(draft);
  const slashQuery = slashMatch ? slashMatch[1].toLowerCase() : null;

  const slashItems = useMemo(() => {
    if (slashQuery === null) return [];
    type SlashEntry = {
      id: string;
      cmd: string;
      desc: string;
      tag: string;
      kind: "workspace" | "skill";
      run: () => void;
    };
    const workspace: SlashEntry[] = [
      { id: "ws:new", cmd: "/new", desc: "Start a new chat", tag: "Workspace", kind: "workspace", run: () => { setDraft(""); newChat(); } },
      { id: "ws:model", cmd: "/model", desc: "Choose agent, model and effort", tag: "Workspace", kind: "workspace", run: () => { setDraft(""); setModelModalOpen(true); } },
      { id: "ws:plan", cmd: "/plan", desc: "Switch to Plan mode (read-only)", tag: "Mode", kind: "workspace", run: () => { setDraft(""); setChatMode("plan"); } },
      { id: "ws:edit", cmd: "/edit", desc: "Switch to Accept Edits mode", tag: "Mode", kind: "workspace", run: () => { setDraft(""); setChatMode("chat"); } },
      { id: "ws:auto", cmd: "/auto", desc: "Switch to Autonomous mode", tag: "Mode", kind: "workspace", run: () => { setDraft(""); setChatMode("auto"); } },
      { id: "ws:compact", cmd: "/compact", desc: "Summarize earlier messages to save context", tag: "Workspace", kind: "workspace", run: () => { setDraft(""); void compactNow(); } },
      ...(isRemote ? [] : [{ id: "ws:rc", cmd: "/rc", desc: "Open Remote Control web link", tag: "Remote", kind: "workspace" as const, run: () => { setDraft(""); setRemoteModalOpen(true); } },
      { id: "ws:remote", cmd: "/remote-control", desc: "Control CiraCLI from another device via web link", tag: "Remote", kind: "workspace" as const, run: () => { setDraft(""); setRemoteModalOpen(true); } }]),
      { id: "ws:task", cmd: "/task", desc: "Start an agent task (research, implement, review)", tag: "Workspace", kind: "workspace", run: () => { setDraft(""); setNewTaskOpen(true); } },
      { id: "ws:files", cmd: "/files", desc: "Open Files & Git review", tag: "View", kind: "workspace", run: () => { setDraft(""); setCenterView("files"); } },
      { id: "ws:terminal", cmd: "/terminal", desc: "Open interactive terminal", tag: "View", kind: "workspace", run: () => { setDraft(""); setCenterView("terminal"); } },
      { id: "ws:mcp", cmd: "/mcp", desc: "Open Unified MCP Hub", tag: "View", kind: "workspace", run: () => { setDraft(""); setCenterView("mcp"); } },
      { id: "ws:skills", cmd: "/skills", desc: "Open Unified Skills library", tag: "View", kind: "workspace", run: () => { setDraft(""); setCenterView("skills"); } },
    ];

    const seen = new Set<string>();
    const skillEntries: SlashEntry[] = [];
    for (const s of skills) {
      const key = s.name.toLowerCase();
      if (seen.has(key)) continue;
      seen.add(key);
      skillEntries.push({
        id: `sk:${s.id}`,
        cmd: `/${s.name}`,
        desc: s.description || "Unified skill",
        tag: s.enabled ? "Skill · active" : "Skill",
        kind: "skill",
        run: () => {
          setDraft(`/${s.name} `);
          inputRef.current?.focus();
        },
      });
    }
    for (const d of discoveredSkills) {
      const key = d.name.toLowerCase();
      if (seen.has(key)) continue;
      seen.add(key);
      skillEntries.push({
        id: `disc:${d.sourceCli}:${d.name}`,
        cmd: `/${d.name}`,
        desc: d.description || `Discovered from ${d.sourceCli}`,
        tag: providerLabel(d.sourceCli),
        kind: "skill",
        run: () => {
          setDraft(`/${d.name} `);
          inputRef.current?.focus();
        },
      });
    }

    const all = [...workspace, ...skillEntries];
    if (!slashQuery) return all.slice(0, 14);
    return all
      .filter((item) => item.cmd.toLowerCase().includes(slashQuery) || item.desc.toLowerCase().includes(slashQuery))
      .slice(0, 14);
  }, [slashQuery, compactNow, setNewTaskOpen, skills, discoveredSkills, newChat, setDraft, setModelModalOpen, setRemoteModalOpen, setChatMode, setCenterView]);

  const slashOpen = slashQuery !== null && slashItems.length > 0;

  useEffect(() => {
    setSlashIndex(0);
  }, [slashQuery]);

  useLayoutEffect(() => {
    const el = inputRef.current!;
    let width = -1;
    const fit = () => {
      width = el.clientWidth;
      el.style.height = "auto";
      el.style.height = `${Math.min(el.scrollHeight, 180)}px`;
    };
    fit();
    const sizes = new ResizeObserver(() => el.clientWidth !== width && fit());
    sizes.observe(el);
    return () => sizes.disconnect();
  }, [draft]);

  useEffect(() => {
    inputRef.current?.focus();
  }, [selectedConversationId, selectedProjectId]);

  useEffect(() => {
    if (!menuOpen && !attachOpen && !scheduleOpen) return;
    if (menuOpen) {
      setFiles([]);
      if (selectedProjectId) {
        api
          .projectListDir(selectedProjectId, "")
          .then((all) => setFiles(all.filter((f) => !f.isDir).slice(0, 8)), () => {});
      }
    }
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      setMenuOpen(false);
      setAttachOpen(false);
      setScheduleOpen(false);
      inputRef.current?.focus();
    };
    const onDown = (e: MouseEvent) => {
      if (!boxRef.current?.contains(e.target as Node)) {
        setMenuOpen(false);
        setAttachOpen(false);
        setScheduleOpen(false);
      }
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("mousedown", onDown);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("mousedown", onDown);
    };
  }, [menuOpen, attachOpen, scheduleOpen, selectedProjectId]);

  // Files dragged in from Explorer. The page reads them itself: letting Tauri do
  // it would stop dragging from working inside CiraCode.
  useEffect(() => {
    if (centerView !== "chat") return;
    const files = (e: DragEvent) => e.dataTransfer?.types.includes("Files");
    const over = (e: DragEvent) => files(e) && setDragging(true);
    // Only when the pointer leaves the window, not each element on the way.
    const leave = (e: DragEvent) => !e.relatedTarget && setDragging(false);
    const drop = async (e: DragEvent) => {
      if (!files(e)) return;
      e.preventDefault();
      setDragging(false);
      const dropped = Array.from(e.dataTransfer!.files);
      setAttaching(true);
      try {
        const added: Attachment[] = [];
        for (const f of dropped) added.push(await api.attachmentAddData(f.name, await fileToBase64(f)));
        if (added.length) addRef.current(added);
      } catch (err) {
        showError(errorMessage(err));
      } finally {
        setAttaching(false);
      }
    };
    window.addEventListener("dragover", over);
    window.addEventListener("dragleave", leave);
    window.addEventListener("drop", drop);
    return () => {
      window.removeEventListener("dragover", over);
      window.removeEventListener("dragleave", leave);
      window.removeEventListener("drop", drop);
    };
  }, [centerView, showError]);

  function insert(mention: string) {
    const base = draft.replace(/@$/, "");
    setDraft(`${base}${base === "" || base.endsWith(" ") ? "" : " "}${mention} `);
    setMenuOpen(false);
    inputRef.current?.focus();
  }

  async function pickFiles() {
    setAttachOpen(false);
    try {
      const chosen = await open({ multiple: true, directory: false, title: "Attach files" });
      if (!chosen) return;
      const paths = Array.isArray(chosen) ? chosen : [chosen];
      setAttaching(true);
      const added: Attachment[] = [];
      for (const p of paths) {
        added.push(await api.attachmentAddPath(p));
      }
      if (added.length) addAttachments(added);
    } catch (e) {
      showError(errorMessage(e));
    } finally {
      setAttaching(false);
      inputRef.current?.focus();
    }
  }

  async function captureScreen() {
    setAttachOpen(false);
    setAttaching(true);
    try {
      const att = await api.attachmentCapture();
      if (att) addAttachments([att]);
    } catch (e) {
      showError(errorMessage(e));
    } finally {
      setAttaching(false);
      inputRef.current?.focus();
    }
  }

  async function attachUrl(e: FormEvent) {
    e.preventDefault();
    const url = urlInput.trim();
    if (!url) return;
    setAttaching(true);
    try {
      const att = await api.attachmentAddUrl(url);
      addAttachments([att]);
      setUrlInput("");
      setAttachOpen(false);
    } catch (err) {
      showError(errorMessage(err));
    } finally {
      setAttaching(false);
      inputRef.current?.focus();
    }
  }

  async function handlePaste(e: ClipboardEvent<HTMLTextAreaElement>) {
    const pastedFiles = Array.from(e.clipboardData?.files ?? []);
    if (pastedFiles.length === 0) return;
    e.preventDefault();
    setAttaching(true);
    try {
      const added: Attachment[] = [];
      for (const f of pastedFiles) {
        const b64 = await fileToBase64(f);
        const name = f.name || (f.type.startsWith("image/") ? `pasted.${f.type.split("/")[1] || "png"}` : "pasted-file");
        added.push(await api.attachmentAddData(name, b64));
      }
      if (added.length) addAttachments(added);
    } catch (err) {
      showError(errorMessage(err));
    } finally {
      setAttaching(false);
    }
  }

  return (
    <div className="composer" ref={boxRef}>
      <AnimatePresence>
        {slashOpen && (
          <motion.div
            className="mention-popover slash-popover"
            role="listbox"
            aria-label="Slash commands and skills"
            initial={{ opacity: 0, y: 8, scale: 0.97 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 6, transition: { duration: 0.1 } }}
            transition={spring}
          >
            <div className="popover-label">
              Commands &amp; skills ({slashItems.length}) · ↑↓ to navigate, Enter to select
            </div>
            {slashItems.map((item, idx) => (
              <button
                key={item.id}
                type="button"
                role="option"
                aria-selected={idx === slashIndex}
                className={idx === slashIndex ? "popover-item active" : "popover-item"}
                onMouseEnter={() => setSlashIndex(idx)}
                onClick={item.run}
              >
                <span className="popover-row-left">
                  {item.kind === "skill" ? (
                    <Sparkles size={13} aria-hidden="true" />
                  ) : (
                    <Terminal size={13} aria-hidden="true" />
                  )}
                  <span className="slash-cmd">{item.cmd}</span>
                  <span className="slash-desc">{item.desc}</span>
                </span>
                <span className="popover-tag">{item.tag}</span>
              </button>
            ))}
          </motion.div>
        )}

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
            {activeSkills.length > 0 && <div className="popover-label">Active skills for {providerLabel(activeProvider)}</div>}
            {activeSkills.map((s) => (
              <button key={s.id} type="button" className="popover-item" onClick={() => insert(`@skill:${s.name}`)}>
                <span className="popover-row-left">
                  <Sparkles size={13} aria-hidden="true" />
                  {s.name}
                </span>
                <span className="popover-tag">{s.category}</span>
              </button>
            ))}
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

        {scheduleOpen && hasContent && (
          <motion.div
            className="mention-popover schedule-popover"
            role="group"
            aria-label="Schedule this message"
            initial={{ opacity: 0, y: 8, scale: 0.97 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 6, transition: { duration: 0.1 } }}
            transition={spring}
          >
            <div className="popover-label">Send later</div>
            <ScheduleForm
              onPick={(at) => {
                setScheduleOpen(false);
                onSchedule(at);
              }}
            />
          </motion.div>
        )}

        {attachOpen && (
          <motion.div
            className="mention-popover attach-popover"
            role="group"
            aria-label="Attach files"
            initial={{ opacity: 0, y: 8, scale: 0.97 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 6, transition: { duration: 0.1 } }}
            transition={spring}
          >
            <div className="popover-label">Attach</div>
            <button type="button" className="popover-item" onClick={pickFiles} disabled={attaching}>
              <span className="popover-row-left">
                <Upload size={13} aria-hidden="true" />
                Choose files...
              </span>
              <span className="popover-tag">or drop / paste</span>
            </button>
            <button type="button" className="popover-item" onClick={captureScreen} disabled={attaching}>
              <span className="popover-row-left">
                <Camera size={13} aria-hidden="true" />
                Capture screen region
              </span>
              <span className="popover-tag">Snip</span>
            </button>
            <form className="attach-url-form" onSubmit={attachUrl}>
              <Link2 size={13} aria-hidden="true" />
              <input
                type="url"
                value={urlInput}
                onChange={(e) => setUrlInput(e.target.value)}
                placeholder="Paste direct file or image URL..."
                disabled={attaching}
              />
              <button type="submit" disabled={attaching || !urlInput.trim()}>
                Add
              </button>
            </form>
          </motion.div>
        )}
      </AnimatePresence>

      <div className={dragging ? "composer-box is-dragging" : "composer-box"}>
        {isAssistant && <ContextChips />}
        {attachments.length > 0 && (
          <AttachmentStrip attachments={attachments} compact onRemove={removeAttachment} />
        )}

        <label htmlFor="chat-input" className="sr-only">
          Message
        </label>
        <textarea
          id="chat-input"
          ref={inputRef}
          rows={2}
          value={draft}
          placeholder={
            dragging
              ? "Drop files to attach them..."
              : runningHere
                ? "Agent is working — type to queue a follow-up..."
                : selectedProjectId
                  ? "Describe a change, or ask about the code"
                  : "Ask anything. No folder is attached."
          }
          onPaste={handlePaste}
          onChange={(e) => {
            setDraft(e.target.value);
            setSlashDismissed(false);
            if (e.target.value.endsWith("@")) {
              setAttachOpen(false);
              setMenuOpen(true);
            }
          }}
          onKeyDown={(e) => {
            if (slashOpen) {
              if (e.key === "ArrowDown") {
                e.preventDefault();
                setSlashIndex((i) => (i + 1) % slashItems.length);
                return;
              }
              if (e.key === "ArrowUp") {
                e.preventDefault();
                setSlashIndex((i) => (i - 1 + slashItems.length) % slashItems.length);
                return;
              }
              if ((e.key === "Enter" || e.key === "Tab") && !e.shiftKey && !e.nativeEvent.isComposing) {
                e.preventDefault();
                slashItems[slashIndex]?.run();
                return;
              }
              if (e.key === "Escape") {
                e.preventDefault();
                setSlashDismissed(true);
                return;
              }
            }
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
            onClick={() => {
              setAttachOpen(false);
              setScheduleOpen(false);
              setMenuOpen((v) => !v);
            }}
            aria-label="Add a tool or file"
            title="Add a tool or file (@)"
            aria-expanded={menuOpen}
          >
            <Plus size={17} aria-hidden="true" />
          </button>

          <button
            type="button"
            className={attachOpen || attachments.length > 0 ? "composer-plus on" : "composer-plus"}
            onClick={() => {
              setMenuOpen(false);
              setScheduleOpen(false);
              setAttachOpen((v) => !v);
            }}
            aria-label="Attach files, screenshot or link"
            title="Attach files, screenshot or link (or paste / drop)"
            aria-expanded={attachOpen}
            disabled={attaching}
          >
            <Paperclip size={15} aria-hidden="true" />
          </button>

          {!isRemote && (
            <button
              type="button"
              className={scheduleOpen ? "composer-plus schedule on" : "composer-plus schedule"}
              onClick={() => {
                setMenuOpen(false);
                setAttachOpen(false);
                setScheduleOpen((v) => !v);
              }}
              aria-label="Send later"
              title={hasContent ? "Send later, at a date and time" : "Type a message to schedule it"}
              aria-expanded={scheduleOpen && hasContent}
              disabled={!hasContent}
            >
              <CalendarClock size={15} aria-hidden="true" />
            </button>
          )}

          <button
            type="button"
            className="model-trigger"
            onClick={() => setModelModalOpen(true)}
            title="Choose agent and model (Ctrl+M)"
          >
            <span className={`cli-dot ${provider?.installed ? "ok" : "missing"}`} aria-hidden="true" />
            <span className="model-trigger-cli">{providerLabel(activeProvider)}</span>
            <span className="model-trigger-name">{modelLabel}</span>
            {model && <span className="model-trigger-ctx">{formatContext(model.contextLimit)}</span>}
            {provider && !provider.installed && <span className="model-trigger-warn">not installed</span>}
            <ChevronDown size={13} aria-hidden="true" />
          </button>

          {runningHere ? (
            <>
              {hasContent && (
                <motion.button
                  key="queue"
                  type="button"
                  className="send-btn queue"
                  onClick={onSubmit}
                  aria-label="Queue message"
                  title="Queue message (Enter)"
                  initial={{ scale: 0.6, opacity: 0 }}
                  animate={{ scale: 1, opacity: 1 }}
                  whileHover={{ scale: 1.08 }}
                  whileTap={{ scale: 0.9 }}
                  transition={spring}
                >
                  <ListPlus size={16} aria-hidden="true" />
                </motion.button>
              )}
              <motion.button
                key="stop"
                type="button"
                className="send-btn stop"
                onClick={() => cancelRun(selectedConversationId ?? undefined)}
                aria-label="Stop the running agent"
                title="Stop"
                initial={{ scale: 0.6 }}
                animate={{ scale: 1 }}
                transition={spring}
              >
                <Square size={13} fill="currentColor" aria-hidden="true" />
              </motion.button>
            </>
          ) : (
            <motion.button
              key="send"
              type="button"
              className="send-btn"
              onClick={onSubmit}
              disabled={!canSend}
              aria-label="Send message"
              title="Send (Enter)"
              whileHover={canSend ? { scale: 1.08 } : undefined}
              whileTap={canSend ? { scale: 0.9 } : undefined}
              transition={spring}
            >
              <ArrowUp size={17} aria-hidden="true" />
            </motion.button>
          )}
        </div>
      </div>

      <div className="composer-footer">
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
              title={`${label}: ${modePolicy(activeProvider, id) || hint}`}
            >
              {chatMode === id && <motion.span layoutId="mode-pill" className="seg-pill" transition={spring} />}
              <Icon size={12} aria-hidden="true" />
              <span className="mode-label">{label}</span>
            </button>
          ))}
        </div>

        <span className="mode-policy" title={modePolicy(activeProvider, chatMode)}>
          {modePolicy(activeProvider, chatMode)}
        </span>

        {!isAssistant && <div className="composer-footer-links">
          <button type="button" className="mcp-link-btn" onClick={() => setCenterView("mcp")}>
            <Plug size={12} aria-hidden="true" />
            <span>{tools.length} MCP</span>
          </button>
          <button type="button" className="mcp-link-btn" onClick={() => setCenterView("skills")}>
            <Sparkles size={12} aria-hidden="true" />
            <span>{activeSkills.length} skills</span>
          </button>
        </div>}
      </div>

      {otherRunningCount > 0 && (
        <p className="composer-hint" role="status">
          <button type="button" className="inline-link" onClick={() => setRightOpen(true)}>
            {otherRunningCount} background {otherRunningCount === 1 ? "run" : "runs"} active
          </button>
          {" · You can keep working in this chat."}
        </p>
      )}
    </div>
  );
}
