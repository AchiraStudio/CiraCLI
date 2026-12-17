/** Run limits, permissions, providers, backups and the activity log. */
import CiraCodeSettings from "./CiraCodeSettings";
import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import { relaunch } from "@tauri-apps/plugin-process";
import {
  Download,
  FolderOpen,
  Gauge,
  RefreshCw,
  ScrollText,
  Settings,
  ShieldCheck,
  Square,
  Trash2,
  Upload,
} from "lucide-react";
import { errorMessage } from "../api";
import { providerLabel } from "../labels";
import { usePick } from "../store";
import AppUpdate from "./AppUpdate";
import { NumberSetting, SwitchSetting, type SettingsProps, useSettings } from "./SettingRow";
import { ActivityEvent, CliUpdate, CustomCli, ProviderInfo, tools } from "../tools-api";

const STATE_MARK = { supported: "yes", unsupported: "no", unknown: "not verified" } as const;

const EMPTY_CLI: CustomCli = { id: "", name: "", command: "", args: [], models: [] };

function Limits({ settings, apply }: SettingsProps) {
  const { activeRuns } = usePick("activeRuns");
  const [rules, setRules] = useState(() => settings.deniedRules.join("\n"));

  const running = Object.keys(activeRuns).length;

  return (
    <>
      <section className="surface-card">
        <div className="card-head">
          <div>
            <h2>
              <Gauge size={14} aria-hidden="true" /> Runs
            </h2>
            <p className="card-sub">Only one run that can change files works in a folder at a time.</p>
          </div>
          <button type="button" className="btn-ghost" disabled={running === 0} onClick={() => void tools.cancelAllRuns()}>
            <Square size={13} aria-hidden="true" />
            Stop all ({running})
          </button>
        </div>
        <div className="setting-list">
          <NumberSetting
            label="Agents at once"
            hint="0 means no limit."
            max={20}
            value={settings.maxParallelRuns}
            onChange={(maxParallelRuns) => apply({ maxParallelRuns })}
          />
          <NumberSetting
            label="Stop a run after"
            hint="In minutes. 0 means never."
            value={settings.runTimeoutMinutes}
            onChange={(runTimeoutMinutes) => apply({ runTimeoutMinutes })}
          />
          <SwitchSetting
            label="Git checkpoint before a run"
            hint="Saved before every run that may change files."
            checked={settings.checkpointBeforeRun}
            onChange={(checkpointBeforeRun) => apply({ checkpointBeforeRun })}
          />
        </div>
      </section>

      <section className="surface-card">
        <div className="card-head">
          <div>
            <h2>
              <ShieldCheck size={14} aria-hidden="true" /> Always refuse
            </h2>
            <p className="card-sub">
              Permission rules for Claude Code, one per line, such as Bash(rm:*) or WebFetch. Other CLIs cannot be
              restricted this way, and none of this is a sandbox: agents run with your own account.
            </p>
          </div>
        </div>
        <label className="field">
          <span className="sr-only">Refused rules</span>
          <textarea
            rows={4}
            placeholder="Bash(rm:*)"
            value={rules}
            onChange={(e) => setRules(e.target.value)}
            onBlur={() => apply({ deniedRules: rules.split("\n").map((r) => r.trim()).filter(Boolean) })}
          />
        </label>
      </section>
    </>
  );
}

const CLI_STATE = {
  current: "Up to date",
  outdated: "Update available",
  unknown: "Updates itself",
} as const;

function CliUpdates({ settings, apply }: SettingsProps) {
  const { showError, activeRuns } = usePick("showError", "activeRuns");
  const [list, setList] = useState<CliUpdate[]>([]);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    tools.cliUpdates().then(setList, (e) => showError(errorMessage(e)));
    const stop = listen<CliUpdate[]>("cli-updates:updated", ({ payload }) => setList(payload));
    return () => void stop.then((off) => off());
  }, [showError]);

  const running = Object.keys(activeRuns).length;

  async function run(action: () => Promise<CliUpdate[]>) {
    setBusy(true);
    try {
      setList(await action());
    } catch (e) {
      showError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="surface-card">
      <div className="card-head">
        <div>
          <h2>
            <RefreshCw size={14} aria-hidden="true" /> Agent CLI updates
          </h2>
          <p className="card-sub">
            New versions of the agents installed on this PC.
          </p>
        </div>
        <button type="button" className="btn-ghost" disabled={busy} onClick={() => void run(tools.checkCliUpdates)}>
          <RefreshCw size={13} aria-hidden="true" />
          Check now
        </button>
      </div>
      <div className="setting-list">
        <NumberSetting
          label="Check every"
          hint="In minutes. 0 means never."
          value={settings.cliCheckMinutes}
          onChange={(cliCheckMinutes) => apply({ cliCheckMinutes })}
        />
        <SwitchSetting
          label="Install updates by themselves"
          hint="Only while no agent is running."
          checked={settings.cliAutoUpdate}
          onChange={(cliAutoUpdate) => apply({ cliAutoUpdate })}
        />
      </div>
      {list.length === 0 ? (
        <p className="card-sub">No versions to show yet. Press Check now.</p>
      ) : (
        <div className="setting-list">
          {list.map((c) => (
            <div key={c.id} className="setting">
              <div>
                <strong>{c.name}</strong>{" "}
                <span className="card-sub">
                  {c.installed || "version unknown"}
                  {c.state === "outdated" ? ` → ${c.latest}` : ""}
                </span>
                {c.message && <small>{c.message}</small>}
              </div>
              <div className="setting-control">
                <span className="card-sub">{CLI_STATE[c.state]}</span>
                {c.state !== "current" &&
                  (c.updatable ? (
                    <button
                      type="button"
                      className="btn-ghost"
                      disabled={busy || running > 0}
                      onClick={() => void run(() => tools.updateCli(c.id))}
                    >
                      Update
                    </button>
                  ) : (
                    <span className="card-sub">Update it yourself</span>
                  ))}
              </div>
            </div>
          ))}
        </div>
      )}
      {running > 0 && <p className="card-sub">Updates wait until the {running === 1 ? "agent" : "agents"} finish.</p>}
    </section>
  );
}

