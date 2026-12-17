import type { Usage } from "./api";

export function fmtTokens(n: number) {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}k`;
  return String(n);
}

export const USAGE_LABELS: Record<Usage["source"], string> = {
  reported: "live",
  estimated: "estimated",
  final: "final",
};

/** "12.4k in (10.1k cached), 830 out". An estimate is marked, and an unknown input left out. */
export function usageText(u: Usage) {
  const about = u.source === "estimated" ? "about " : "";
  const parts = [];
  if (u.input > 0) parts.push(`${fmtTokens(u.input)} in${u.cached > 0 ? ` (${fmtTokens(u.cached)} cached)` : ""}`);
  parts.push(`${fmtTokens(u.output)} out`);
  if (u.reasoning > 0) parts.push(`${fmtTokens(u.reasoning)} reasoning`);
  if (u.costUsd != null) parts.push(`$${u.costUsd.toFixed(3)}`);
  return about + parts.join(", ");
}
