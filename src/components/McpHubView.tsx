import { useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  AlertTriangle,
  Check,
  Download,
  Eye,
  FolderSync,
  Globe,
  Plug,
  Plus,
  RefreshCw,
  ShieldCheck,
  Terminal,
  Trash2,
  X,
} from "lucide-react";
import { api, errorMessage, McpServer, McpSyncPreviewItem } from "../api";
import { usePick } from "../store";
import { listItem, rise } from "../ui/motion";

/** Connection status, the server's tools with per-tool switches, and its log. */
function McpHealth({ server }: { server: McpServer }) {
  const { checkMcp, checkingMcp, setMcpBlockedTools } = usePick("checkMcp", "checkingMcp", "setMcpBlockedTools");
  const check = server.lastCheck;
  const busy = checkingMcp === server.id;
  const blocked = new Set(server.blockedTools);
  const when = (iso: string) => new Date(iso).toLocaleString();

  return (
    <div className="mcp-health">
      <div className="mcp-health-row">
        <span className={`run-dot ${!check ? "idle" : check.ok ? "completed" : "failed"}`} aria-hidden="true" />
        <span className="desc-sub">
          {!check
            ? "Not checked yet."
            : check.ok
              ? `Connected to ${check.serverInfo || server.name} in ${check.elapsedMs} ms, ${when(check.checkedAt)}`
              : `${check.error} (${when(check.checkedAt)}${check.lastOkAt ? `, last worked ${when(check.lastOkAt)}` : ""})`}
        </span>
        <button type="button" className="chip-btn" disabled={busy} onClick={() => checkMcp(server.id)}>
          <RefreshCw size={12} aria-hidden="true" className={busy ? "spin" : ""} />
          {busy ? "Checking..." : check ? "Reconnect" : "Check connection"}
        </button>
      </div>
      {check && check.tools.length > 0 && (
        <details>
          <summary>
            {check.tools.length} tools{blocked.size > 0 ? `, ${blocked.size} blocked` : ""}
          </summary>
          <p className="muted-note">Unticked tools are blocked in Claude Code runs. Other CLIs use their own rules.</p>
          <ul className="mcp-tools">
            {check.tools.map((t) => (
              <li key={t.name}>
                <label title={t.description}>
                  <input
                    type="checkbox"
                    checked={!blocked.has(t.name)}
                    onChange={() =>
                      setMcpBlockedTools(
                        server.id,
                        blocked.has(t.name)
                          ? server.blockedTools.filter((n) => n !== t.name)
                          : [...server.blockedTools, t.name],
                      )
                    }
                  />
                  <span className="mono-sub">{t.name}</span>
                </label>
              </li>
            ))}
          </ul>
        </details>
      )}
      {check && check.resources?.length > 0 && (
        <details>
          <summary>{check.resources.length} resources</summary>
          <ul className="mcp-tools">
            {check.resources.map((name) => (
              <li key={name} className="mono-sub">
                {name}
              </li>
            ))}
          </ul>
        </details>
      )}
      {check && check.log.trim() && (
        <details>
          <summary>Server log</summary>
          <pre className="mcp-log">{check.log}</pre>
        </details>
      )}
      {server.name.startsWith("claude.ai ") && (
        <p className="muted-note">A claude.ai connector: signed in through your Claude account, so only Claude Code can use it.</p>
      )}
    </div>
  );
}