function Providers() {
  const { showError, reloadProviders } = usePick("showError", "reloadProviders");
  const [info, setInfo] = useState<ProviderInfo[] | null>(null);
  const [custom, setCustom] = useState<CustomCli[]>([]);
  const [form, setForm] = useState<CustomCli>(EMPTY_CLI);
  const [argsText, setArgsText] = useState("");
  const [modelsText, setModelsText] = useState("");

  const load = useCallback(() => {
    tools.providerInfo().then(setInfo, (e) => showError(errorMessage(e)));
    tools.customList().then(setCustom, () => {});
  }, [showError]);

  useEffect(load, [load]);

  function edit(cli: CustomCli) {
    setForm(cli);
    setArgsText(cli.args.join("\n"));
    setModelsText(cli.models.join(", "));
  }

  async function change(action: () => Promise<CustomCli[]>) {
    try {
      setCustom(await action());
      edit(EMPTY_CLI);
      await reloadProviders();
      load();
    } catch (e) {
      showError(errorMessage(e));
    }
  }

  return (
    <>
      <section className="surface-card">
        <div className="card-head">
          <div>
            <h2>What each agent can do here</h2>
            <p className="card-sub">"Not verified" means CiraCLI has not been run against that CLI to confirm it.</p>
          </div>
        </div>
        {!info && <p className="muted-note">Asking each CLI for its version...</p>}
        {info?.map((p) => (
          <details key={p.id} className="provider-info">
            <summary>
              <strong>{providerLabel(p.id)}</strong>
              <span>{p.version || "version unknown"}</span>
              <span>{p.auth === "signed_in" ? "signed in" : "sign-in not detected"}</span>
              {p.testedVersion && <span>checked with {p.testedVersion}</span>}
            </summary>
            <ul>
              {p.capabilities.map((c) => (
                <li key={c.name} className={c.state}>
                  <span>{c.name}</span>
                  <span>{STATE_MARK[c.state]}</span>
                </li>
              ))}
            </ul>
          </details>
        ))}
      </section>

      <section className="surface-card">
        <div className="card-head">
          <div>
            <h2>Custom CLIs</h2>
            <p className="card-sub">
              Any command-line agent. One argument per line; {"{model}"} and {"{prompt}"} are filled in. Without{" "}
              {"{prompt}"} the request is written to its input. Its printed output is the reply.
            </p>
          </div>
        </div>
        {custom.map((cli) => (
          <div key={cli.id} className="settings-row">
            <span>
              <strong>{cli.name}</strong> <code>{[cli.command, ...cli.args].join(" ")}</code>
            </span>
            <button type="button" className="chip-btn" onClick={() => edit(cli)}>
              Edit
            </button>
            <button type="button" className="chip-btn" onClick={() => void change(() => tools.customRemove(cli.id))}>
              <Trash2 size={12} aria-hidden="true" />
              Remove
            </button>
          </div>
        ))}
        <form
          className="endpoint-form"
          onSubmit={(e) => {
            e.preventDefault();
            void change(() =>
              tools.customSave({
                ...form,
                args: argsText.split("\n"),
                models: modelsText.split(","),
              }),
            );
          }}
        >
          <div className="form-grid two">
            <label className="field">
              <span>Name</span>
              <input value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} required />
            </label>
            <label className="field">
              <span>Command or full path</span>
              <input value={form.command} onChange={(e) => setForm({ ...form, command: e.target.value })} required />
            </label>
          </div>
          <label className="field">
            <span>Arguments, one per line</span>
            <textarea rows={3} value={argsText} onChange={(e) => setArgsText(e.target.value)} />
          </label>
          <label className="field">
            <span>Models, separated by commas (optional)</span>
            <input value={modelsText} onChange={(e) => setModelsText(e.target.value)} />
          </label>
          <div className="form-footer">
            {form.id && (
              <button type="button" className="btn-ghost" onClick={() => edit(EMPTY_CLI)}>
                Cancel
              </button>
            )}
            <button type="submit" className="btn-primary">
              {form.id ? "Save changes" : "Add CLI"}
            </button>
          </div>
        </form>
      </section>
    </>
  );
}

