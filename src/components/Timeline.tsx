/** A reply as it happened: text, with runs of tool calls folded into one line each. */
import { memo, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  Bot,
  Brain,
  ChevronRight,
  Code2,
  FileSearch,
  FileText,
  Globe,
  LoaderCircle,
  Terminal,
  Wrench,
} from "lucide-react";
import type { Attachment, Part, Step } from "../api";
import AttachmentStrip from "./AttachmentStrip";
import Markdown from "./Markdown";

type Group = { type: "text"; key: string; text: string } | { type: "steps"; key: string; steps: Step[] };

function groupParts(parts: Part[]): Group[] {
  const groups: Group[] = [];
  parts.forEach((part, i) => {
    const last = groups[groups.length - 1];
    if (part.type === "text") {
      if (part.text.trim()) groups.push({ type: "text", key: `t${i}`, text: part.text });
    } else if (last?.type === "steps" && !last.steps[last.steps.length - 1].images?.length) {
      // A step with files ends its group, so they appear right under it.
      last.steps.push(part);
    } else {
      groups.push({ type: "steps", key: part.id, steps: [part] });
    }
  });
  return groups;
}

const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

/** The files no step produced and the reply does not embed: these follow the whole reply. */
export function unplacedFiles(parts: Part[], attachments: Attachment[], text: string) {
  const placed = new Set(parts.flatMap((p) => (p.type === "step" ? (p.images ?? []) : [])));
  const embedded = new Set(
    [...text.matchAll(/!\[[^\]]*\]\(<?([^)>]+)>?\)/g)].map((m) => fileName(m[1].trim()).toLowerCase()),
  );
  return attachments.filter((a) => !placed.has(a.name) && !embedded.has(a.name.toLowerCase()));
}

function files(steps: Step[]) {
  const names = [...new Set(steps.map((s) => fileName(s.path) || s.title))];
  if (names.length === 1) return names[0];
  if (names.length === 2) return `${names[0]} and ${names[1]}`;
  return `${names.length} files`;
}

const PHRASES: Record<string, (steps: Step[]) => string> = {
  create: (s) => `created ${files(s)}`,
  edit: (s) => `edited ${files(s)}`,
  read: (s) => `read ${files(s)}`,
  command: (s) => (s.length === 1 ? "ran a command" : `ran ${s.length} commands`),
  search: (s) => (s.length === 1 ? "searched the code" : `ran ${s.length} searches`),
  web: (s) => (s.length === 1 ? "searched the web" : `searched the web ${s.length} times`),
  agent: (s) => (s.length === 1 ? "ran a subagent" : `ran ${s.length} subagents`),
  other: (s) => (s.length === 1 ? `used ${s[0].tool}` : `used ${s.length} tools`),
};

function summarize(steps: Step[]) {
  const acted = steps.filter((s) => s.kind !== "thinking");
  if (acted.length === 0) return "Thought it through";
  // One call usually says best for itself what it did.
  if (acted.length === 1) {
    const only = acted[0];
    if (only.kind === "create") return `Created ${fileName(only.path) || only.title}`;
    if (only.kind === "edit") return `Edited ${fileName(only.path) || only.title}`;
    if (only.kind === "read") return `Read ${fileName(only.path) || only.title}`;
    if (only.kind === "command" && only.title === only.detail.split("\n")[0]) return "Ran a command";
    return only.title;
  }
  const byKind = new Map<string, Step[]>();
  for (const step of acted) {
    const kind = PHRASES[step.kind] ? step.kind : "other";
    byKind.set(kind, [...(byKind.get(kind) ?? []), step]);
  }
  const text = [...byKind].map(([kind, list]) => PHRASES[kind](list)).join(", ");
  return text.charAt(0).toUpperCase() + text.slice(1);
}

function Counts({ added, removed }: { added: number; removed: number }) {
  return (
    <>
      {added > 0 && <span className="count-add">+{added}</span>}
      {removed > 0 && <span className="count-del">−{removed}</span>}
    </>
  );
}

