import { create } from "zustand";
import { api, errorMessage, Project, ProjectPatch } from "./api";

interface State {
  projects: Project[];
  selectedId: string | null;
  error: string | null;
  load: () => Promise<void>;
  register: (path: string) => Promise<void>;
  select: (id: string) => Promise<void>;
  update: (id: string, patch: ProjectPatch) => Promise<void>;
  remove: (id: string) => Promise<void>;
  clearError: () => void;
}

export const useStore = create<State>((set, get) => {
  const guard = async (fn: () => Promise<void>) => {
    try {
      await fn();
    } catch (e) {
      set({ error: errorMessage(e) });
    }
  };
  return {
    projects: [],
    selectedId: null,
    error: null,
    clearError: () => set({ error: null }),
    load: () => guard(async () => set({ projects: await api.projectList() })),
    register: (path) =>
      guard(async () => {
        const p = await api.projectRegister(path);
        set({ selectedId: p.id, projects: await api.projectList() });
      }),
    select: (id) =>
      guard(async () => {
        set({ selectedId: id });
        await api.projectOpen(id);
        set({ projects: await api.projectList() });
      }),
    update: (id, patch) =>
      guard(async () => {
        await api.projectUpdate(id, patch);
        set({ projects: await api.projectList() });
      }),
    remove: (id) =>
      guard(async () => {
        await api.projectRemove(id);
        set({
          selectedId: get().selectedId === id ? null : get().selectedId,
          projects: await api.projectList(),
        });
      }),
  };
});