export default function McpHubView() {
  const { providers, mcpServers, discoveredMcp, launchConfigs, selectedProjectId, upsertMcp, toggleMcp, setMcpTargets, removeMcp, importDiscoveredMcp, syncMcpToClis, showError, scanMcp } = usePick("providers", "mcpServers", "discoveredMcp", "launchConfigs", "selectedProjectId", "upsertMcp", "toggleMcp", "setMcpTargets", "removeMcp", "importDiscoveredMcp", "syncMcpToClis", "showError", "scanMcp");

  const clis = providers.map((p) => ({ id: p.id, label: p.name, fmt: p.mcpFormat }));

  const [name, setName] = useState("");
  const [transport, setTransport] = useState<"stdio" | "http" | "sse">("stdio");
  const [command, setCommand] = useState("npx");
  const [argsText, setArgsText] = useState("");
  const [url, setUrl] = useState("");
  const [sourceCli, setSourceCli] = useState("ciracli");
  const [description, setDescription] = useState("");
  const [showAdd, setShowAdd] = useState(false);
  const [confirmId, setConfirmId] = useState<string | null>(null);
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const [showLaunchConfigs, setShowLaunchConfigs] = useState(false);
  const [syncPreview, setSyncPreview] = useState<{
    scope: "project" | "global";
    items: McpSyncPreviewItem[];
  } | null>(null);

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
      targets: clis.map((c) => c.id),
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

  async function openSyncPreview(scope: "project" | "global") {
    try {
      const items = await api.mcpSyncPreview(
        scope,
        selectedProjectId,
        clis.map((c) => c.id),
      );
      setSyncPreview({ scope, items });
    } catch (e) {
      showError(errorMessage(e));
    }
  }

  async function applySync() {
    if (!syncPreview) return;
    await syncMcpToClis(
      syncPreview.scope,
      clis.map((c) => c.id),
    );
    setSyncPreview(null);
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
            Configure MCP servers once. CiraCLI generates isolated launch-time configs automatically without mutating
            your global CLI files unless you explicitly apply a sync.
          </p>
        </div>
        <div className="hub-actions">
          <button type="button" className="btn-ghost" onClick={scanMcp}>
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
            <span>Add Server</span>
          </button>
        </div>
      </div>

      {/* Sync Preview & Conflict Detection */}
      <AnimatePresence>
        {syncPreview && (
          <motion.section className="surface-card preview-banner" {...rise}>
            <div className="card-head">
              <div>
                <h2>Preview Sync to {syncPreview.scope === "project" ? "Project" : "Global"} CLI Configs</h2>
                <p className="card-sub">
                  Inspect target files and conflicts before modifying external CLI configuration files.
                </p>
              </div>
              <button type="button" className="mini-icon" onClick={() => setSyncPreview(null)} aria-label="Close preview">
                <X size={14} aria-hidden="true" />
              </button>
            </div>
            <div className="discovered-list">
              {syncPreview.items.map((item) => (
                <div key={item.target} className="discovered-row">
                  <div className="unified-main">
                    <div className="unified-title">
                      <strong>{item.target}</strong>
                      <span className="tiny-tag">{item.serversToWrite.length} servers</span>
                      {item.conflicts.length > 0 && (
                        <span className="tiny-tag warn">
                          <AlertTriangle size={10} aria-hidden="true" /> {item.conflicts.length} kept as is
                        </span>
                      )}
                    </div>
                    <div className="mono-sub">{item.path}</div>
                    <div className="desc-sub">{item.note}</div>
                  </div>
                </div>
              ))}
            </div>
            <div className="form-footer">
              <button type="button" className="btn-ghost" onClick={() => setSyncPreview(null)}>
                Cancel
              </button>
              <button type="button" className="btn-primary" onClick={applySync}>
                <Check size={14} aria-hidden="true" />
                <span>Apply Sync</span>
              </button>
            </div>
          </motion.section>
        )}
      </AnimatePresence>

      {/* Add Server Form */}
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
                  <option value="stdio">stdio (local process)</option>
                  <option value="http">http (remote network)</option>
                  <option value="sse">sse (remote network)</option>
                </select>
              </div>
              <div className="field">
                <label htmlFor="mcp-source">Source</label>
                <select
                  id="mcp-source"
                  value={sourceCli}
                  onChange={(e) => setSourceCli(e.target.value)}
                >
                  <option value="ciracli">Unified (CiraCLI)</option>
                  {clis.map((c) => (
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
                <span>Save Server</span>
              </button>
            </div>
          </motion.form>
        )}
      </AnimatePresence>

      {/* Step 1: Import External */}
      {unimported.length > 0 && (
        <section className="surface-card">
          <div className="card-head">
            <div>
              <h2>Discovered in External CLI Configs ({unimported.length})</h2>
              <p className="card-sub">
                Read-only discovery. Import into CiraCLI&apos;s unified registry to share across CLIs.
              </p>
            </div>
            <button
              type="button"
              className="btn-primary"
              onClick={() => importDiscoveredMcp(unimported)}
            >
              <Download size={14} aria-hidden="true" />
              <span>Import All</span>
            </button>
          </div>
          <div className="discovered-list">
            {unimported.map((d, idx) => (
              <div key={`${d.name}-${idx}`} className="discovered-row">
                <div className="unified-main">
                  <div className="unified-title">
                    <strong>{d.name}</strong>
                    <span className="tiny-tag">{d.sourceCli}</span>
                    <span className="tiny-tag">{d.transport}</span>
                  </div>
                  <div className="mono-sub">
                    {d.command ? `${d.command} ${d.args.join(" ")}` : d.url}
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

      {/* Step 2: Unified Registry */}
      <section className="surface-card">
        <div className="card-head">
          <div>
            <h2>Unified Registry ({mcpServers.length})</h2>
            <p className="card-sub">
              Inspect executable commands, network access, and target CLIs per server.
            </p>
          </div>
          <div className="sync-btns">
            {selectedProjectId && (
              <button
                type="button"
                className="btn-ghost"
                onClick={() => openSyncPreview("project")}
                title="Preview syncing to project CLI configs"
              >
                <FolderSync size={14} aria-hidden="true" />
                <span>Sync Project</span>
              </button>
            )}
            <button
              type="button"
              className="btn-ghost"
              onClick={() => openSyncPreview("global")}
              title="Preview syncing to global CLI configs"
            >
              <Globe size={14} aria-hidden="true" />
              <span>Sync Global</span>
            </button>
          </div>
        </div>

        {mcpServers.length === 0 ? (
          <div className="empty-state">
            No MCP servers configured yet. Import discovered servers above or add one manually.
          </div>
        ) : (
          <div className="unified-list">
            <AnimatePresence initial={false}>
              {mcpServers.map((s) => {
                const isOpen = expandedId === s.id;
                const isRemote = s.transport !== "stdio";
                const envKeys = Object.keys(s.env ?? {});
                return (
                  <motion.div
                    key={s.id}
                    layout="position"
                    {...listItem}
                    className={`unified-item-col ${s.enabled ? "" : "disabled"}`}
                  >
                    <div className="unified-item-top">
                      <div className="unified-main">
                        <div className="unified-title">
                          <strong>{s.name}</strong>
                          <span className="tiny-tag">
                            {isRemote ? "remote network" : "local process"}
                          </span>
                          <span className="tiny-tag">{s.targets.length} CLIs</span>
                          {s.lastCheck && (
                            <span className={s.lastCheck.ok ? "tiny-tag ok" : "tiny-tag warn"}>
                              {s.lastCheck.ok ? `${s.lastCheck.tools.length} tools` : "not reachable"}
                            </span>
                          )}
                        </div>
                        <div className="mono-sub">
                          {s.transport === "stdio" ? `${s.command} ${s.args.join(" ")}` : s.url}
                        </div>
                      </div>

                      <div className="unified-controls">
                        <button
                          type="button"
                          className="mini-icon"
                          onClick={() => setExpandedId(isOpen ? null : s.id)}
                          aria-expanded={isOpen}
                          title="Inspect security, env vars & CLI targets"
                        >
                          <Eye size={13} aria-hidden="true" />
                        </button>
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
                    </div>

                    {isOpen && (
                      <div className="unified-expand">
                        <div className="inspect-grid">
                          <div>
                            <span className="muted-note">
                              <Terminal size={11} aria-hidden="true" /> Execution
                            </span>
                            <div className="mono-sub">
                              {isRemote ? `${s.transport.toUpperCase()} -> ${s.url}` : `${s.command} ${s.args.join(" ")}`}
                            </div>
                          </div>
                          <div>
                            <span className="muted-note">
                              <ShieldCheck size={11} aria-hidden="true" /> Security &amp; Env
                            </span>
                            <div className="desc-sub">
                              {envKeys.length > 0
                                ? `Env keys: ${envKeys.join(", ")} (values redacted)`
                                : "No custom environment secrets configured."}
                            </div>
                          </div>
                        </div>

                        <McpHealth server={s} />

                        <div className="unified-targets">
                          <span className="muted-note">Enabled for:</span>
                          {clis.map((cli) => {
                            const active = s.targets.includes(cli.id);
                            return (
                              <button
                                key={cli.id}
                                type="button"
                                aria-pressed={active}
                                className={`cli-chip ${active ? "on" : ""}`}
                                onClick={() => toggleTarget(s.id, s.targets, cli.id)}
                                title={cli.fmt}
                              >
                                {cli.label}
                              </button>
                            );
                          })}
                        </div>
                      </div>
                    )}
                  </motion.div>
                );
              })}
            </AnimatePresence>
          </div>
        )}
      </section>

      {/* Step 3: App-Managed Launch Configs (collapsible to reduce visual noise) */}
      <section className="surface-card">
        <div className="card-head">
          <div>
            <h2>App-Managed Launch Configs ({launchConfigs.length})</h2>
            <p className="card-sub">
              Generated inside CiraCLI app data so runs get your MCP tools without altering global CLI settings.
            </p>
          </div>
          <button
            type="button"
            className="btn-ghost"
            onClick={() => setShowLaunchConfigs((v) => !v)}
            aria-expanded={showLaunchConfigs}
          >
            {showLaunchConfigs ? "Hide paths" : "Inspect paths"}
          </button>
        </div>
        {showLaunchConfigs && (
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
        )}
      </section>
    </div>
  );
}
