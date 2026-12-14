import { isRemote } from "../remote-bridge";
import { useEffect, useState } from "react";
import {
  BookOpen,
  FolderGit2,
  FolderPlus,
  FolderTree,
  GitCompare,
  Globe,
  ListChecks,
  MessageSquare,
  PanelLeft,
  PanelRight,
  Plug,
  Plus,
  Search,
  Settings,
  SlidersHorizontal,
  Sparkles,
  SunMoon,
  TerminalSquare,
} from "lucide-react";
import { PaletteMode, useStore, usePick } from "../store";
import { shortProvider } from "../labels";
import Modal from "./Modal";

interface Command {
  id: string;
  group: string;
  label: string;
  hint?: string;
  Icon: typeof Search;
  run: () => void;
}

function useCommands(mode: PaletteMode): Command[] {
  const s = useStore();

  const workspaces: Command[] = [
    {
      id: "ws:general",
      group: "Switch workspace",
      label: "General chat",
      hint: "no folder",
      Icon: MessageSquare,
      run: () => s.selectProject(null),
    },
    ...s.projects.map((p) => ({
      id: `ws:${p.id}`,
      group: "Switch workspace",
      label: p.name,
      hint: p.root,
      Icon: FolderGit2,
      run: () => s.selectProject(p.id),
    })),
    { id: "open", group: "Switch workspace", label: "Open a folder as a project", Icon: FolderPlus, run: s.openFolder },
  ];
  if (mode === "workspace") return workspaces;

  const actions: Command[] = [
    { id: "new", group: "Actions", label: "New chat", hint: "Ctrl+N", Icon: Plus, run: s.newChat },
    { id: "model", group: "Actions", label: "Choose agent and model", hint: "Ctrl+M", Icon: SlidersHorizontal, run: () => s.setModelModalOpen(true) },
    ...(isRemote ? [] : [{ id: "rc", group: "Actions" as const, label: "Remote Control", hint: "/rc", Icon: Globe, run: () => s.setRemoteModalOpen(true) }]),
    { id: "v:chat", group: "Actions", label: "Go to Chat", Icon: MessageSquare, run: () => s.setCenterView("chat") },
    { id: "v:review", group: "Actions", label: "Open Change Review", Icon: GitCompare, run: () => s.openChangeReview(null) },
    { id: "v:intel", group: "Actions", label: "Open Project Intelligence", Icon: BookOpen, run: () => s.openProjectIntelligence() },
    { id: "v:files", group: "Actions", label: "Go to Files", Icon: FolderTree, run: () => { s.setFilesTab("files"); s.setCenterView("files"); } },
    { id: "v:term", group: "Actions", label: "Go to Terminal", Icon: TerminalSquare, run: () => s.setCenterView("terminal") },
    { id: "v:mcp", group: "Actions", label: "Go to MCP Hub", Icon: Plug, run: () => s.setCenterView("mcp") },
    { id: "v:skills", group: "Actions", label: "Go to Skills Library", Icon: Sparkles, run: () => s.setCenterView("skills") },
    { id: "v:search", group: "Actions", label: "Search files and chats", Icon: Search, run: () => { s.setFilesTab("search"); s.setCenterView("files"); } },
    { id: "v:checks", group: "Actions", label: "Build and test", Icon: TerminalSquare, run: () => { s.setFilesTab("checks"); s.setCenterView("files"); } },
    { id: "v:tasks", group: "Actions", label: "Go to Task board", Icon: ListChecks, run: () => s.setCenterView("tasks") },
    { id: "v:settings", group: "Actions", label: "Settings", hint: "Ctrl+,", Icon: Settings, run: () => s.setCenterView("settings") },
    { id: "theme", group: "Actions", label: s.theme === "light" ? "Switch to dark mode" : "Switch to light mode", Icon: SunMoon, run: s.toggleTheme },
    { id: "left", group: "Actions", label: s.leftOpen ? "Hide sidebar" : "Show sidebar", hint: "Ctrl+B", Icon: PanelLeft, run: s.toggleLeft },
    { id: "right", group: "Actions", label: s.rightOpen ? "Hide inspector" : "Show inspector", Icon: PanelRight, run: s.toggleRight },
  ];

  const chats: Command[] = s.conversations.map((c) => ({
    id: `chat:${c.id}`,
    group: "Chats in this workspace",
    label: c.title,
    hint: c.archived ? "archived" : shortProvider(c.provider),
    Icon: MessageSquare,
    run: () => s.selectConversation(c.id),
  }));

  return [...actions, ...chats, ...workspaces];
}

function Body({ mode }: { mode: PaletteMode }) {
  const setPalette = useStore((s) => s.setPalette);
  const commands = useCommands(mode);
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);

  const q = query.trim().toLowerCase();
  const found = commands.filter((c) => !q || `${c.label} ${c.hint ?? ""}`.toLowerCase().includes(q));
  const active = found[Math.min(index, found.length - 1)];

  useEffect(() => setIndex(0), [query]);
  useEffect(() => {
    if (active) document.getElementById(`cmd-${active.id}`)?.scrollIntoView({ block: "nearest" });
  }, [active?.id]);

  const run = (c: Command) => {
    setPalette(null);
    // Let the dialog hand focus back before the command moves it elsewhere.
    setTimeout(c.run, 0);
  };

  return (
    <>
      <div className="palette-search">
        <Search size={16} aria-hidden="true" />
        <input
          data-autofocus
          autoFocus
          role="combobox"
          aria-expanded="true"
          aria-controls="palette-list"
          aria-activedescendant={active ? `cmd-${active.id}` : undefined}
          aria-label={mode === "workspace" ? "Find a workspace" : "Find a chat, workspace or action"}
          placeholder={mode === "workspace" ? "Switch to which workspace?" : "Find a chat, workspace or action"}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown" || e.key === "ArrowUp") {
              e.preventDefault();
              const step = e.key === "ArrowDown" ? 1 : -1;
              const n = Math.max(found.length, 1);
              setIndex((i) => (Math.min(i, n - 1) + step + n) % n);
            } else if (e.key === "Enter" && active) {
              e.preventDefault();
              run(active);
            }
          }}
        />
        <kbd>Esc</kbd>
      </div>
      <div className="palette-list" id="palette-list" role="listbox" aria-label="Results">
        {found.length === 0 && <div className="empty-state">Nothing matches "{query}".</div>}
        {found.map((c, i) => (
          <div key={c.id} role="presentation">
            {found[i - 1]?.group !== c.group && <div className="popover-label">{c.group}</div>}
            <button
              type="button"
              id={`cmd-${c.id}`}
              role="option"
              tabIndex={-1}
              aria-selected={c === active}
              className="palette-item"
              onMouseMove={() => setIndex(i)}
              onClick={() => run(c)}
            >
              <c.Icon size={15} aria-hidden="true" />
              <span className="palette-label">{c.label}</span>
              {c.hint && <span className="palette-hint">{c.hint}</span>}
            </button>
          </div>
        ))}
      </div>
    </>
  );
}

export default function CommandPalette() {
  const { palette, setPalette } = usePick("palette", "setPalette");
  return (
    <Modal open={palette !== null} onClose={() => setPalette(null)} className="palette" label="Command palette" top>
      {palette && <Body mode={palette} />}
    </Modal>
  );
}
