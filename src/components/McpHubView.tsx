import { useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  Check,
  Download,
  FolderSync,
  Globe,
  Plug,
  Plus,
  RefreshCw,
  Trash2,
} from "lucide-react";
import { useStore } from "../store";
import { listItem, rise } from "../ui/motion";

const CLIS = [
  { id: "agy", label: "Antigravity (agy)", fmt: "agy mcp add (global CLI registry)" },
  { id: "claude_code", label: "Claude Code", fmt: "~/.claude.json / .mcp.json" },
  { id: "gemini_cli", label: "Gemini CLI", fmt: "~/.gemini/settings.json" },
  { id: "codex", label: "Codex CLI", fmt: "~/.codex/config.toml" },
  { id: "opencode", label: "OpenCode", fmt: "opencode.json" },
];

const PRESETS = [
  {
    name: "filesystem",
    command: "npx",
    args: ["-y", "@modelcontextprotocol/server-filesystem", "."],
    description: "Read/write files safely within allowed workspace directories.",
  },
  {
    name: "fetch",
    command: "uvx",
    args: ["mcp-server-fetch"],
    description: "Fetch web pages and documentation as clean markdown.",
  },
  {
    name: "context7",
    command: "npx",
    args: ["-y", "@upstash/context7-mcp"],
    description: "Up-to-date library docs and code examples for coding agents.",
  },
  {
    name: "sequential-thinking",
    command: "npx",
    args: ["-y", "@modelcontextprotocol/server-sequential-thinking"],
    description: "Structured step-by-step reasoning tool.",
  },
];

