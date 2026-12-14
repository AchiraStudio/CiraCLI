import { useEffect, useState } from "react";
import { Cpu, KeyRound, Plus, RefreshCw, Trash2 } from "lucide-react";
import { api, ApiEndpoint, errorMessage } from "../api";
import { DEFAULT_COMPACT_AT, usePick } from "../store";
import { useUpdater } from "../updater";
import { modelFor } from "../models";
import ModelPicker from "./ModelPicker";
import CustomSelect from "./CustomSelect";

const COMPACT_CHOICES = [0, 100_000, 200_000, DEFAULT_COMPACT_AT, 600_000, 800_000];
const blank = {
  id: "",
  name: "",
  kind: "openai",
  baseUrl: "https://api.openai.com/v1",
  models: "",
  apiKey: "",
  maxTokens: "",
  temperature: "",
  effort: "",
  timeoutSecs: "",
  headers: "",
  /** Stored headers are replaced only when the user says so. */
  replaceHeaders: false,
};

const PRESETS = [
  { name: "OpenAI", kind: "openai", baseUrl: "https://api.openai.com/v1" },
  { name: "Anthropic", kind: "anthropic", baseUrl: "https://api.anthropic.com" },
  { name: "Gemini", kind: "openai", baseUrl: "https://generativelanguage.googleapis.com/v1beta/openai" },
  { name: "Ollama", kind: "openai", baseUrl: "http://localhost:11434/v1" },
];

const number = (text: string) => (text.trim() === "" || Number.isNaN(Number(text)) ? null : Number(text));

/** One "Name: value" per line. */
function parseHeaders(text: string) {
  const headers: Record<string, string> = {};
  for (const line of text.split("\n")) {
    const at = line.indexOf(":");
    if (at > 0) headers[line.slice(0, at).trim()] = line.slice(at + 1).trim();
  }
  return headers;
}

function Updates() {
  const { status, version, nextVersion, error, auto, setAuto, check, setOpen } = useUpdater();
  return (
    <section className="surface-card">
      <div className="card-head">
        <div>
          <h2>Updates</h2>
          <p className="card-sub">CiraCLI {version || "development build"}</p>
        </div>
        <button type="button" className="btn-ghost" onClick={() => check(true)} disabled={status === "checking"}>
          <RefreshCw size={13} aria-hidden="true" className={status === "checking" ? "spin" : ""} />
          <span>Check now</span>
        </button>
      </div>
      <label className="check-row">
        <input type="checkbox" checked={auto} onChange={(e) => setAuto(e.target.checked)} />
        <span>Download updates in the background and ask before restarting</span>
      </label>
      {status === "current" && <p className="muted-note">You are up to date.</p>}
      {status === "ready" && (
        <p className="muted-note">
          {nextVersion} is downloaded.{" "}
          <button type="button" className="inline-link" onClick={() => setOpen(true)}>
            Install it
          </button>
        </p>
      )}
      {status === "error" && <p className="task-bar-error">{error}</p>}
    </section>
  );
}

