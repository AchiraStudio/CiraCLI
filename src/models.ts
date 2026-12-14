import type { ModelOption, ProviderStatus } from "./api";

const EFFORT_ORDER = ["minimal", "low", "medium", "default", "high", "xhigh", "deep", "max"];
const KEY = "ciracli.models";

export interface ModelGroup {
  name: string;
  /** One entry per effort level, lowest first. */
  variants: ModelOption[];
}

const baseName = (label: string) => label.replace(/\s*\([^)]*\)\s*$/, "").trim();

function effortRank(effort: string | null) {
  const i = EFFORT_ORDER.indexOf((effort ?? "").toLowerCase());
  return i === -1 ? 99 : i;
}

/** Group "Model (Effort)" variants into one entry per base model. */
export function groupModels(models: ModelOption[]): ModelGroup[] {
  const byName = new Map<string, ModelOption[]>();
  for (const m of models) {
    const name = baseName(m.label);
    byName.set(name, [...(byName.get(name) ?? []), m]);
  }
  return Array.from(byName, ([name, variants]) => ({
    name,
    variants: variants.sort((a, b) => effortRank(a.effort) - effortRank(b.effort)),
  }));
}

/** The variant to use when a model is chosen: the current effort if it has it. */
export function variantFor(group: ModelGroup, effort: string | null | undefined): ModelOption {
  return (
    (effort ? group.variants.find((v) => v.effort === effort) : undefined) ??
    group.variants.find((v) => /high|default/i.test(v.effort ?? "")) ??
    group.variants[0]
  );
}

interface Choices {
  provider: string;
  models: Record<string, string>;
}

export function savedChoices(): Choices {
  try {
    const saved = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    return { provider: saved.provider ?? "", models: saved.models ?? {} };
  } catch {
    return { provider: "", models: {} };
  }
}

/** Remember the model for this agent, and the agent as the one last used. */
export function saveChoice(provider: string, model: string) {
  const choices = savedChoices();
  choices.provider = provider;
  choices.models[provider] = model;
  try {
    localStorage.setItem(KEY, JSON.stringify(choices));
  } catch {}
}

/** The remembered model for an agent, as long as the agent still offers it. */
export function modelFor(provider: ProviderStatus): string {
  const saved = savedChoices().models[provider.id];
  return provider.models.some((m) => m.id === saved) ? saved : provider.defaultModel || (provider.models[0]?.id ?? "");
}
