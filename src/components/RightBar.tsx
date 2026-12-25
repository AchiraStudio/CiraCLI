import { useEffect, useState } from "react";
import { RefreshCw, Square } from "lucide-react";
import { usePick } from "../store";
import { tools } from "../tools-api";
import { fmtTokens, USAGE_LABELS } from "../usage";
import FileTree from "./FileTree";
import Module from "./Module";

/** "Weekly Limit Remaining" and "5-Hour Session" become short, comparable names. */
function windowName(window: string) {
  if (/five|5[- ]?h/i.test(window)) return "5-hour window";
  if (/week|7[- ]?d/i.test(window)) return "Weekly";
  return window.replace(/limit|remaining/gi, "").trim() || window;
}

/** `agy` reports ISO times; Claude reports its own wording, which is kept. */
function resetText(at: string | null) {
  if (!at) return "";
  if (!/^\d{4}-\d{2}-\d{2}T/.test(at)) return `resets ${at.replace(/\s*\([^)]*\)\s*$/, "")}`;
  const minutes = Math.round((new Date(at).getTime() - Date.now()) / 60_000);
  if (!Number.isFinite(minutes) || minutes <= 0) return "resets now";
  if (minutes < 60) return `resets in ${minutes}m`;
  if (minutes < 2880) return `resets in ${Math.floor(minutes / 60)}h ${minutes % 60}m`;
  return `resets in ${Math.round(minutes / 1440)} days`;
}

