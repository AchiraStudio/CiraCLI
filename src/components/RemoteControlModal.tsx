import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  Check,
  Copy,
  Download,
  ExternalLink,
  Globe,
  Laptop,
  Loader2,
  Power,
  RefreshCw,
  ShieldCheck,
  Wifi,
  X,
} from "lucide-react";
import { api, errorMessage, RemoteStatus } from "../api";
import { usePick } from "../store";
import Modal from "./Modal";

function CopyUrlRow({
  label,
  url,
  hint,
}: {
  label: string;
  url: string;
  hint?: string;
}) {
  const [copied, setCopied] = useState(false);

  function copy() {
    void navigator.clipboard.writeText(url).then(() => {
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    });
  }

  return (
    <div className="rc-url-card">
      <div className="rc-url-head">
        <span className="rc-url-label">{label}</span>
        {hint && <span className="rc-url-hint">{hint}</span>}
      </div>
      <div className="rc-url-row">
        <input
          type="text"
          readOnly
          value={url}
          onClick={(e) => e.currentTarget.select()}
          aria-label={label}
        />
        <button type="button" className="chip-btn" onClick={copy} title="Copy link">
          {copied ? <Check size={13} aria-hidden="true" /> : <Copy size={13} aria-hidden="true" />}
          <span>{copied ? "Copied" : "Copy"}</span>
        </button>
        <button
          type="button"
          className="chip-btn"
          onClick={() => void openUrl(url)}
          title="Open in browser"
        >
          <ExternalLink size={13} aria-hidden="true" />
        </button>
      </div>
    </div>
  );
}