const ICONS: Record<string, typeof Code2> = {
  command: Terminal,
  read: FileText,
  edit: Code2,
  create: Code2,
  search: FileSearch,
  web: Globe,
  agent: Bot,
  thinking: Brain,
};

function StepRow({ step, live }: { step: Step; live: boolean }) {
  const [open, setOpen] = useState(false);
  const Icon = ICONS[step.kind] ?? Wrench;
  const running = live && !step.done;
  const body = [step.detail, step.output].filter(Boolean).join("\n\n");
  const expandable = body.trim().length > 0 && body !== step.title;
  return (
    <li className={step.failed ? "step-row failed" : "step-row"}>
      <button
        type="button"
        className="step-row-head"
        disabled={!expandable}
        aria-expanded={expandable ? open : undefined}
        onClick={() => setOpen((v) => !v)}
      >
        {running ? (
          <LoaderCircle size={13} aria-hidden="true" className="spin" />
        ) : (
          <Icon size={13} aria-hidden="true" />
        )}
        <span className="step-title">{step.title}</span>
        {step.failed && <span className="step-failed">failed</span>}
        <Counts added={step.added} removed={step.removed} />
      </button>
      {open && expandable && <pre className="step-detail">{body}</pre>}
    </li>
  );
}

function StepGroup({
  steps,
  live,
  attachments,
  onViewChanges,
}: {
  steps: Step[];
  live: boolean;
  attachments: Attachment[];
  onViewChanges?: () => void;
}) {
  const [open, setOpen] = useState(false);
  const running = live ? steps.filter((s) => !s.done).length : 0;
  const added = steps.reduce((n, s) => n + s.added, 0);
  const removed = steps.reduce((n, s) => n + s.removed, 0);
  const changed = steps.some((s) => s.kind === "edit" || s.kind === "create");
  const names = new Set(steps.flatMap((s) => s.images ?? []));
  const produced = attachments.filter((a) => names.has(a.name));
  const summary = summarize(steps);
  return (
    <div className={open ? "step-group open" : "step-group"}>
      <div className="step-line">
        <button type="button" className="step-summary" aria-expanded={open} onClick={() => setOpen((v) => !v)}>
          {running > 0 && <LoaderCircle size={13} aria-hidden="true" className="spin" />}
          <span className="step-summary-text">
            {summary}
            {running > 0 && steps.length > 1 ? `, ${running} still running` : ""}
          </span>
          {!open && <Counts added={added} removed={removed} />}
          <ChevronRight size={13} aria-hidden="true" className="step-chev" />
        </button>
      </div>
      <AnimatePresence initial={false}>
        {open && (
          <motion.div
            className="step-card"
            initial={{ opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: "auto" }}
            exit={{ opacity: 0, height: 0 }}
            transition={{ duration: 0.16 }}
          >
            <ul>
              {steps.map((s) => (
                <StepRow key={s.id} step={s} live={live} />
              ))}
            </ul>
            {changed && onViewChanges && (
              <button type="button" className="step-changes" onClick={onViewChanges}>
                View changes <Counts added={added} removed={removed} />
              </button>
            )}
          </motion.div>
        )}
      </AnimatePresence>
      <AttachmentStrip attachments={produced} gallery />
    </div>
  );
}

export default memo(function Timeline({
  parts,
  live = false,
  attachments,
  onViewChanges,
}: {
  parts: Part[];
  live?: boolean;
  attachments: Attachment[];
  onViewChanges?: () => void;
}) {
  return (
    <>
      {groupParts(parts).map((group) =>
        group.type === "text" ? (
          <div key={group.key} className="msg-body">
            <Markdown text={group.text} attachments={attachments} />
          </div>
        ) : (
          <StepGroup
            key={group.key}
            steps={group.steps}
            live={live}
            attachments={attachments}
            onViewChanges={onViewChanges}
          />
        ),
      )}
    </>
  );
});
