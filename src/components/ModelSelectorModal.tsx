import { useMemo } from "react";
import { Check, RefreshCw, X } from "lucide-react";
import { groupModels, ModelGroup, modelFor, variantFor } from "../models";
import { formatContext } from "../labels";
import { ChatMode, usePick } from "../store";
import Modal from "./Modal";

const MODES: { id: ChatMode; label: string; desc: string }[] = [
  { id: "chat", label: "Accept Edits", desc: "Interactive turns with edit access" },
  { id: "plan", label: "Plan", desc: "Read-only exploration and planning" },
  { id: "auto", label: "Autonomous", desc: "Multi-step tasks with minimal stops" },
];

export default function ModelSelectorModal() {
  const { modelModalOpen, setModelModalOpen, providers, refreshingProviders, refreshProviders, activeProvider, activeModel, chatMode, setChatMode, setProviderAndModel } = usePick("modelModalOpen", "setModelModalOpen", "providers", "refreshingProviders", "refreshProviders", "activeProvider", "activeModel", "chatMode", "setChatMode", "setProviderAndModel");

  const provider = providers.find((p) => p.id === activeProvider) ?? providers[0];

  const groups = useMemo(() => groupModels(provider?.models ?? []), [provider]);

  const activeGroup = groups.find((g) => g.variants.some((v) => v.id === activeModel)) ?? groups[0];
  const activeVariant = activeGroup?.variants.find((v) => v.id === activeModel);
  const efforts = activeGroup?.variants.filter((v) => v.effort) ?? [];

  // Switching model keeps the current effort when the new one offers it.
  function pickGroup(g: ModelGroup) {
    void setProviderAndModel(provider.id, variantFor(g, activeVariant?.effort).id);
  }

  return (
    <Modal
      open={modelModalOpen && !!provider}
      onClose={() => setModelModalOpen(false)}
      className="mm-dialog"
      labelledBy="model-modal-title"
    >
      {provider && (
        <>
          <div className="mm-head">
            <h2 id="model-modal-title">Model &amp; effort</h2>
            <div className="mm-head-actions">
              <button
                type="button"
                className="icon-btn"
                onClick={refreshProviders}
                disabled={refreshingProviders}
                title="Re-detect installed CLIs and models"
                aria-label="Refresh CLIs"
              >
                <RefreshCw size={14} aria-hidden="true" className={refreshingProviders ? "spin" : ""} />
              </button>
              <button type="button" className="icon-btn" onClick={() => setModelModalOpen(false)} aria-label="Close">
                <X size={16} aria-hidden="true" />
              </button>
            </div>
          </div>

          <div className="mm-section">
            <div className="mm-label">Agent</div>
            <div className="mm-chips" role="radiogroup" aria-label="Agent CLI">
              {providers.map((p) => (
                <button
                  key={p.id}
                  type="button"
                  role="radio"
                  aria-checked={p.id === activeProvider}
                  data-autofocus={p.id === activeProvider || undefined}
                  disabled={!p.installed}
                  className={`mm-chip ${p.id === activeProvider ? "on" : ""}`}
                  title={p.installed ? (p.path ?? p.binary) : `${p.binary} not found on PATH`}
                  onClick={() => {
                    if (p.id !== activeProvider) void setProviderAndModel(p.id, modelFor(p));
                  }}
                >
                  <i className={`cli-dot ${p.installed ? "ok" : "missing"}`} aria-hidden="true" />
                  {p.name}
                </button>
              ))}
            </div>
          </div>

          <div className="mm-section">
            <div className="mm-label">Model</div>
            <div className="mm-models" role="radiogroup" aria-label="Model">
              {groups.map((g) => {
                const on = g === activeGroup;
                return (
                  <button
                    key={g.name}
                    type="button"
                    role="radio"
                    aria-checked={on}
                    className={`mm-model ${on ? "on" : ""}`}
                    onClick={() => pickGroup(g)}
                  >
                    <span>{g.name}</span>
                    {on && <Check size={14} aria-hidden="true" />}
                  </button>
                );
              })}
            </div>
          </div>

          {efforts.length > 1 && (
            <div className="mm-section">
              <div className="mm-label">Effort</div>
              <div className="mm-seg" role="radiogroup" aria-label="Effort">
                {efforts.map((v) => (
                  <button
                    key={v.id}
                    type="button"
                    role="radio"
                    aria-checked={v.id === activeModel}
                    className={v.id === activeModel ? "on" : ""}
                    onClick={() => void setProviderAndModel(provider.id, v.id)}
                  >
                    {v.effort}
                  </button>
                ))}
              </div>
            </div>
          )}

          <div className="mm-section">
            <div className="mm-label">Mode</div>
            <div className="mm-seg" role="radiogroup" aria-label="Execution mode">
              {MODES.map((m) => (
                <button
                  key={m.id}
                  type="button"
                  role="radio"
                  aria-checked={chatMode === m.id}
                  className={chatMode === m.id ? "on" : ""}
                  title={m.desc}
                  onClick={() => setChatMode(m.id)}
                >
                  {m.label}
                </button>
              ))}
            </div>
          </div>

          <div className="mm-foot">
            {activeVariant && (
              <span className="mm-ctx">{formatContext(activeVariant.contextLimit)} context window</span>
            )}
            <span className="mm-current">
              {provider.name} · {activeVariant?.label ?? activeModel}
            </span>
            <button type="button" className="mm-done" onClick={() => setModelModalOpen(false)}>
              Done
            </button>
          </div>
        </>
      )}
    </Modal>
  );
}
