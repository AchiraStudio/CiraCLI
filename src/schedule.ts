/** Messages to be sent at a chosen time, while CiraCLI is open. */
import type { Attachment } from "./api";
import type { ChatMode } from "./store";

export interface ScheduledMessage {
  id: string;
  conversationId: string;
  /** The chat's name when scheduled, to tell chats apart in the list. */
  chat: string;
  prompt: string;
  attachments: Attachment[];
  provider: string;
  model: string;
  mode: ChatMode;
  at: number;
  /** Its time passed without it being sent; it now waits for the user. */
  missed?: boolean;
}

const KEY = "ciracli.scheduled";
/** Later than this, after the app was closed or the computer asleep, is too late to send unasked. */
const LATE = 5 * 60_000;

export function readScheduled(): ScheduledMessage[] {
  try {
    const saved = JSON.parse(localStorage.getItem(KEY) ?? "[]");
    return Array.isArray(saved) ? saved : [];
  } catch {
    return [];
  }
}

export function saveScheduled(list: ScheduledMessage[]) {
  try {
    localStorage.setItem(KEY, JSON.stringify(list));
  } catch {}
}

/**
 * What to do at `now`, given when the clock was last looked at (0 on opening).
 * A message held back only because its chat is busy stays due, however long.
 */
export function checkSchedule(list: ScheduledMessage[], now: number, last: number, busy: (chat: string) => boolean) {
  const missed = new Set<string>();
  const due: ScheduledMessage[] = [];
  const taken = new Set<string>();
  for (const m of [...list].sort((a, b) => a.at - b.at)) {
    if (m.missed || m.at > now) continue;
    if (now - last > LATE && m.at > last && now - m.at > LATE) {
      missed.add(m.id);
    } else if (!busy(m.conversationId) && !taken.has(m.conversationId)) {
      taken.add(m.conversationId);
      due.push(m);
    }
  }
  return { missed, due };
}

/** The value a `datetime-local` field takes, in local time. */
export function toField(at: number) {
  const d = new Date(at);
  return new Date(at - d.getTimezoneOffset() * 60_000).toISOString().slice(0, 16);
}

export function whenText(at: number) {
  const d = new Date(at);
  const time = d.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
  const days = Math.round((new Date(at).setHours(0, 0, 0, 0) - new Date().setHours(0, 0, 0, 0)) / 86_400_000);
  if (days === 0) return `Today ${time}`;
  if (days === 1) return `Tomorrow ${time}`;
  return `${d.toLocaleDateString([], { weekday: "short", day: "numeric", month: "short" })}, ${time}`;
}