export default function ModelsView() {
  const { providers, activeProvider, activeModel, setProviderAndModel, refreshProviders, refreshingProviders, reloadProviders, compactAt, setCompactAt, centerView } =
    usePick(
      "providers",
      "activeProvider",
      "activeModel",
      "setProviderAndModel",
      "refreshProviders",
      "refreshingProviders",
      "reloadProviders",
      "compactAt",
      "setCompactAt",
      "centerView",
    );
  const [endpoints, setEndpoints] = useState<ApiEndpoint[]>([]);
  const [form, setForm] = useState<typeof blank | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState("");
  const [confirmId, setConfirmId] = useState("");
  const [tested, setTested] = useState<Record<string, string>>({});

  useEffect(() => {
    if (centerView === "models") api.apiEndpointList().then(setEndpoints, (e) => setError(errorMessage(e)));
  }, [centerView]);

  async function run(label: string, work: () => Promise<void>) {
    setBusy(label);
    setError("");
    try {
      await work();
    } catch (e) {
      setError(errorMessage(e));
    }
    setBusy("");
  }

  const save = (e: React.FormEvent) => {
    e.preventDefault();
    if (!form) return;
    run("save", async () => {
      const saved = await api.apiEndpointSave({
        id: form.id || undefined,
        name: form.name,
        kind: form.kind,
        baseUrl: form.baseUrl,
        models: form.models.split(/[\n,]/),
        apiKey: form.apiKey || undefined,
        options: {
          maxTokens: number(form.maxTokens),
          temperature: number(form.temperature),
          effort: form.effort || null,
          timeoutSecs: number(form.timeoutSecs),
        },
        headers: !form.id || form.replaceHeaders ? parseHeaders(form.headers) : undefined,
      });
      setEndpoints(saved);
      setForm(null);
      await reloadProviders();
    });
  };

  const fetchModels = (endpoint: ApiEndpoint) =>
    run(endpoint.id, async () => {
      const models = await api.apiEndpointModels(endpoint.id);
      if (models.length === 0) throw "The endpoint listed no models. Type them in instead.";
      setEndpoints(
        await api.apiEndpointSave({
          id: endpoint.id,
          name: endpoint.name,
          kind: endpoint.kind,
          baseUrl: endpoint.baseUrl,
          models,
          options: endpoint.options,
        }),
      );
      await reloadProviders();
    });

  /** Reaches the server with the stored key, without changing anything. */
  const test = (endpoint: ApiEndpoint) =>
    run(endpoint.id, async () => {
      setTested((t) => ({ ...t, [endpoint.id]: "Testing..." }));
      try {
        const models = await api.apiEndpointModels(endpoint.id);
        setTested((t) => ({ ...t, [endpoint.id]: `Connected, ${models.length} models listed.` }));
      } catch (e) {
        setTested((t) => ({ ...t, [endpoint.id]: `Failed: ${errorMessage(e)}` }));
      }
    });

  const edit = (e: ApiEndpoint) =>
    setForm({
      ...blank,
      id: e.id,
      name: e.name,
      kind: e.kind,
      baseUrl: e.baseUrl,
      models: e.models.join(", "),
      maxTokens: e.options.maxTokens?.toString() ?? "",
      temperature: e.options.temperature?.toString() ?? "",
      effort: e.options.effort ?? "",
      timeoutSecs: e.options.timeoutSecs?.toString() ?? "",
    });

  const clis = providers.filter((p) => !p.id.startsWith("api:"));
  const stored = endpoints.find((e) => e.id === form?.id)?.headerNames ?? [];

  return (
    <div className="hub-page">
      <div className="hub-header">
        <div>
          <h1>
            <Cpu size={20} aria-hidden="true" /> Models &amp; settings
          </h1>
          <p>Agent CLIs on this machine, your own API endpoints, context handling and updates.</p>
        </div>
      </div>

      <section className="surface-card">
        <div className="card-head">
          <div>
            <h2>Agent CLIs</h2>
            <p className="card-sub">
              Detected on this machine. Each remembers its own model; choosing one switches the current chat to it.
            </p>
          </div>
          <button type="button" className="btn-ghost" onClick={refreshProviders} disabled={refreshingProviders}>
            <RefreshCw size={13} aria-hidden="true" className={refreshingProviders ? "spin" : ""} />
            <span>Detect again</span>
          </button>
        </div>
        <ul className="model-list">
          {clis.map((p) => (
            <li key={p.id} className="discovered-row">
              <div className="unified-main">
                <div className="unified-title">
                  <strong>{p.name}</strong>
                  <span className={p.installed ? "tiny-tag ok" : "tiny-tag"}>{p.installed ? "installed" : "not found"}</span>
                  {p.id === activeProvider && <span className="tiny-tag accent">in use</span>}
                </div>
                <div className="mono-sub">{p.path ?? `Install the \`${p.binary}\` command, then detect again.`}</div>
              </div>
              {p.installed && p.models.length > 0 && (
                <ModelPicker
                  provider={p}
                  value={p.id === activeProvider ? activeModel : modelFor(p)}
                  onChange={(model) => void setProviderAndModel(p.id, model)}
                />
              )}
            </li>
          ))}
        </ul>
      </section>

      <section className="surface-card">
        <div className="card-head">
          <div>
            <h2>API endpoints</h2>
            <p className="card-sub">
              Your own key, for OpenAI-compatible servers (including local ones) or Anthropic. Chat only: they cannot
              touch files. Keys are kept in Windows Credential Manager.
            </p>
          </div>
          <button type="button" className="btn-primary" onClick={() => setForm(blank)}>
            <Plus size={14} aria-hidden="true" />
            <span>Add endpoint</span>
          </button>
        </div>
        {error && <p className="task-bar-error">{error}</p>}
        {form && (
          <form className="mcp-form endpoint-form" onSubmit={save}>
            {!form.id && (
              <div className="settings-actions">
                {PRESETS.map((p) => (
                  <button
                    key={p.name}
                    type="button"
                    className="chip-btn"
                    onClick={() => setForm({ ...form, name: p.name, kind: p.kind, baseUrl: p.baseUrl })}
                  >
                    {p.name}
                  </button>
                ))}
              </div>
            )}
            <div className="form-grid">
              <label className="field">
                <span>Name</span>
                <input value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} required autoFocus />
              </label>
              <div className="field">
                <span>Type</span>
                <div className="mm-seg" role="radiogroup" aria-label="Type">
                  {[
                    ["openai", "OpenAI-compatible", "https://api.openai.com/v1"],
                    ["anthropic", "Anthropic", "https://api.anthropic.com"],
                  ].map(([kind, label, baseUrl]) => (
                    <button
                      key={kind}
                      type="button"
                      role="radio"
                      aria-checked={form.kind === kind}
                      className={form.kind === kind ? "on" : ""}
                      onClick={() => form.kind !== kind && setForm({ ...form, kind, baseUrl })}
                    >
                      {label}
                    </button>
                  ))}
                </div>
              </div>
              <label className="field">
                <span>Base URL</span>
                <input value={form.baseUrl} onChange={(e) => setForm({ ...form, baseUrl: e.target.value })} required />
              </label>
            </div>
            <label className="field">
              <span>API key {form.id && "(leave blank to keep the stored one)"}</span>
              <input
                type="password"
                autoComplete="off"
                value={form.apiKey}
                onChange={(e) => setForm({ ...form, apiKey: e.target.value })}
              />
            </label>
            <label className="field">
              <span>Models, comma separated (or save, then fetch them)</span>
              <input value={form.models} onChange={(e) => setForm({ ...form, models: e.target.value })} />
            </label>
            <details className="endpoint-advanced">
              <summary>Advanced</summary>
              <div className="form-grid">
                <label className="field">
                  <span>Max reply tokens</span>
                  <input
                    type="number"
                    min={1}
                    value={form.maxTokens}
                    onChange={(e) => setForm({ ...form, maxTokens: e.target.value })}
                  />
                </label>
                <label className="field">
                  <span>Temperature</span>
                  <input
                    type="number"
                    min={0}
                    max={2}
                    step={0.1}
                    value={form.temperature}
                    onChange={(e) => setForm({ ...form, temperature: e.target.value })}
                  />
                </label>
                <label className="field">
                  <span>Reasoning effort</span>
                  <CustomSelect
                    value={form.effort}
                    onChange={(effort) => setForm({ ...form, effort })}
                    options={[
                      { value: "", label: "Server default" },
                      { value: "low", label: "Low" },
                      { value: "medium", label: "Medium" },
                      { value: "high", label: "High" },
                    ]}
                  />
                </label>
                <label className="field">
                  <span>Time limit (seconds)</span>
                  <input
                    type="number"
                    min={1}
                    value={form.timeoutSecs}
                    onChange={(e) => setForm({ ...form, timeoutSecs: e.target.value })}
                  />
                </label>
              </div>
              {stored.length > 0 && (
                <label className="check-row">
                  <input
                    type="checkbox"
                    checked={form.replaceHeaders}
                    onChange={(e) => setForm({ ...form, replaceHeaders: e.target.checked })}
                  />
                  <span>Replace the stored headers ({stored.join(", ")})</span>
                </label>
              )}
              {(stored.length === 0 || form.replaceHeaders) && (
                <label className="field">
                  <span>Extra headers, one "Name: value" per line. Kept in Windows Credential Manager.</span>
                  <textarea
                    rows={2}
                    value={form.headers}
                    onChange={(e) =>
                      setForm({ ...form, headers: e.target.value, replaceHeaders: true })
                    }
                  />
                </label>
              )}
            </details>
            <div className="form-footer">
              <button type="button" className="btn-ghost" onClick={() => setForm(null)}>
                Cancel
              </button>
              <button type="submit" className="btn-primary" disabled={busy === "save"}>
                Save
              </button>
            </div>
          </form>
        )}
        <ul className="model-list">
          {endpoints.map((e) => (
            <li key={e.id} className="discovered-row">
              <div className="unified-main">
                <div className="unified-title">
                  <strong>{e.name}</strong>
                  <span className="tiny-tag">{e.kind}</span>
                  <span className={e.hasKey ? "tiny-tag ok" : "tiny-tag warn"}>
                    <KeyRound size={10} aria-hidden="true" /> {e.hasKey ? "key stored" : "no key"}
                  </span>
                </div>
                <div className="mono-sub">
                  {e.baseUrl} · {e.models.length} models
                </div>
                {tested[e.id] && <div className="desc-sub">{tested[e.id]}</div>}
              </div>
              <button type="button" className="chip-btn" onClick={() => test(e)} disabled={busy === e.id}>
                Test
              </button>
              <button type="button" className="chip-btn" onClick={() => fetchModels(e)} disabled={busy === e.id}>
                {busy === e.id ? "Fetching..." : "Fetch models"}
              </button>
              <button type="button" className="chip-btn" onClick={() => edit(e)}>
                Edit
              </button>
              <button
                type="button"
                className={confirmId === e.id ? "chip-btn danger" : "mini-icon danger"}
                aria-label={`Remove ${e.name}`}
                onBlur={() => setConfirmId("")}
                onClick={() =>
                  confirmId === e.id
                    ? run(e.id, async () => {
                        setEndpoints(await api.apiEndpointRemove(e.id));
                        await reloadProviders();
                      })
                    : setConfirmId(e.id)
                }
              >
                <Trash2 size={13} aria-hidden="true" />
                {confirmId === e.id && "Remove?"}
              </button>
            </li>
          ))}
        </ul>
        {endpoints.length === 0 && !form && <div className="empty-state">No endpoints yet.</div>}
      </section>

      <section className="surface-card">
        <h2>Auto-compact</h2>
        <p className="card-sub">
          When a chat nears this size, older messages are summarized by the agent you are using, and only the summary
          and recent messages are sent. Nothing is deleted from the chat. Haiku is capped at 150k.
        </p>
        <div className="mm-seg compact-seg" role="radiogroup" aria-label="Auto-compact threshold in tokens">
          {[...new Set([...COMPACT_CHOICES, compactAt])]
            .sort((a, b) => a - b)
            .map((n) => (
              <button
                key={n}
                type="button"
                role="radio"
                aria-checked={compactAt === n}
                className={compactAt === n ? "on" : ""}
                title={n === DEFAULT_COMPACT_AT ? "Default" : undefined}
                onClick={() => setCompactAt(n)}
              >
                {n === 0 ? "Off" : `${n / 1000}k`}
              </button>
            ))}
        </div>
      </section>

      <Updates />
    </div>
  );
}
