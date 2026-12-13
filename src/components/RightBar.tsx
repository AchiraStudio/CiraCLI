import { useState } from "react";
import {
  Activity,
  Cpu,
  FileCode2,
  FolderOpen,
  Layers,
  Plug,
  Plus,
  RefreshCw,
} from "lucide-react";
import { useStore } from "../store";
import FileTree from "./FileTree";

const CLI_LABELS: { id: string; short: string }[] = [
  { id: "agy", short: "agy" },
  { id: "claude_code", short: "Claude" },
  { id: "gemini_cli", short: "Gemini" },
  { id: "codex", short: "Codex" },
  { id: "opencode", short: "OpenCode" },
];

function fmtTokens(n: number) {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}k`;
  return String(n);
}

export default function RightBar() {
  const {
    bootstrapping,
    selectedProjectId,
    projectStats,
    gitChanges,
    refreshGitStatus,
    stats,
    quotaUsage,
    refreshProviders,
    refreshingProviders,
    trackedFiles,
    mcpServers,
    toggleMcp,
    setMcpTargets,
    setCenterView,
    openFilePreview,
    refreshMcp,
  } = useStore();

  const [filesMode, setFilesMode] = useState<"git" | "chat" | "tree">("git");

  const ctx = stats?.context;
  const used = ctx?.usedTokens ?? 0;
  const limit = ctx?.limitTokens ?? 200_000;
  const pct = Math.min(100, Math.round((used / Math.max(limit, 1)) * 100));

  const toggleTarget = (serverId: string, current: string[], cliId: string) => {
    const next = current.includes(cliId)
      ? current.filter((t) => t !== cliId)
      : [...current, cliId];
    setMcpTargets(serverId, next);
  };

  return (
    <aside className="right-bar" aria-label="Workspace inspector">
      <div className="right-scroll">
        {/* Module 1: Context Window */}
        <section className="panel-module">
          <div className="module-head">
            <h2 className="module-title">
              <Layers size={12} aria-hidden="true" /> Context Window (est.)
            </h2>
            <span className="num-pill">{pct}%</span>
          </div>

          <div className="ctx-meter">
            <div className="ctx-numbers">
              <strong>{fmtTokens(used)}</strong>
              <span>/ {fmtTokens(limit)} tokens</span>
            </div>
            <div className="ctx-track" aria-label="Estimated context window usage">
              <div
                className="ctx-seg sys"
                style={{ width: `${Math.min(100, ((ctx?.systemTokens ?? 0) / limit) * 100)}%` }}
                title={`System & instructions: ${fmtTokens(ctx?.systemTokens ?? 0)}`}
              />
              <div
                className="ctx-seg mcp"
                style={{ width: `${Math.min(100, ((ctx?.mcpTokens ?? 0) / limit) * 100)}%` }}
                title={`MCP schemas: ${fmtTokens(ctx?.mcpTokens ?? 0)}`}
              />
              <div
                className="ctx-seg hist"
                style={{ width: `${Math.min(100, ((ctx?.historyTokens ?? 0) / limit) * 100)}%` }}
                title={`Chat history: ${fmtTokens(ctx?.historyTokens ?? 0)}`}
              />
              <div
                className="ctx-seg files"
                style={{ width: `${Math.min(100, ((ctx?.filesTokens ?? 0) / limit) * 100)}%` }}
                title={`Tracked files: ${fmtTokens(ctx?.filesTokens ?? 0)}`}
              />
            </div>
            <div className="ctx-legend">
              <span><i className="dot sys" aria-hidden="true" />Sys {fmtTokens(ctx?.systemTokens ?? 0)}</span>
              <span><i className="dot mcp" aria-hidden="true" />MCP {fmtTokens(ctx?.mcpTokens ?? 0)}</span>
              <span><i className="dot hist" aria-hidden="true" />Chat {fmtTokens(ctx?.historyTokens ?? 0)}</span>
              <span><i className="dot files" aria-hidden="true" />Files {fmtTokens(ctx?.filesTokens ?? 0)}</span>
            </div>
          </div>
        </section>

        {/* Module 2: AI Usage & Live Quota */}
        <section className="panel-module">
          <div className="module-head">
            <h2 className="module-title">
              <Activity size={12} aria-hidden="true" /> AI Usage &amp; Stats
            </h2>
            <button
              type="button"
              className="mini-icon"
              onClick={refreshProviders}
              disabled={refreshingProviders}
              aria-label="Refresh live CLI quota usage"
              title="Refresh live agy quota usage"
            >
              <RefreshCw
                size={12}
                aria-hidden="true"
                className={refreshingProviders ? "spin" : ""}
              />
            </button>
          </div>

          <div className="stats-grid">
            <div className="stat-tile">
              <span className="stat-label">Tokens In / Out</span>
              <span className="stat-val">
                {fmtTokens(stats?.totalInputTokens ?? 0)} / {fmtTokens(stats?.totalOutputTokens ?? 0)}
              </span>
            </div>
            <div className="stat-tile">
              <span className="stat-label">Recorded Cost</span>
              <span className="stat-val">
                {(stats?.totalCostUsd ?? 0) > 0
                  ? `$${(stats?.totalCostUsd ?? 0).toFixed(4)}`
                  : "N/A"}
              </span>
            </div>
            <div className="stat-tile">
              <span className="stat-label">Chats / Msgs</span>
              <span className="stat-val">
                {stats?.totalConversations ?? 0} / {stats?.totalMessages ?? 0}
              </span>
            </div>
            <div className="stat-tile">
              <span className="stat-label">Repo Files</span>
              <span className="stat-val">{projectStats?.fileCount ?? 0}</span>
            </div>
          </div>

          {quotaUsage.length > 0 && (
            <div className="quota-list">
              <div className="quota-head">agy Live Quota Remaining</div>
              {quotaUsage.map((q, i) => (
                <div key={`${q.group}-${q.window}-${i}`} className="quota-row">
                  <div className="quota-labels">
                    <span>{q.group} ({q.window.replace(" Limit Remaining", "")})</span>
                    <strong>{q.remainingPct}%</strong>
                  </div>
                  <div className="quota-bar">
                    <div
                      className={`quota-fill ${q.remainingPct <= 20 ? "low" : ""}`}
                      style={{ width: `${Math.min(100, Math.max(0, q.remainingPct))}%` }}
                    />
                  </div>
                </div>
              ))}
            </div>
          )}
        </section>

        {/* Module 3: Files & Git Changes */}
        <section className="panel-module">
          <div className="module-head">
            <h2 className="module-title">
              <FileCode2 size={12} aria-hidden="true" /> Files
            </h2>
            <div className="module-head-actions">
              {filesMode === "git" && selectedProjectId && (
                <button
                  type="button"
                  className="mini-icon"
                  onClick={refreshGitStatus}
                  aria-label="Refresh git status"
                  title="Refresh git status"
                >
                  <RefreshCw size={11} aria-hidden="true" />
                </button>
              )}
              <div className="mini-seg" role="tablist" aria-label="Files view mode">
                <button
                  type="button"
                  role="tab"
                  aria-selected={filesMode === "git"}
                  className={filesMode === "git" ? "on" : ""}
                  onClick={() => setFilesMode("git")}
                >
                  Git ({gitChanges.length})
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={filesMode === "chat"}
                  className={filesMode === "chat" ? "on" : ""}
                  onClick={() => setFilesMode("chat")}
                >
                  Chat ({trackedFiles.length})
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={filesMode === "tree"}
                  className={filesMode === "tree" ? "on" : ""}
                  onClick={() => setFilesMode("tree")}
                >
                  Tree
                </button>
              </div>
            </div>
          </div>

          {filesMode === "git" ? (
            !selectedProjectId ? (
              <div className="module-empty">
                <FolderOpen size={13} aria-hidden="true" /> Open a project to inspect git changes.
              </div>
            ) : gitChanges.length === 0 ? (
              <div className="module-empty">Working tree is clean.</div>
            ) : (
              <ul className="mod-list compact-list">
                {gitChanges.map((g) => (
                  <li key={g.relPath} className="mod-row">
                    <button
                      type="button"
                      className="mod-row-main"
                      onClick={() => g.status !== "deleted" && openFilePreview(g.relPath)}
                      disabled={g.status === "deleted"}
                      title={g.relPath}
                    >
                      <span className="file-row-line">
                        <span className={`action-tag ${g.status}`}>{g.status}</span>
                        <span className="mod-row-title">{g.relPath}</span>
                      </span>
                    </button>
                  </li>
                ))}
              </ul>
            )
          ) : filesMode === "chat" ? (
            trackedFiles.length === 0 ? (
              <div className="module-empty">
                No created or referenced files tracked in this chat yet.
              </div>
            ) : (
              <ul className="mod-list compact-list">
                {trackedFiles.map((f) => (
                  <li key={f.id} className="mod-row">
                    <button
                      type="button"
                      className="mod-row-main"
                      onClick={() => openFilePreview(f.relPath)}
                      title={f.relPath}
                    >
                      <span className="file-row-line">
                        <span className={`action-tag ${f.action}`}>{f.action}</span>
                        <span className="mod-row-title">{f.relPath}</span>
                      </span>
                    </button>
                  </li>
                ))}
              </ul>
            )
          ) : selectedProjectId ? (
            <div className="right-tree-wrap">
              <FileTree
                key={selectedProjectId}
                projectId={selectedProjectId}
                onSelectFile={openFilePreview}
              />
            </div>
          ) : (
            <div className="module-empty">
              <FolderOpen size={13} aria-hidden="true" /> Open a project to browse files.
            </div>
          )}
        </section>

        {/* Module 4: Unified MCP Tools */}
        <section className="panel-module">
          <div className="module-head">
            <h2 className="module-title">
              <Plug size={12} aria-hidden="true" /> Unified MCP Tools
            </h2>
            <div className="module-head-actions">
              <button
                type="button"
                className="mini-icon"
                onClick={refreshMcp}
                aria-label="Rescan local CLI MCP configs"
                title="Rescan local CLI MCP configs"
              >
                <RefreshCw size={12} aria-hidden="true" />
              </button>
              <button type="button" className="chip-btn" onClick={() => setCenterView("mcp")}>
                <Plus size={12} aria-hidden="true" />
                <span>Manage</span>
              </button>
            </div>
          </div>

          {bootstrapping ? (
            <div className="module-empty">Scanning local CLI MCP tools...</div>
          ) : mcpServers.length === 0 ? (
            <div className="module-empty">
              <span>No unified MCP servers yet.</span>
              <button type="button" className="inline-link" onClick={() => setCenterView("mcp")}>
                Import from agy or other CLIs
              </button>
            </div>
          ) : (
            <ul className="mcp-mini-list">
              {mcpServers.map((s) => (
                <li key={s.id} className={`mcp-mini-card ${s.enabled ? "on" : "off"}`}>
                  <div className="mcp-mini-top">
                    <div className="mcp-mini-name">
                      <Cpu size={12} aria-hidden="true" />
                      <span>{s.name}</span>
                    </div>
                    <button
                      type="button"
                      role="switch"
                      aria-checked={s.enabled}
                      className={`switch-btn ${s.enabled ? "on" : ""}`}
                      onClick={() => toggleMcp(s.id, !s.enabled)}
                      aria-label={`Toggle ${s.name}`}
                    >
                      <span />
                    </button>
                  </div>
                  <div className="mcp-target-pills">
                    {CLI_LABELS.map((cli) => {
                      const active = s.targets.includes(cli.id);
                      return (
                        <button
                          key={cli.id}
                          type="button"
                          className={`cli-chip ${active ? "on" : ""}`}
                          aria-pressed={active}
                          onClick={() => toggleTarget(s.id, s.targets, cli.id)}
                          title={`Share ${s.name} with ${cli.short}`}
                        >
                          {cli.short}
                        </button>
                      );
                    })}
                  </div>
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>
    </aside>
  );
}