export default function McpHubView() {
  const {
    mcpServers,
    discoveredMcp,
    launchConfigs,
    selectedProjectId,
    upsertMcp,
    toggleMcp,
    setMcpTargets,
    removeMcp,
    importDiscoveredMcp,
    syncMcpToClis,
    refreshMcp,
  } = useStore();

  const [name, setName] = useState("");
  const [transport, setTransport] = useState<"stdio" | "http" | "sse">("stdio");
  const [command, setCommand] = useState("npx");
  const [argsText, setArgsText] = useState("");
  const [url, setUrl] = useState("");
  const [sourceCli, setSourceCli] = useState("ciracli");
  const [description, setDescription] = useState("");
  const [showAdd, setShowAdd] = useState(false);
  const [confirmId, setConfirmId] = useState<string | null>(null);

  async function handleInstall(e: React.FormEvent) {
    e.preventDefault();
    if (!name.trim()) return;
    await upsertMcp({
      name: name.trim(),
      transport,
      command: transport === "stdio" ? command.trim() : "",
      args: transport === "stdio" ? argsText.split(/\s+/).filter(Boolean) : [],
      url: transport !== "stdio" ? url.trim() : "",
      sourceCli,
      description: description.trim(),
      targets: CLIS.map((c) => c.id),
      enabled: true,
    });
    setName("");
    setArgsText("");
    setUrl("");
    setDescription("");
    setShowAdd(false);
  }

  function toggleTarget(serverId: string, targets: string[], cliId: string) {
    const next = targets.includes(cliId)
      ? targets.filter((t) => t !== cliId)
      : [...targets, cliId];
    setMcpTargets(serverId, next);
  }

  const unimported = discoveredMcp.filter(
    (d) => !mcpServers.some((m) => m.name === d.name),
  );

  return (
    <div className="hub-page">
      <div className="hub-header">
        <div>
          <h1>
            <Plug size={20} aria-hidden="true" /> Unified MCP Hub
          </h1>
          <p>
            Install an MCP server once or import from any CLI. CiraCLI keeps configs ready for
            Antigravity (agy), Claude Code, Gemini CLI, Codex CLI, and OpenCode.
          </p>
        </div>
        <div className="hub-actions">
          <button type="button" className="btn-ghost" onClick={refreshMcp}>
            <RefreshCw size={14} aria-hidden="true" />
            <span>Scan CLIs</span>
          </button>
          <button
            type="button"
            className="btn-primary"
            onClick={() => setShowAdd((v) => !v)}
            aria-expanded={showAdd}
          >
            <Plus size={14} aria-hidden="true" />
            <span>Install MCP</span>
          </button>
        </div>
      </div>

      <AnimatePresence>
      {showAdd && (
        <motion.form className="surface-card mcp-form" onSubmit={handleInstall} {...rise}>
          <div className="form-grid">
            <div className="field">
              <label htmlFor="mcp-name">Server Name</label>
              <input
                id="mcp-name"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="github, postgres, blender"
                required
              />
            </div>
            <div className="field">
              <label htmlFor="mcp-transport">Transport</label>
              <select
                id="mcp-transport"
                value={transport}
                onChange={(e) => setTransport(e.target.value as "stdio" | "http" | "sse")}
              >
                <option value="stdio">stdio (local command)</option>
                <option value="http">http (remote)</option>
                <option value="sse">sse (remote)</option>
              </select>
            </div>
            <div className="field">
              <label htmlFor="mcp-source">Source Agent</label>
              <select
                id="mcp-source"
                value={sourceCli}
                onChange={(e) => setSourceCli(e.target.value)}
              >
                <option value="ciracli">All Agents (Unified)</option>
                {CLIS.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.label}
                  </option>
                ))}
              </select>
            </div>
          </div>

          {transport === "stdio" ? (
            <div className="form-grid two">
              <div className="field">
                <label htmlFor="mcp-cmd">Command</label>
                <input
                  id="mcp-cmd"
                  value={command}
                  onChange={(e) => setCommand(e.target.value)}
                  placeholder="npx, uvx, node, python"
                  required
                />
              </div>
              <div className="field">
                <label htmlFor="mcp-args">Arguments (space separated)</label>
                <input
                  id="mcp-args"
                  value={argsText}
                  onChange={(e) => setArgsText(e.target.value)}
                  placeholder="-y @modelcontextprotocol/server-github"
                />
              </div>
            </div>
          ) : (
            <div className="field">
              <label htmlFor="mcp-url">Server URL</label>
              <input
                id="mcp-url"
                value={url}
                onChange={(e) => setUrl(e.target.value)}
                placeholder="https://mcp.example.com/mcp"
                required
              />
            </div>
          )}

          <div className="field">
            <label htmlFor="mcp-desc">Description (optional)</label>
            <input
              id="mcp-desc"
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder="Summary of what this MCP server provides"
            />
          </div>

          <div className="form-footer">
            <button type="button" className="btn-ghost" onClick={() => setShowAdd(false)}>
              Cancel
            </button>
            <button type="submit" className="btn-primary">
              <Check size={14} aria-hidden="true" />
              <span>Save and Share to All CLIs</span>
            </button>
          </div>
        </motion.form>
      )}
      </AnimatePresence>

      {unimported.length > 0 && (
        <section className="surface-card">
          <div className="card-head">
            <div>
              <h2>Discovered in Local CLI Configs ({unimported.length})</h2>
              <p className="card-sub">
                Found MCP servers already installed for one CLI. Import them to share across every
                CLI.
              </p>
            </div>
            <button
              type="button"
              className="btn-primary"
              onClick={() => importDiscoveredMcp(unimported)}
            >
              <Download size={14} aria-hidden="true" />
              <span>Import All and Unify</span>
            </button>
          </div>
          <div className="discovered-list">
            {unimported.map((d, idx) => (
              <div key={`${d.name}-${idx}`} className="discovered-row">
                <div className="unified-main">
                  <div className="unified-title">
                    <strong>{d.name}</strong>
                    <span className="tiny-tag">{d.sourceCli}</span>
                  </div>
                  <div className="mono-sub">
                    {d.command ? `${d.command} ${d.args.join(" ")}` : d.url} (from {d.sourcePath})
                  </div>
                </div>
                <button
                  type="button"
                  className="btn-ghost"
                  onClick={() => importDiscoveredMcp([d])}
                >
                  <Download size={13} aria-hidden="true" />
                  <span>Import</span>
                </button>
              </div>
            ))}
          </div>
        </section>
      )}

      <section className="surface-card">
        <div className="card-head">
          <div>
            <h2>Unified Registry ({mcpServers.length})</h2>
            <p className="card-sub">
              Toggle which CLIs receive each MCP server in generated and synced configs.
            </p>
          </div>
          <div className="sync-btns">
            {selectedProjectId && (
              <button
                type="button"
                className="btn-ghost"
                onClick={() => syncMcpToClis("project", CLIS.map((c) => c.id))}
                title="Write .mcp.json, .gemini/settings.json, .codex/config.toml, opencode.json in this project"
              >
                <FolderSync size={14} aria-hidden="true" />
                <span>Sync to Project</span>
              </button>
            )}
            <button
              type="button"
              className="btn-ghost"
              onClick={() => syncMcpToClis("global", CLIS.map((c) => c.id))}
              title="Merge unified MCP servers into agy and global CLI config files"
            >
              <Globe size={14} aria-hidden="true" />
              <span>Sync to Global CLIs</span>
            </button>
          </div>
        </div>

        {mcpServers.length === 0 ? (
          <div className="empty-state">
            No unified MCP servers installed yet. Import discovered servers above, or install a
            preset below.
          </div>
        ) : (
          <div className="unified-list">
            <AnimatePresence initial={false}>
            {mcpServers.map((s) => (
              <motion.div key={s.id} layout="position" {...listItem} className={`unified-item ${s.enabled ? "" : "disabled"}`}>
                <div className="unified-main">
                  <div className="unified-title">
                    <strong>{s.name}</strong>
                    <span className="tiny-tag">{s.transport}</span>
                    <span className="tiny-tag">source: {s.sourceCli}</span>
                  </div>
                  <div className="mono-sub">
                    {s.transport === "stdio" ? `${s.command} ${s.args.join(" ")}` : s.url}
                  </div>
                  {s.description && <div className="desc-sub">{s.description}</div>}
                </div>

                <div className="unified-targets">
                  {CLIS.map((cli) => {
                    const active = s.targets.includes(cli.id);
                    return (
                      <button
                        key={cli.id}
                        type="button"
                        aria-pressed={active}
                        className={`cli-chip big ${active ? "on" : ""}`}
                        onClick={() => toggleTarget(s.id, s.targets, cli.id)}
                        title={cli.fmt}
                      >
                        {cli.label}
                      </button>
                    );
                  })}
                </div>

                <div className="unified-controls">
                  <button
                    type="button"
                    role="switch"
                    aria-checked={s.enabled}
                    className={`switch-btn ${s.enabled ? "on" : ""}`}
                    onClick={() => toggleMcp(s.id, !s.enabled)}
                    aria-label={`Enable ${s.name}`}
                  >
                    <span />
                  </button>
                  <button
                    type="button"
                    className={confirmId === s.id ? "chip-btn danger" : "mini-icon danger"}
                    onClick={() => (confirmId === s.id ? removeMcp(s.id) : setConfirmId(s.id))}
                    onBlur={() => setConfirmId(null)}
                    aria-label={confirmId === s.id ? `Confirm removing ${s.name}` : `Remove ${s.name}`}
                  >
                    <Trash2 size={14} aria-hidden="true" />
                    {confirmId === s.id && "Remove?"}
                  </button>
                </div>
              </motion.div>
            ))}
            </AnimatePresence>
          </div>
        )}
      </section>

      <section className="surface-card">
        <div className="card-head">
          <div>
            <h2>Quick Install Presets</h2>
            <p className="card-sub">Common MCP servers pre-configured for every CLI.</p>
          </div>
        </div>
        <div className="preset-grid">
          {PRESETS.map((p) => {
            const installed = mcpServers.some((m) => m.name === p.name);
            return (
              <div key={p.name} className="preset-card">
                <div className="preset-top">
                  <strong>{p.name}</strong>
                </div>
                <p>{p.description}</p>
                <div className="mono-sub">
                  {p.command} {p.args.join(" ")}
                </div>
                <button
                  type="button"
                  className={installed ? "btn-ghost" : "btn-primary"}
                  disabled={installed}
                  onClick={() =>
                    upsertMcp({
                      name: p.name,
                      transport: "stdio",
                      command: p.command,
                      args: p.args,
                      description: p.description,
                      sourceCli: "ciracli",
                    })
                  }
                >
                  {installed ? "Installed" : "Install for All CLIs"}
                </button>
              </div>
            );
          })}
        </div>
      </section>

      <section className="surface-card">
        <div className="card-head">
          <div>
            <h2>Generated Launch-Time Configs</h2>
            <p className="card-sub">
              Updated automatically in app data without silently altering global CLI config files.
            </p>
          </div>
        </div>
        {launchConfigs.length === 0 && (
          <div className="empty-state">No configs generated yet. Add a server above to create them.</div>
        )}
        <div className="launch-grid">
          {launchConfigs.map((cfg) => (
            <div key={cfg.target} className="launch-item">
              <div className="launch-top">
                <strong>{cfg.target}</strong>
                <span className="num-pill">{cfg.serverCount} servers</span>
              </div>
              <div className="mono-sub">{cfg.path}</div>
            </div>
          ))}
        </div>
      </section>
    </div>
  );
}