/** A few figures side by side, each under its name. */
function Stats({ title, tag, items }: { title?: string; tag?: string; items: [string, string][] }) {
  return (
    <div className="stat-block">
      {title && (
        <div className="quota-head">
          <span>{title}</span>
          {tag && <span className="tiny-tag">{tag}</span>}
        </div>
      )}
      <dl className="stat-grid">
        {items.map(([name, value]) => (
          <div key={name} className="stat" title={`${name}: ${value}`}>
            <dt>{name}</dt>
            <dd>{value}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}

/** Git's own words for a change, shown as the sidebar groups. */
const CHANGE_GROUPS = [
  { status: "modified", label: "Updated", letter: "M" },
  { status: "created", label: "Added", letter: "A" },
  { status: "deleted", label: "Removed", letter: "D" },
] as const;

export default function RightBar() {
  const {
    selectedProjectId,
    projects,
    projectStats,
    projectKnowledge,
    gitChanges,
    refreshGitStatus,
    watchGitStatus,
    stats,
    providers,
    quotaUsage,
    refreshProviders,
    refreshingProviders,
    trackedFiles,
    mcpServers,
    toggleMcp,
    skills,
    toggleSkill,
    activeRuns,
    cancelRun,
    setCenterView,
    openChangeReview,
    openProjectIntelligence,
    openFilePreview,
    selectedConversationId,
    activeProvider,
    compactAt,
    compactingId,
    compactNow,
    graph,
    setFilesTab,
    messages,
  } = usePick(
    "selectedProjectId",
    "projects",
    "projectStats",
    "projectKnowledge",
    "gitChanges",
    "refreshGitStatus",
    "watchGitStatus",
    "stats",
    "providers",
    "quotaUsage",
    "refreshProviders",
    "refreshingProviders",
    "trackedFiles",
    "mcpServers",
    "toggleMcp",
    "skills",
    "toggleSkill",
    "activeRuns",
    "cancelRun",
    "setCenterView",
    "openChangeReview",
    "openProjectIntelligence",
    "openFilePreview",
    "selectedConversationId",
    "activeProvider",
    "compactAt",
    "compactingId",
    "compactNow",
    "graph",
    "setFilesTab",
    "messages",
  );

  const [fileList, setFileList] = useState<"tree" | "chat">("tree");
  const [allAgents, setAllAgents] = useState(false);

  const project = projects.find((p) => p.id === selectedProjectId);
  const ctx = stats?.context;
  const used = ctx?.usedTokens ?? 0;
  const limit = ctx?.limitTokens || 1_000_000;
  const percent = Math.min(100, Math.round((used / limit) * 100));
  const reported = ctx?.reportedInputTokens ?? 0;
  const liveQuota = quotaUsage.filter((q) => q.provider === activeProvider);
  const tightest = liveQuota.length > 0 ? Math.min(...liveQuota.map((q) => q.remainingPct)) : null;

  const selectedRun = selectedConversationId ? activeRuns[selectedConversationId] : undefined;
  const chatUsage = messages.reduce(
    (sum, m) =>
      m.role === "assistant"
        ? {
            input: sum.input + m.inputTokens,
            cached: sum.cached + (m.cachedTokens ?? 0),
            output: sum.output + m.outputTokens,
            estimated: sum.estimated || Boolean(m.usageEstimated && m.inputTokens + m.outputTokens > 0),
          }
        : sum,
    { input: 0, cached: 0, output: 0, estimated: false },
  );

  const liveRunList = Object.values(activeRuns);
  const runningCount = liveRunList.length;
  // Only commands that are still executing. A run that stops drops out of activeRuns, so the list clears with it.
  const liveCommands = liveRunList.flatMap((run) =>
    run.streamingParts.flatMap((part) =>
      part.type === "step" && part.kind === "command" && !part.done
        ? [{ conversationId: run.conversationId, step: part }]
        : [],
    ),
  );
  const activeMcps = mcpServers.filter((s) => s.enabled).length;
  const activeSkills = skills.filter((s) => s.enabled).length;
  const pinnedNotes = projectKnowledge.filter((k) => k.pinned).length;
  // A repository has a .git folder, which is where the branch comes from.
  const isGit = Boolean(projectStats?.gitBranch);

  // Edits can come from outside the app too, so ask git again every few seconds while it is open.
  useEffect(() => {
    if (!selectedProjectId || !isGit) return;
    const tick = () => {
      if (!document.hidden) void watchGitStatus();
    };
    tick();
    const timer = window.setInterval(tick, 4000);
    return () => window.clearInterval(timer);
  }, [selectedProjectId, isGit, watchGitStatus]);

  return (
    <aside className="right-bar" aria-label="Workspace inspector">
      <div className="right-scroll">
        <Module id="context" title="Context" summary={`${fmtTokens(used)} / ${fmtTokens(limit)} · ${percent}%`}>
          <div className="ctx-meter">
            <div className="ctx-track" aria-label="Context window breakdown" title={ctx?.isEstimated ? "Estimated from what is sent" : "As reported by the CLI"}>
              <div
                className="ctx-seg sys"
                style={{
                  width: `${Math.min(100, (((ctx?.systemTokens ?? 0) + (ctx?.knowledgeTokens ?? 0)) / limit) * 100)}%`,
                }}
              />
              <div
                className="ctx-seg mcp"
                style={{
                  width: `${Math.min(100, (((ctx?.mcpTokens ?? 0) + (ctx?.skillsTokens ?? 0)) / limit) * 100)}%`,
                }}
              />
              <div
                className="ctx-seg hist"
                style={{ width: `${Math.min(100, ((ctx?.historyTokens ?? 0) / limit) * 100)}%` }}
              />
              <div
                className="ctx-seg files"
                style={{ width: `${Math.min(100, ((ctx?.filesTokens ?? 0) / limit) * 100)}%` }}
              />
            </div>
            <ul className="ctx-sources">
              {ctx?.sources
                ?.filter((src) => src.tokens > 0)
                .map((src) => (
                  <li key={src.label} className="ctx-source-row" title={src.detail}>
                    <span className="ctx-source-left">
                      <i className={`dot ${src.kind}`} aria-hidden="true" />
                      <span>{src.label}</span>
                    </span>
                    <span className="ctx-source-tok">{fmtTokens(src.tokens)}</span>
                  </li>
                ))}
              {ctx?.isEstimated && reported > 0 && (
                <li className="ctx-source-row" title="Counted by the CLI across every step of its last turn">
                  <span className="ctx-source-left">Last turn, as reported</span>
                  <span className="ctx-source-tok">{fmtTokens(reported)}</span>
                </li>
              )}
            </ul>
            <div className="compact-row">
              <span className="muted-note">
                {compactAt > 0 ? `Compacts near ${fmtTokens(compactAt)}` : "Auto-compact off"}
              </span>
              <button
                type="button"
                className="chip-btn"
                disabled={!selectedConversationId || Boolean(compactingId) || Boolean(activeRuns[selectedConversationId])}
                onClick={compactNow}
                title="Summarize older messages now"
              >
                {compactingId ? "Compacting..." : "Compact"}
              </button>
            </div>
          </div>
        </Module>

        {/* Always mounted, so it neither flickers in and out nor forgets whether it is open. */}
        <Module id="runs" title="Running" summary={String(liveCommands.length)} summaryTone="accent" defaultOpen>
          {liveCommands.length === 0 ? (
            <div className="module-empty">Nothing running.</div>
          ) : (
            <ul className="run-list">
              {liveCommands.map(({ conversationId, step }) => (
                <li key={`${conversationId}-${step.id}`} className="run-row is-running">
                  <div className="run-row-main" title={step.title}>
                    <span className="run-row-top">
                      <span className="run-dot running" aria-hidden="true" />
                      <span className="run-prompt">{step.title}</span>
                    </span>
                  </div>
                  <button
                    type="button"
                    className="mini-icon danger"
                    onClick={() => cancelRun(conversationId)}
                    title="Stop this run"
                    aria-label="Stop run"
                  >
                    <Square size={11} fill="currentColor" aria-hidden="true" />
                  </button>
                </li>
              ))}
            </ul>
          )}
          {runningCount > 1 && (
            <div className="acc-links">
              <button type="button" className="acc-link-btn" onClick={() => void tools.cancelAllRuns()}>
                Stop all
              </button>
            </div>
          )}
        </Module>

        {selectedProjectId && isGit && (
          <Module
            id="git"
            title="Changes"
            summary={gitChanges.length}
            summaryTone={gitChanges.length > 0 ? "warn" : "default"}
            defaultOpen
            action={
              <button
                type="button"
                className="mini-icon"
                onClick={refreshGitStatus}
                aria-label="Refresh git status"
                title="Refresh"
              >
                <RefreshCw size={11} aria-hidden="true" />
              </button>
            }
          >
            {gitChanges.length === 0 ? (
              <div className="module-empty">No changes since the last commit.</div>
            ) : (
              CHANGE_GROUPS.map((group) => {
                const items = gitChanges.filter((g) => g.status === group.status);
                if (items.length === 0) return null;
                return (
                  <div key={group.status} className="change-group">
                    <span className="muted-note">
                      {group.label} ({items.length})
                    </span>
                    <ul className="mod-list compact-list">
                      {items.slice(0, 6).map((g) => (
                        <li key={g.relPath} className="mod-row">
                          <button
                            type="button"
                            className="mod-row-main"
                            data-ctx-rel={g.relPath}
                            onClick={() => openChangeReview(g.relPath)}
                            title={`Review diff for ${g.relPath}`}
                          >
                            <span className="file-row-line">
                              <span className={`action-tag ${g.status}`}>{group.letter}</span>
                              <span className="mod-row-title">{g.relPath}</span>
                            </span>
                          </button>
                        </li>
                      ))}
                    </ul>
                  </div>
                );
              })
            )}
            {gitChanges.length > 0 && (
              <button type="button" className="acc-link-btn" onClick={() => openChangeReview(null)}>
                Review all {gitChanges.length}
              </button>
            )}
          </Module>
        )}

        {selectedProjectId && (
          <Module
            id="intelligence"
            title="Intelligence"
            summary={pinnedNotes > 0 ? `${pinnedNotes} pinned` : undefined}
          >
            <Stats
              title="Code map"
              tag={graph ? undefined : "Building..."}
              items={[
                ["Files", graph ? String(graph.files.length) : "-"],
                ["Links", graph ? String(graph.edges.length) : "-"],
                ["Pinned", String(pinnedNotes)],
              ]}
            />
            <div className="acc-links">
              <button
                type="button"
                className="acc-link-btn"
                onClick={() => {
                  setFilesTab("graph");
                  setCenterView("files");
                }}
              >
                Open map
              </button>
              <button type="button" className="acc-link-btn" onClick={openProjectIntelligence}>
                {project?.instructions?.trim() ? "Notes and instructions" : "Add notes"}
              </button>
            </div>
          </Module>
        )}

        {selectedProjectId && (
          <Module id="files" title="Files" summary={projectStats?.fileCount ?? 0}>
            <div className="mini-seg" role="tablist" aria-label="Files view">
              <button
                type="button"
                role="tab"
                aria-selected={fileList === "tree"}
                className={fileList === "tree" ? "on" : ""}
                onClick={() => setFileList("tree")}
              >
                Tree
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={fileList === "chat"}
                className={fileList === "chat" ? "on" : ""}
                onClick={() => setFileList("chat")}
              >
                In chat ({trackedFiles.length})
              </button>
            </div>
            {fileList === "tree" ? (
              <div className="right-tree-wrap">
                <FileTree key={selectedProjectId} projectId={selectedProjectId} onSelectFile={openFilePreview} />
              </div>
            ) : trackedFiles.length === 0 ? (
              <div className="module-empty">No files in this chat yet.</div>
            ) : (
              <ul className="mod-list compact-list">
                {trackedFiles.map((f) => (
                  <li key={f.id} className="mod-row">
                    <button
                      type="button"
                      className="mod-row-main"
                      data-ctx-rel={f.relPath}
                      onClick={() => openFilePreview(f.relPath)}
                      title={f.relPath}
                    >
                      <span className="file-row-line">
                        <span className={`action-tag ${f.action}`}>{f.action[0]?.toUpperCase()}</span>
                        <span className="mod-row-title">{f.relPath}</span>
                      </span>
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </Module>
        )}

        {(mcpServers.length > 0 || skills.length > 0) && (
          <Module id="tools" title="MCP & Skills" summary={`${activeMcps + activeSkills} on`}>
            {[
              {
                label: "MCP",
                view: "mcp" as const,
                items: mcpServers.map((m) => ({ ...m, hint: m.command || m.url, toggle: toggleMcp })),
              },
              {
                label: "Skills",
                view: "skills" as const,
                items: skills.map((k) => ({ ...k, hint: k.description || k.name, toggle: toggleSkill })),
              },
            ]
              .filter((group) => group.items.length > 0)
              .map((group) => (
                <div key={group.label}>
                  <h3 className="acc-sub">{group.label}</h3>
                  <ul className="simple-toggle-list">
                    {group.items.slice(0, 6).map((item) => (
                      <li key={item.id} className="simple-toggle-row">
                        <span className="mod-row-title" title={item.hint}>
                          {item.name}
                        </span>
                        <button
                          type="button"
                          role="switch"
                          aria-checked={item.enabled}
                          className={`switch-btn ${item.enabled ? "on" : ""}`}
                          onClick={() => item.toggle(item.id, !item.enabled)}
                          aria-label={`Toggle ${item.name}`}
                        >
                          <span />
                        </button>
                      </li>
                    ))}
                  </ul>
                  <button type="button" className="acc-link-btn" onClick={() => setCenterView(group.view)}>
                    {group.items.length > 6 ? `All ${group.items.length}` : "Manage"}
                  </button>
                </div>
              ))}
          </Module>
        )}

        <Module
          id="usage"
          title="Usage"
          summary={tightest === null ? undefined : `${tightest}% left`}
          summaryTone={tightest !== null && tightest <= 20 ? "warn" : "default"}
          action={
            <button
              type="button"
              className="mini-icon"
              onClick={refreshProviders}
              disabled={refreshingProviders}
              aria-label="Refresh live CLI quota usage"
              title="Refresh"
            >
              <RefreshCw size={11} aria-hidden="true" className={refreshingProviders ? "spin" : ""} />
            </button>
          }
        >
          {selectedRun &&
            (selectedRun.usage ? (
              <Stats
                title="This reply"
                tag={USAGE_LABELS[selectedRun.usage.source]}
                items={[
                  // Some CLIs only say what went in once the reply is done.
                  ["In", selectedRun.usage.input > 0 ? fmtTokens(selectedRun.usage.input) : "-"],
                  ["Cached", fmtTokens(selectedRun.usage.cached)],
                  ["Out", fmtTokens(selectedRun.usage.output)],
                  ...(selectedRun.usage.reasoning > 0 ? [["Reasoning", fmtTokens(selectedRun.usage.reasoning)] as [string, string]] : []),
                  ...(selectedRun.usage.costUsd != null ? [["Cost", `$${selectedRun.usage.costUsd.toFixed(3)}`] as [string, string]] : []),
                ]}
              />
            ) : (
              <span className="muted-note">This reply: no figures yet</span>
            ))}
          {chatUsage.input + chatUsage.output > 0 && (
            <Stats
              title="This chat"
              tag={chatUsage.estimated ? "Estimated" : undefined}
              items={[
                ["In", fmtTokens(chatUsage.input)],
                ["Cached", fmtTokens(chatUsage.cached)],
                ["Out", fmtTokens(chatUsage.output)],
              ]}
            />
          )}
          <Stats
            title="Workspace"
            items={[
              ["In", fmtTokens(stats?.totalInputTokens ?? 0)],
              ["Out", fmtTokens(stats?.totalOutputTokens ?? 0)],
              ["Cost", `$${(stats?.totalCostUsd ?? 0).toFixed(2)}`],
            ]}
          />

          {providers
            .filter((p) => p.installed && (allAgents || p.id === activeProvider))
            .map((p) => {
              const pQuotas = quotaUsage.filter((q) => q.provider === p.id);
              const pStat = stats?.byProvider?.find((s) => s.provider === p.id);
              if (pQuotas.length === 0 && !pStat) return null;
              return (
                <div key={p.id} className="quota-list">
                  <div className="quota-head">
                    <span>{p.name}</span>
                    {pStat && <span>{fmtTokens(pStat.inputTokens + pStat.outputTokens)} tokens</span>}
                  </div>
                  {pQuotas.map((q, i) => (
                    <div key={`${q.provider}-${q.group}-${q.window}-${i}`} className="quota-row">
                      <div className="quota-labels">
                        <span>
                          {q.group === p.name ? windowName(q.window) : `${q.group} · ${windowName(q.window)}`}
                        </span>
                        <strong>{q.remainingPct}% left</strong>
                      </div>
                      <div className="quota-bar">
                        <div
                          className={`quota-fill ${q.remainingPct <= 20 ? "low" : ""}`}
                          style={{ width: `${Math.min(100, Math.max(0, q.remainingPct))}%` }}
                        />
                      </div>
                      {q.resetsAt && <span className="quota-reset">{resetText(q.resetsAt)}</span>}
                    </div>
                  ))}
                </div>
              );
            })}
          {providers.filter((p) => p.installed).length > 1 && (
            <button type="button" className="acc-link-btn" onClick={() => setAllAgents((v) => !v)}>
              {allAgents ? "This agent only" : "All agents"}
            </button>
          )}
        </Module>
      </div>
    </aside>
  );
}
