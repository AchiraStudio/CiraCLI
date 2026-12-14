/** What travels with the next request, and the controls over it. */
import { useCallback, useEffect, useState } from "react";
import { X } from "lucide-react";
import { errorMessage } from "../api";
import { usePick, useStore } from "../store";
import { ContextSection, ProjectContext, tools } from "../tools-api";
import Modal from "./Modal";

type Tab = "preview" | "controls" | "summary";

const LAYERS: { key: keyof ProjectContext["layers"]; label: string }[] = [
  { key: "instructions", label: "Project instructions" },
  { key: "knowledge", label: "Project notes" },
  { key: "codeMap", label: "Code map" },
  { key: "skills", label: "Skills" },
];

const lines = (text: string) => text.split("\n").map((l) => l.trim()).filter(Boolean);

function Controls({ projectId, onSaved }: { projectId: string; onSaved: () => void }) {
  const { showError, mcpServers } = usePick("showError", "mcpServers");
  const [context, setContext] = useState<ProjectContext | null>(null);
  const [pinned, setPinned] = useState("");
  const [excluded, setExcluded] = useState("");
  const [commands, setCommands] = useState("");

  useEffect(() => {
    tools.contextGet(projectId).then(
      (c) => {
        setContext(c);
        setPinned(c.pinned.join("\n"));
        setExcluded(c.excluded.join("\n"));
        setCommands(c.commands.map((x) => `${x.label} = ${x.command}`).join("\n"));
      },
      (e) => showError(errorMessage(e)),
    );
  }, [projectId, showError]);

  if (!context) return null;

  async function save(e: React.FormEvent) {
    e.preventDefault();
    try {
      await tools.contextSet(projectId, {
        ...context!,
        pinned: lines(pinned),
        excluded: lines(excluded),
        commands: lines(commands).map((line) => {
          const at = line.indexOf("=");
          const label = at > 0 ? line.slice(0, at).trim() : line;
          return { label, command: at > 0 ? line.slice(at + 1).trim() : line };
        }),
      });
      onSaved();
    } catch (error) {
      showError(errorMessage(error));
    }
  }

  return (
    <form className="task-form" onSubmit={save}>
      <label className="field">
        <span>Pinned files, one path per line. Their text goes with every request.</span>
        <textarea rows={3} value={pinned} onChange={(e) => setPinned(e.target.value)} />
      </label>
      <label className="field">
        <span>Excluded paths, one per line (a folder, a file, or *.ext).</span>
        <textarea rows={3} value={excluded} onChange={(e) => setExcluded(e.target.value)} />
      </label>
      <p className="muted-note">
        Excluded paths leave search and the code map. Claude Code is refused access to them; other agents are only asked
        not to open them.
      </p>
      <fieldset className="depends">
        <legend>Send with requests</legend>
        {LAYERS.map((layer) => (
          <label key={layer.key} className="check-row">
            <input
              type="checkbox"
              checked={context.layers[layer.key]}
              onChange={(e) =>
                setContext({ ...context, layers: { ...context.layers, [layer.key]: e.target.checked } })
              }
            />
            <span>{layer.label}</span>
          </label>
        ))}
      </fieldset>
      {mcpServers.some((s) => s.enabled) && (
        <fieldset className="depends">
          <legend>MCP servers in this project</legend>
          {mcpServers
            .filter((s) => s.enabled)
            .map((s) => (
              <label key={s.id} className="check-row">
                <input
                  type="checkbox"
                  checked={!context.mcpOff.includes(s.name)}
                  onChange={(e) =>
                    setContext({
                      ...context,
                      mcpOff: e.target.checked
                        ? context.mcpOff.filter((n) => n !== s.name)
                        : [...context.mcpOff, s.name],
                    })
                  }
                />
                <span>{s.name}</span>
              </label>
            ))}
        </fieldset>
      )}
      <label className="field">
        <span>Extra build and test commands, one per line as name = command</span>
        <textarea rows={2} value={commands} onChange={(e) => setCommands(e.target.value)} />
      </label>
      <div className="form-footer">
        <button type="submit" className="btn-primary">
          Save
        </button>
      </div>
    </form>
  );
}

