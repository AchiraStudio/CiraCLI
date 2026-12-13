const PROVIDERS: Record<string, [full: string, short: string]> = {
  agy: ["Antigravity CLI", "agy"],
  claude_code: ["Claude Code", "Claude"],
  gemini_cli: ["Gemini CLI", "Gemini"],
  codex: ["Codex CLI", "Codex"],
  opencode: ["OpenCode", "OpenCode"],
};

export const providerLabel = (id: string) => PROVIDERS[id]?.[0] ?? id;
export const shortProvider = (id: string) => PROVIDERS[id]?.[1] ?? id;
