/**
 * Runs board tasks: plan, approve, start when dependencies are accepted, review.
 * Nothing is merged or accepted without the user saying so.
 */
import { api, errorMessage } from "./api";
import { BoardTask, BoardTaskInput, tools } from "./tools-api";
import { ChatMode, useStore } from "./store";

const listeners = new Set<() => void>();

/** Called whenever the board changes, so the view can reload. */
export function onBoardChange(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

const changed = () => listeners.forEach((listener) => listener());

const fail = (error: unknown) => useStore.getState().showError(errorMessage(error));

function promptFor(task: BoardTask) {
  return [
    task.title,
    task.description,
    task.acceptance ? `It counts as done when:\n${task.acceptance}` : "",
    task.role === "implement" ? "Verify your work and say what you checked." : "",
  ]
    .filter(Boolean)
    .join("\n\n");
}

async function newChat(projectId: string, title: string, role: string, isolated: boolean, includeUncommitted: boolean) {
  const { activeProvider, activeModel } = useStore.getState();
  const conversation = await api.taskCreate({
    projectId,
    title,
    role,
    isolated,
    provider: activeProvider,
    model: activeModel,
    includeUncommitted,
  });
  useStore.setState({ conversations: await api.conversationList(projectId) });
  return conversation;
}

/** How the chat's latest run ended. */
async function runStatus(projectId: string, conversationId: string) {
  const runs = await api.agentRunList(projectId, 100);
  return runs.find((run) => run.conversationId === conversationId)?.status ?? "failed";
}

/** Research only reads. The other roles may write, whatever mode the open chat is in. */
function modeFor(role: string): ChatMode {
  if (role === "research" || role === "plan") return "plan";
  return useStore.getState().chatMode === "auto" ? "auto" : "chat";
}

/** The chat keeps the agent it was started with. */
function as(conversationId: string, role: string) {
  const conversation = useStore.getState().conversations.find((c) => c.id === conversationId);
  return { conversationId, provider: conversation?.provider, model: conversation?.model, mode: modeFor(role) };
}

async function run(task: BoardTask, conversationId: string, prompt: string) {
  await tools.taskSetState(task.id, "running", conversationId);
  changed();
  const result = await useStore.getState().sendPrompt(prompt, [], as(conversationId, task.role));
  const completed = result.ok && (await runStatus(task.projectId, conversationId)) === "completed";
  await tools.taskSetState(task.id, completed ? "review" : "failed");
  changed();
}

export async function startTask(task: BoardTask) {
  try {
    const conversation = await newChat(
      task.projectId,
      task.title,
      task.role,
      task.isolated && task.role === "implement",
      // Work accepted earlier is still uncommitted, and this task builds on it.
      task.dependsOn.length > 0,
    );
    await run(task, conversation.id, promptFor(task));
  } catch (error) {
    await tools.taskSetState(task.id, "failed").catch(() => {});
    changed();
    fail(error);
  }
}

/** Starts every approved task whose dependencies have been accepted. */
export async function startReady(projectId: string) {
  const tasks = await tools.taskList(projectId);
  const accepted = new Set(tasks.filter((t) => t.state === "accepted").map((t) => t.id));
  for (const task of tasks) {
    if (task.state === "ready" && task.dependsOn.every((id) => accepted.has(id))) {
      // Claimed at once, so a second call cannot start it again.
      await tools.taskSetState(task.id, "running");
      void startTask(task);
    }
  }
  changed();
}

export async function approve(projectId: string, ids: string[]) {
  try {
    for (const id of ids) await tools.taskSetState(id, "ready");
    await startReady(projectId);
  } catch (error) {
    fail(error);
  }
}

/** Takes the work: brings an isolated workspace into the project, then unblocks what waited. */
export async function accept(task: BoardTask) {
  try {
    const conversation = useStore.getState().conversations.find((c) => c.id === task.conversationId);
    if (conversation?.workdir) {
      const diff = await api.taskDiff(conversation.id);
      if (diff.files.length > 0) await api.taskApply(conversation.id);
    }
    await tools.taskSetState(task.id, "accepted");
    await useStore.getState().refreshGitStatus();
    changed();
    await startReady(task.projectId);
  } catch (error) {
    fail(error);
  }
}

export async function requestChanges(task: BoardTask, feedback: string) {
  if (!task.conversationId || !feedback.trim()) return;
  try {
    await run(task, task.conversationId, `Please revise your work:\n\n${feedback.trim()}`);
  } catch (error) {
    fail(error);
  }
}

export async function reject(task: BoardTask) {
  try {
    const conversation = useStore.getState().conversations.find((c) => c.id === task.conversationId);
    if (conversation?.workdir) await api.taskDiscard(conversation.id);
    await tools.taskSetState(task.id, "rejected");
    useStore.setState({ conversations: await api.conversationList(task.projectId) });
    changed();
  } catch (error) {
    fail(error);
  }
}

/** A second agent reads the work in its workspace and reports problems. */
export async function reviewByAgent(task: BoardTask) {
  if (!task.conversationId) return;
  try {
    const { activeProvider, activeModel, sendPrompt, selectConversation, setCenterView } = useStore.getState();
    const reviewer = await tools.taskReview(task.conversationId, activeProvider, activeModel);
    useStore.setState({ conversations: await api.conversationList(task.projectId) });
    await selectConversation(reviewer.id);
    setCenterView("chat");
    void sendPrompt(
      [
        `Review the changes made for this task: ${task.title}`,
        task.description,
        task.acceptance ? `Check each of these:\n${task.acceptance}` : "",
        "Compare the working tree with the last commit, run the tests if there are any, and report concrete problems.",
      ]
        .filter(Boolean)
        .join("\n\n"),
      [],
      as(reviewer.id, "review"),
    );
  } catch (error) {
    fail(error);
  }
}

interface Planned {
  title?: unknown;
  description?: unknown;
  acceptance?: unknown;
  role?: unknown;
  priority?: unknown;
  dependsOn?: unknown;
}

/** The last ```json block of a reply, as a list of tasks. */
export function parsePlan(reply: string): Planned[] {
  const blocks = [...reply.matchAll(/```(?:json)?\s*\n([\s\S]*?)```/g)];
  for (const block of blocks.reverse()) {
    try {
      const value = JSON.parse(block[1]);
      const list = Array.isArray(value) ? value : value?.tasks;
      if (Array.isArray(list)) return list;
    } catch {
      // Not this block.
    }
  }
  return [];
}

async function savePlan(projectId: string, plan: Planned[]) {
  const ids: string[] = [];
  for (const item of plan) {
    const text = (value: unknown) => (typeof value === "string" ? value : "");
    const role = text(item.role);
    const input: BoardTaskInput = {
      projectId,
      title: text(item.title) || `Task ${ids.length + 1}`,
      description: text(item.description),
      acceptance: Array.isArray(item.acceptance) ? item.acceptance.join("\n") : text(item.acceptance),
      role: ["implement", "research", "review"].includes(role) ? role : "implement",
      priority: Number(item.priority) || 2,
      // Only earlier tasks can be waited for, which also rules out loops.
      dependsOn: (Array.isArray(item.dependsOn) ? item.dependsOn : [])
        .map((index) => ids[Number(index)])
        .filter(Boolean),
      isolated: true,
    };
    ids.push((await tools.taskSave(input)).id);
  }
  return ids.length;
}

/** Asks a planner for a breakdown. The tasks arrive as drafts for the user to check. */
export async function plan(projectId: string, goal: string) {
  try {
    const title = `Plan: ${goal.replace(/\s+/g, " ").slice(0, 46)}`;
    const conversation = await newChat(projectId, title, "plan", false, false);
    const result = await useStore.getState().sendPrompt(goal, [], as(conversation.id, "plan"));
    const count = result.reply ? await savePlan(projectId, parsePlan(result.reply)) : 0;
    changed();
    useStore.setState(
      count > 0
        ? { notice: `The planner proposed ${count} ${count === 1 ? "task" : "tasks"}. Check them, then approve.` }
        : { error: "The planner did not return a task list. Its reply is in the planning chat." },
    );
  } catch (error) {
    fail(error);
  }
}