function Summary({ onSaved }: { onSaved: () => void }) {
  const { conversations, selectedConversationId, compactNow, compactingId, showError } = usePick(
    "conversations",
    "selectedConversationId",
    "compactNow",
    "compactingId",
    "showError",
  );
  const conversation = conversations.find((c) => c.id === selectedConversationId);
  const [text, setText] = useState(conversation?.summary ?? "");
  useEffect(() => setText(conversation?.summary ?? ""), [conversation?.id, conversation?.summary]);

  if (!conversation) return <p className="muted-note">Open a chat to see its summary.</p>;

  async function store(value: string) {
    try {
      await tools.setSummary(conversation!.id, value);
      const summary = value.trim();
      useStore.setState((s) => ({
        conversations: s.conversations.map((c) =>
          c.id === conversation!.id ? { ...c, summary, summaryUpto: summary ? c.summaryUpto : "" } : c,
        ),
      }));
      onSaved();
    } catch (e) {
      showError(errorMessage(e));
    }
  }

  return (
    <div className="task-form">
      <p className="muted-note">
        The summary stands in for older messages, including when you switch to another agent. Correct it here before
        handing the chat over.
      </p>
      <textarea rows={12} value={text} onChange={(e) => setText(e.target.value)} aria-label="Summary" />
      <div className="form-footer">
        <button type="button" className="btn-ghost" disabled={Boolean(compactingId)} onClick={() => void compactNow()}>
          {compactingId ? "Summarizing..." : conversation.summary ? "Summarize again" : "Summarize now"}
        </button>
        {conversation.summary && (
          <button type="button" className="btn-ghost" onClick={() => void store("")}>
            Clear
          </button>
        )}
        <button
          type="button"
          className="btn-primary"
          disabled={!conversation.summaryUpto || text === conversation.summary}
          onClick={() => void store(text)}
        >
          Save
        </button>
      </div>
    </div>
  );
}

export default function ContextModal({ open, onClose }: { open: boolean; onClose: () => void }) {
  const { selectedProjectId, selectedConversationId, activeProvider, showError } = usePick(
    "selectedProjectId",
    "selectedConversationId",
    "activeProvider",
    "showError",
  );
  const [tab, setTab] = useState<Tab>("preview");
  const [sections, setSections] = useState<ContextSection[]>([]);

  const load = useCallback(() => {
    tools
      .contextPreview(selectedProjectId, selectedConversationId, activeProvider)
      .then(setSections, (e) => showError(errorMessage(e)));
  }, [selectedProjectId, selectedConversationId, activeProvider, showError]);

  useEffect(() => {
    if (open) load();
  }, [open, load]);

  const total = sections.reduce((n, s) => n + s.tokens, 0);
  const tabs: [Tab, string][] = [
    ["preview", "What gets sent"],
    ["controls", "Controls"],
    ["summary", "Summary"],
  ];

  return (
    <Modal open={open} onClose={onClose} className="update-modal context-modal" labelledBy="context-title">
      <div className="card-head">
        <div>
          <h2 id="context-title">Context</h2>
          <p className="card-sub">About {total.toLocaleString()} tokens before your message</p>
        </div>
        <button type="button" className="icon-btn" onClick={onClose} aria-label="Close">
          <X size={16} aria-hidden="true" />
        </button>
      </div>
      <div className="context-tabs" role="tablist">
        {tabs.map(([id, label]) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={tab === id}
            className={tab === id ? "chip-btn on" : "chip-btn"}
            onClick={() => setTab(id)}
          >
            {label}
          </button>
        ))}
      </div>
      <div className="context-body">
        {tab === "preview" &&
          (sections.length === 0 ? (
            <p className="muted-note">Only your message will be sent.</p>
          ) : (
            sections.map((s) => (
              <details key={s.name}>
                <summary>
                  <strong>{s.name}</strong>
                  <span>{s.tokens.toLocaleString()} tokens</span>
                </summary>
                <pre>{s.text}</pre>
              </details>
            ))
          ))}
        {tab === "controls" &&
          (selectedProjectId ? (
            <Controls projectId={selectedProjectId} onSaved={load} />
          ) : (
            <p className="muted-note">General chats have no project controls.</p>
          ))}
        {tab === "summary" && <Summary onSaved={load} />}
      </div>
    </Modal>
  );
}