export default function RemoteControlModal() {
  const { remoteModalOpen, setRemoteModalOpen, remoteStatus, refreshRemoteStatus } = usePick(
    "remoteModalOpen",
    "setRemoteModalOpen",
    "remoteStatus",
    "refreshRemoteStatus",
  );

  const [useTunnel, setUseTunnel] = useState(true);
  const [allowLan, setAllowLan] = useState(false);
  const [busy, setBusy] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  // Opening only shows the state: a public link starts when asked for.
  useEffect(() => {
    if (!remoteModalOpen) return;
    setErr(null);
    void refreshRemoteStatus();
  }, [remoteModalOpen, refreshRemoteStatus]);

  useEffect(() => {
    if (!remoteStatus) return;
    setUseTunnel(remoteStatus.useTunnel);
    setAllowLan(remoteStatus.allowLan);
  }, [remoteStatus?.running]);

  const status: RemoteStatus | null = remoteStatus;
  const running = Boolean(status?.running);

  async function start() {
    setBusy(true);
    setErr(null);
    try {
      await api.remoteStart(useTunnel, allowLan);
      await refreshRemoteStatus();
    } catch (e) {
      setErr(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  async function stop() {
    setBusy(true);
    setErr(null);
    try {
      await api.remoteStop();
      await refreshRemoteStatus();
    } catch (e) {
      setErr(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  async function regenToken() {
    setBusy(true);
    setErr(null);
    try {
      await api.remoteRegenerateToken();
      await refreshRemoteStatus();
    } catch (e) {
      setErr(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  async function installCloudflared() {
    setInstalling(true);
    setErr(null);
    try {
      await api.remoteInstallCloudflared();
      await refreshRemoteStatus();
    } catch (e) {
      setErr(errorMessage(e));
    } finally {
      setInstalling(false);
    }
  }

  return (
    <Modal
      open={remoteModalOpen}
      onClose={() => setRemoteModalOpen(false)}
      className="rc-modal"
      labelledBy="rc-modal-title"
    >
      <div className="modal-head">
        <div className="modal-head-title">
          <Globe size={17} aria-hidden="true" />
          <h2 id="rc-modal-title">Remote Control</h2>
          {running && <span className="rc-live-pill">Live</span>}
        </div>
        <button
          type="button"
          className="icon-btn"
          onClick={() => setRemoteModalOpen(false)}
          aria-label="Close"
        >
          <X size={16} aria-hidden="true" />
        </button>
      </div>

      <div className="rc-body">
        <p className="rc-desc">
          Use CiraCLI from a phone or another browser. Anyone with the link can chat with your agents on this computer, so keep it private.
        </p>

        <div className="rc-options">
          <label className="rc-check">
            <input
              type="checkbox"
              checked={useTunnel}
              disabled={busy}
              onChange={(e) => {
                const next = e.target.checked;
                setUseTunnel(next);
                if (running) {
                  setBusy(true);
                  void api.remoteStart(next, allowLan)
                    .then(() => refreshRemoteStatus())
                    .catch((err) => setErr(errorMessage(err)))
                    .finally(() => setBusy(false));
                }
              }}
            />
            <div>
              <strong>Public web link (cloudflared)</strong>
              <span>Built-in encrypted HTTPS tunnel via Cloudflare Quick Tunnel — no account needed.</span>
            </div>
          </label>

          <label className="rc-check">
            <input
              type="checkbox"
              checked={allowLan}
              disabled={busy}
              onChange={(e) => {
                const next = e.target.checked;
                setAllowLan(next);
                if (running) {
                  setBusy(true);
                  void api.remoteStart(useTunnel, next)
                    .then(() => refreshRemoteStatus())
                    .catch((err) => setErr(errorMessage(err)))
                    .finally(() => setBusy(false));
                }
              }}
            />
            <div>
              <strong>Allow local Wi-Fi (LAN)</strong>
              <span>Also bind to your local network IP for direct access on the same Wi-Fi.</span>
            </div>
          </label>
        </div>

        {useTunnel && status && !status.cloudflaredInstalled && (
          <div className="rc-banner warn">
            <div className="rc-banner-text">
              <strong>cloudflared not found</strong>
              <span>Install Cloudflare Tunnel (~35 MB) into CiraCLI&apos;s app data folder to generate public links.</span>
            </div>
            <button
              type="button"
              className="btn-primary"
              disabled={installing}
              onClick={() => void installCloudflared()}
            >
              {installing ? (
                <>
                  <Loader2 size={14} className="spin" aria-hidden="true" />
                  <span>Installing...</span>
                </>
              ) : (
                <>
                  <Download size={14} aria-hidden="true" />
                  <span>Install cloudflared</span>
                </>
              )}
            </button>
          </div>
        )}

        {err && <div className="rc-banner error">{err}</div>}
        {status?.tunnelError && status.tunnelStatus === "error" && (
          <div className="rc-banner error">{status.tunnelError}</div>
        )}

        {running && status && (
          <div className="rc-links">
            {status.useTunnel && (
              status.publicUrl ? (
                <CopyUrlRow
                  label="Public Web Link (HTTPS)"
                  url={status.publicUrl}
                  hint="Works from anywhere. If a device cannot find it, press New token"
                />
              ) : status.tunnelStatus === "starting" || status.tunnelStatus === "publishing" ? (
                <div className="rc-tunnel-wait">
                  <Loader2 size={14} className="spin" aria-hidden="true" />
                  <span>
                    {status.tunnelStatus === "publishing"
                      ? "Waiting for the new link to go live, this can take a minute or two..."
                      : "Starting cloudflared tunnel..."}
                  </span>
                </div>
              ) : null
            )}

            {status.lanUrl && (
              <CopyUrlRow
                label="Local Network (LAN)"
                url={status.lanUrl}
                hint="Same Wi-Fi"
              />
            )}

            {status.localUrl && (
              <CopyUrlRow
                label="This Device (Localhost)"
                url={status.localUrl}
                hint={`Port ${status.port}`}
              />
            )}
          </div>
        )}

        <div className="rc-footer">
          <div className="rc-sec-note">
            <ShieldCheck size={13} aria-hidden="true" />
            <span>Protected by a 128-bit session token</span>
          </div>
          <div className="rc-actions">
            {running && (
              <button
                type="button"
                className="btn-ghost"
                disabled={busy}
                onClick={() => void regenToken()}
                title="Invalidate old links and generate a new token"
              >
                <RefreshCw size={13} aria-hidden="true" />
                <span>New token</span>
              </button>
            )}
            {running ? (
              <button
                type="button"
                className="btn-danger"
                disabled={busy}
                onClick={() => void stop()}
              >
                <Power size={13} aria-hidden="true" />
                <span>Stop</span>
              </button>
            ) : (
              <button
                type="button"
                className="btn-primary"
                disabled={busy}
                onClick={() => void start()}
              >
                {busy ? (
                  <Loader2 size={13} className="spin" aria-hidden="true" />
                ) : useTunnel ? (
                  <Globe size={13} aria-hidden="true" />
                ) : allowLan ? (
                  <Wifi size={13} aria-hidden="true" />
                ) : (
                  <Laptop size={13} aria-hidden="true" />
                )}
                <span>{busy ? "Starting..." : "Start Remote Control"}</span>
              </button>
            )}
          </div>
        </div>
      </div>
    </Modal>
  );
}
