/**
 * Silent updates: check on launch and every few hours, download in the
 * background, then ask once before restarting into the new version.
 */
import { create } from "zustand";
import { getVersion } from "@tauri-apps/api/app";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";

const AUTO_KEY = "ciracli.autoUpdate";
const EVERY = 4 * 60 * 60 * 1000;

type Status = "idle" | "checking" | "current" | "available" | "downloading" | "ready" | "installing" | "error";

interface UpdaterState {
  status: Status;
  version: string;
  nextVersion: string;
  notes: string;
  progress: number;
  error: string;
  open: boolean;
  auto: boolean;
  setAuto: (auto: boolean) => void;
  setOpen: (open: boolean) => void;
  /** `manual` shows errors and "up to date"; background checks stay quiet. */
  check: (manual?: boolean) => Promise<void>;
  download: () => Promise<void>;
  install: () => Promise<void>;
  start: () => () => void;
}

let pending: Update | null = null;

function readAuto() {
  try {
    return localStorage.getItem(AUTO_KEY) !== "0";
  } catch {
    return true;
  }
}

export const useUpdater = create<UpdaterState>((set, get) => ({
  status: "idle",
  version: "",
  nextVersion: "",
  notes: "",
  progress: 0,
  error: "",
  open: false,
  auto: readAuto(),

  setAuto: (auto) => {
    try {
      localStorage.setItem(AUTO_KEY, auto ? "1" : "0");
    } catch {}
    set({ auto });
  },
  setOpen: (open) => set({ open }),

  check: async (manual = false) => {
    if (["checking", "downloading", "installing"].includes(get().status)) return;
    if (get().status === "ready") {
      set({ open: true });
      return;
    }
    set({ status: "checking", error: "" });
    try {
      pending = await check();
      if (!pending) {
        set({ status: manual ? "current" : "idle" });
        return;
      }
      set({ status: "available", nextVersion: pending.version, notes: pending.body ?? "" });
      if (get().auto) await get().download();
      else set({ open: true });
    } catch (e) {
      // Offline, or no release published yet: only worth saying when asked.
      set(manual ? { status: "error", error: String(e) } : { status: "idle" });
    }
  },

  download: async () => {
    if (!pending) return;
    set({ status: "downloading", progress: 0 });
    let total = 0;
    let received = 0;
    try {
      await pending.download((event) => {
        if (event.event === "Started") total = event.data.contentLength ?? 0;
        if (event.event === "Progress") {
          received += event.data.chunkLength;
          if (total) set({ progress: Math.min(100, Math.round((received / total) * 100)) });
        }
      });
      set({ status: "ready", open: true });
    } catch (e) {
      set({ status: "error", error: String(e) });
    }
  },

  install: async () => {
    if (!pending) return;
    set({ status: "installing" });
    try {
      // On Windows the installer closes the app and reopens it itself.
      await pending.install();
      await relaunch();
    } catch (e) {
      set({ status: "error", error: String(e), open: true });
    }
  },

  start: () => {
    getVersion().then((version) => set({ version }), () => {});
    // A development build has nothing to update to.
    if (import.meta.env.DEV) return () => {};
    const first = window.setTimeout(() => void get().check(), 4000);
    const repeat = window.setInterval(() => void get().check(), EVERY);
    return () => {
      window.clearTimeout(first);
      window.clearInterval(repeat);
    };
  },
}));
