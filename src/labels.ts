const PROVIDERS: Record<string, [full: string, short: string]> = {
  agy: ["Antigravity CLI", "agy"],
  claude_code: ["Claude Code", "Claude"],
  gemini_cli: ["Gemini CLI", "Gemini"],
  codex: ["Codex CLI", "Codex"],
  opencode: ["OpenCode", "OpenCode"],
};

/** Names of user-added API endpoints, filled in once providers are known. */
const apiNames = new Map<string, string>();
export const registerApiName = (id: string, name: string) => apiNames.set(id, name);

export const providerLabel = (id: string) => PROVIDERS[id]?.[0] ?? apiNames.get(id) ?? id;
export const shortProvider = (id: string) => PROVIDERS[id]?.[1] ?? apiNames.get(id) ?? id;

/**
 * What a mode really does for each agent. The modes are CiraCLI's policy, and
 * each CLI can only honour them as far as its own permission system goes.
 */
export function modePolicy(provider: string, mode: "chat" | "plan" | "auto") {
  if (provider.startsWith("api:")) return "Chat only: API models cannot read or change files.";
  if (provider.startsWith("cli:")) return "Custom CLI: its own settings decide what it may do, whichever mode is chosen.";
  const table: Record<string, [edit: string, plan: string, auto: string]> = {
    claude_code: [
      "Claude edits files without asking. Your enabled MCP servers are allowed; other commands need Claude's own allow rules.",
      "Claude's plan mode: reads and proposes, changes nothing.",
      "Claude's auto mode: it judges which commands are safe to run.",
    ],
    agy: [
      "agy accepts edits. Your enabled MCP servers are allowed; other commands are refused.",
      "agy's plan mode: proposes a plan first.",
      "agy's auto mode: all commands and MCP tools are allowed.",
    ],
    gemini_cli: ["Gemini auto-approves edits.", "Gemini's plan approval mode.", "Same as Accept Edits: Gemini auto-approves edits."],
    codex: ["Codex may write inside the workspace sandbox.", "Codex read-only sandbox.", "Same as Accept Edits: workspace-write sandbox."],
    opencode: ["OpenCode's default agent and your own permission settings.", "OpenCode's plan agent.", "Same as Accept Edits for OpenCode."],
  };
  const row = table[provider];
  return row ? row[mode === "chat" ? 0 : mode === "plan" ? 1 : 2] : "";
}

export const formatContext = (tokens: number) =>
  tokens >= 1_000_000 ? `${Math.round(tokens / 1_000_000)}M` : `${Math.round(tokens / 1_000)}k`;
