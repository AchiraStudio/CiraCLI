import { useEffect, useMemo, useRef, useState } from "react";
import { Check, Cpu, RefreshCw, Search, ShieldCheck, Terminal, X } from "lucide-react";
import { ChatMode, useStore } from "../store";

function formatContext(tokens: number) {
  if (tokens >= 1_000_000) return `${(tokens / 1_000_000).toFixed(0)}M ctx`;
  return `${Math.round(tokens / 1_000)}k ctx`;
}

const MODES: { id: ChatMode; label: string; desc: string }[] = [
  { id: "chat", label: "Accept Edits", desc: "Interactive workspace turns with edit access" },
  { id: "plan", label: "Plan Only", desc: "Read-only exploration and implementation planning" },
  { id: "auto", label: "Autonomous", desc: "Executes multi-step tasks with minimal stops" },
];

export default function ModelSelectorModal() {
  const {
    modelModalOpen,
    setModelModalOpen,
    providers,
    refreshingProviders,
    refreshProviders,
    activeProvider,
    activeModel,
    chatMode,
    setChatMode,
    setProviderAndModel,
    mcpServers,
  } = useStore();

  const [browsingProvider, setBrowsingProvider] = useState(activeProvider);
  const [query, setQuery] = useState("");
  const [familyFilter, setFamilyFilter] = useState("All");
  const searchRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!modelModalOpen) return;
    setBrowsingProvider(activeProvider);
    setQuery("");
    setFamilyFilter("All");
    const timer = setTimeout(() => searchRef.current?.focus(), 20);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setModelModalOpen(false);
    };
    window.addEventListener("keydown", onKey);
    return () => {
      clearTimeout(timer);
      window.removeEventListener("keydown", onKey);
    };
  }, [modelModalOpen, activeProvider, setModelModalOpen]);

  const currentProvider = useMemo(
    () => providers.find((p) => p.id === browsingProvider) ?? providers[0],
    [providers, browsingProvider],
  );

  const families = useMemo(() => {
    const set = new Set<string>(["All"]);
    for (const m of currentProvider?.models ?? []) set.add(m.family);
    return Array.from(set);
  }, [currentProvider]);

  const filteredModels = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (currentProvider?.models ?? []).filter((m) => {
      if (familyFilter !== "All" && m.family !== familyFilter) return false;
      if (!q) return true;
      return (
        m.label.toLowerCase().includes(q) ||
        m.id.toLowerCase().includes(q) ||
        m.family.toLowerCase().includes(q) ||
        (m.effort?.toLowerCase().includes(q) ?? false)
      );
    });
  }, [currentProvider, familyFilter, query]);

  if (!modelModalOpen) return null;

  const sharedMcpCount = currentProvider
    ? mcpServers.filter((s) => s.enabled && s.targets.includes(currentProvider.id)).length
    : 0;

  return (
    <div
      className="modal-scrim"
      onClick={() => setModelModalOpen(false)}
      role="presentation"
    >
      <div
        className="model-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="model-modal-title"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="model-modal-head">
          <div>
            <h2 id="model-modal-title">Agent CLI and Model Selection</h2>
            <p className="modal-sub">
              Switch native coding CLIs, inspect live models, and choose an execution policy.
            </p>
          </div>
          <div className="modal-head-actions">
            <button
              type="button"
              className="btn-ghost"
              onClick={refreshProviders}
              disabled={refreshingProviders}
              title="Re-detect installed CLIs and refresh model catalog"
            >
              <RefreshCw
                size={14}
                aria-hidden="true"
                className={refreshingProviders ? "spin" : ""}
              />
              <span>{refreshingProviders ? "Refreshing..." : "Refresh CLIs"}</span>
            </button>
            <button
              type="button"
              className="icon-btn"
              onClick={() => setModelModalOpen(false)}
              aria-label="Close model selection dialog"
            >
              <X size={16} aria-hidden="true" />
            </button>
          </div>
        </div>

        <div className="model-modal-body">
          {/* Left Rail: Agent CLIs */}
          <div className="provider-rail" role="tablist" aria-label="Agent CLIs">
            <div className="rail-label">Installed &amp; Supported CLIs</div>
            {providers.map((p) => {
              const selected = p.id === browsingProvider;
              const isActive = p.id === activeProvider;
              return (
                <button
                  key={p.id}
                  type="button"
                  role="tab"
                  aria-selected={selected}
                  className={`provider-tab ${selected ? "selected" : ""}`}
                  onClick={() => {
                    setBrowsingProvider(p.id);
                    setFamilyFilter("All");
                  }}
                >
                  <div className="provider-tab-top">
                    <span className="provider-tab-name">{p.name}</span>
                    <span className={`cli-status ${p.installed ? "ready" : "missing"}`}>
                      {p.installed ? "Ready" : "Missing"}
                    </span>
                  </div>
                  <div className="provider-tab-sub">
                    <span>{p.binary}</span>
                    {isActive && <span className="active-tag">Active</span>}
                  </div>
                </button>
              );
            })}
          </div>

          {/* Right Panel: Search, Family Filter, Model Grid, Execution Policy */}
          <div className="model-catalog">
            {currentProvider && (
              <>
                <div className="catalog-banner">
                  <div className="catalog-meta">
                    <span className="meta-item">
                      <Terminal size={13} aria-hidden="true" />
                      {currentProvider.path ?? `${currentProvider.binary} not found on PATH`}
                    </span>
                    <span className="meta-item">
                      <Cpu size={13} aria-hidden="true" />
                      {sharedMcpCount} unified MCP server(s) linked ({currentProvider.mcpFormat})
                    </span>
                  </div>
                </div>

                <div className="catalog-toolbar">
                  <div className="search-field">
                    <label htmlFor="model-search-input" className="sr-only">
                      Filter models
                    </label>
                    <Search size={14} aria-hidden="true" />
                    <input
                      id="model-search-input"
                      ref={searchRef}
                      value={query}
                      onChange={(e) => setQuery(e.target.value)}
                      placeholder={`Search ${currentProvider.name} models...`}
                    />
                    {query && (
                      <button
                        type="button"
                        className="icon-btn"
                        aria-label="Clear model search"
                        onClick={() => setQuery("")}
                      >
                        <X size={13} aria-hidden="true" />
                      </button>
                    )}
                  </div>

                  {families.length > 2 && (
                    <div className="family-filters" role="group" aria-label="Filter by family">
                      {families.map((fam) => (
                        <button
                          key={fam}
                          type="button"
                          className={`filter-chip ${familyFilter === fam ? "on" : ""}`}
                          onClick={() => setFamilyFilter(fam)}
                        >
                          {fam}
                        </button>
                      ))}
                    </div>
                  )}
                </div>

                <div className="model-list">
                  {filteredModels.length === 0 ? (
                    <div className="empty-state">
                      No models match "{query}". Clear the search box to see all{" "}
                      {currentProvider.models.length} models.
                    </div>
                  ) : (
                    filteredModels.map((m) => {
                      const isChosen =
                        activeProvider === currentProvider.id && activeModel === m.id;
                      return (
                        <button
                          key={m.id}
                          type="button"
                          className={`model-card ${isChosen ? "chosen" : ""}`}
                          onClick={async () => {
                            await setProviderAndModel(currentProvider.id, m.id);
                            setModelModalOpen(false);
                          }}
                        >
                          <div className="model-card-main">
                            <div className="model-card-title">
                              <strong>{m.label}</strong>
                              {isChosen && <Check size={14} aria-hidden="true" />}
                            </div>
                            <span className="model-card-id">{m.id}</span>
                          </div>
                          <div className="model-card-tags">
                            {m.effort && <span className="tag">{m.effort}</span>}
                            <span className="tag">{formatContext(m.contextLimit)}</span>
                          </div>
                        </button>
                      );
                    })
                  )}
                </div>

                <div className="policy-bar">
                  <div className="policy-label">
                    <ShieldCheck size={14} aria-hidden="true" />
                    <span>Execution Mode</span>
                  </div>
                  <div className="policy-options" role="radiogroup" aria-label="Execution Mode">
                    {MODES.map((mode) => (
                      <button
                        key={mode.id}
                        type="button"
                        role="radio"
                        aria-checked={chatMode === mode.id}
                        className={`policy-btn ${chatMode === mode.id ? "on" : ""}`}
                        onClick={() => setChatMode(mode.id)}
                        title={mode.desc}
                      >
                        {mode.label}
                      </button>
                    ))}
                  </div>
                </div>
              </>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