function Data() {
  const { showError } = usePick("showError");
  const [message, setMessage] = useState("");
  const [restart, setRestart] = useState(false);
  const filters = [{ name: "CiraCLI backup", extensions: ["db"] }];

  async function exportBackup() {
    try {
      const path = await save({ defaultPath: "ciracli-backup.db", filters });
      if (!path) return;
      await tools.backupExport(path);
      setMessage(`Saved to ${path}`);
    } catch (e) {
      showError(errorMessage(e));
    }
  }

  async function importBackup() {
    try {
      const path = await open({ filters, multiple: false, directory: false });
      if (typeof path !== "string") return;
      await tools.backupImport(path);
      setRestart(true);
      setMessage("The backup replaces your data when CiraCLI restarts. The current database is kept beside it.");
    } catch (e) {
      showError(errorMessage(e));
    }
  }

  return (
    <section className="surface-card">
      <div className="card-head">
        <div>
          <h2>Backup and data</h2>
          <p className="card-sub">Chats, projects, notes, tasks and settings. API keys and attached files are not included.</p>
        </div>
      </div>
      <div className="settings-actions">
        <button type="button" className="btn-ghost" onClick={exportBackup}>
          <Download size={13} aria-hidden="true" />
          Export
        </button>
        <button type="button" className="btn-ghost" onClick={importBackup}>
          <Upload size={13} aria-hidden="true" />
          Import
        </button>
        <button type="button" className="btn-ghost" onClick={() => void tools.openDataFolder().catch(() => {})}>
          <FolderOpen size={13} aria-hidden="true" />
          Data and log folder
        </button>
        {restart && (
          <button type="button" className="btn-primary" onClick={() => void relaunch()}>
            Restart now
          </button>
        )}
      </div>
      {message && <p className="muted-note">{message}</p>}
    </section>
  );
}

function Activity() {
  const { showError, activeRuns } = usePick("showError", "activeRuns");
  const [events, setEvents] = useState<ActivityEvent[]>([]);

  const load = useCallback(() => {
    tools.activityList(null).then(setEvents, (e) => showError(errorMessage(e)));
  }, [showError]);

  useEffect(load, [load, activeRuns]);

  return (
    <section className="surface-card">
      <div className="card-head">
        <div>
          <h2>
            <ScrollText size={14} aria-hidden="true" /> Activity log
          </h2>
          <p className="card-sub">Runs, commits, checkpoints and settings changes, newest first.</p>
        </div>
        <div className="settings-actions">
          <button type="button" className="chip-btn" onClick={load}>
            Refresh
          </button>
          <button type="button" className="chip-btn" onClick={() => void tools.activityClear().then(load)}>
            Clear
          </button>
        </div>
      </div>
      <ul className="activity-log">
        {events.length === 0 && <li className="muted-note">Nothing recorded yet.</li>}
        {events.map((e) => (
          <li key={e.id}>
            <time>{new Date(e.at).toLocaleString()}</time>
            <span className="tiny-tag">{e.kind}</span>
            <span>{e.summary}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}

const SECTIONS = [
  { id: "updates", label: "Updates" },
  { id: "agents", label: "Agents" },
  { id: "data", label: "Data" },
] as const;

export default function SettingsView() {
  const { settings, apply } = useSettings();
  const [section, setSection] = useState<(typeof SECTIONS)[number]["id"]>("updates");

  return (
    <div className="hub-page settings-page">
      <div className="hub-header">
        <div>
          <h1>
            <Settings size={20} aria-hidden="true" /> Settings
          </h1>
          <p>Updates, how agents run, and your data.</p>
        </div>
        <div className="mm-seg" role="group" aria-label="Settings section">
          {SECTIONS.map((s) => (
            <button
              key={s.id}
              type="button"
              className={section === s.id ? "on" : ""}
              aria-pressed={section === s.id}
              onClick={() => setSection(s.id)}
            >
              {s.label}
            </button>
          ))}
        </div>
      </div>
      {/* All stay mounted, so switching back does not ask every CLI for its version again. */}
      <div className="settings-group" hidden={section !== "updates"}>
        <AppUpdate />
        {settings && <CiraCodeSettings settings={settings} apply={apply} />}
        {settings && <CliUpdates settings={settings} apply={apply} />}
      </div>
      <div className="settings-group" hidden={section !== "agents"}>
        {settings && <Limits settings={settings} apply={apply} />}
        <Providers />
      </div>
      <div className="settings-group" hidden={section !== "data"}>
        <Data />
        <Activity />
      </div>
    </div>
  );
}
