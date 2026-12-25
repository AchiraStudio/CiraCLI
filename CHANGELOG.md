# Changelog

## 0.2.3 - 2026-12-26

### New

- **Skill folders.** Skills with subfolders such as `references/`, `scripts/` and examples are now copied into CiraCLI when imported, stay available even if the original folder moves, and travel with the skill to agents, CLI sync and folder exports.
- Expand any skill in the **Skills** view to browse its folder tree, view or edit supporting files, create new nested files, import files or subfolders, open the folder on disk, or **Re-sync Source** from the original location.

### Fixed

- Skills with more than 24 supporting files or folders deeper than two levels no longer had later folders (such as `references/` and `scripts/`) cut off when delivered to agents.
- Syncing skills to CLI folders and exporting a folder-structured skill now copy all supporting files alongside `SKILL.md`.

## 0.2.2 - 2026-12-25

### New

- **Send later.** The clock button beside the message box sends a message at the date and time you pick. Scheduled messages are listed above the box, where you can edit them, send them now or delete them.
- CiraCLI has to be open to send them. One whose time passes while it is closed or the computer is asleep is marked **Missed** and waits for you.

## 0.2.1 - 2026-12-25

### New

- Right-click a picture or file to **Copy image**, **Copy file**, **Copy path**, or open it.
- A reply's pictures sit in one row with arrows, and the full-size view moves through them with the arrows or your keyboard.
- Queued messages are saved when CiraCLI closes. They come back paused, so nothing is sent until you say so.

### Fixed

- Reloading the window hid a task that was still running. It now comes back with the reply so far and its Stop button.

## 0.2.0 - 2026-12-18

### Fixed

- A message to Claude Code could get an empty reply while the agent was cut off part way. This happened after an earlier reply left a command running in the background.
- A run that returns nothing now says so instead of showing a blank reply.

### Changed

- Claude Code now waits for long commands instead of running them in the background, where they were stopped when the reply ended. Replies that run long commands take longer, and a command that exceeds Claude's time limit fails.

## 0.1.5 - 2026-12-17

### Better

- Settings is split into Updates, Agents and Data, with one labelled row and switch per option.
- CiraCLI's own update is in Settings, with **Check now**, download progress and any error. It was on the Models page.
- CiraCLI looks for its own updates every hour instead of every four.
- Agent CLIs that are up to date no longer offer **Update**.

### Fixed

- Changing a setting in one card could undo a change made in another.

## 0.1.4 - 2026-12-17

### New

- **CiraCode.** A code editor built from Code - OSS with Open VSX extensions. CiraCLI installs it, keeps it up to date and can go back a version. Switch with **Chat / Code** in the title bar and the window becomes CiraCode, with the editor's menu and search in the same bar; CiraCLI reopens in the mode you left.
- **One bottom bar.** In Code it opens the Explorer, Search, Git, Run, Extensions, terminal and assistant, so the editor's sidebar has no tabs.
- **The assistant in the editor.** CiraCode's right sidebar is CiraCLI's chat, with your agents, models and conversations, in this project or any other. It can send the open file, selection and problems with your message, and you can leave any of them out.
- **Live usage.** Input, cached and output tokens update while a reply runs, marked live, estimated or final.
- **CLI updates.** CiraCLI checks the installed agents for new versions and updates them when none is running.

### Better

- Pictures made by a tool appear under the step that made them, in order, and stay there after a reload.
- Compaction keeps your first request and latest instructions word for word, and records the files changed, commands run and errors.
- The Running list stays in the sidebar, and git changes are grouped into updated, added and removed.
- MCP, Skills and Models are in the bottom dock only.
- The sidebar shows context, running commands, the code map and token use as cards with labelled figures.
- Menus use the app's own style, and the picked item can be read in dark mode.
- The Chat / Code switch and theme button sit beside the window buttons.
- Files dragged onto the chat are attached, and tabs and files can be dragged inside CiraCode.
- Antigravity replies record that reply's tokens instead of the whole session's.

## 0.1.3 - 2026-12-15

### New

- **Remote Control.** Type `/rc` to use CiraCLI from a phone or another browser, over your Wi-Fi or a public Cloudflare link. The browser shows the same app, and both sides stay in step. Terminals, folder picking and app setup stay on the computer.
- **Message queue.** Keep typing while an agent works; queued messages are sent in order.
- Right-click menu and themed dropdowns.

### Better

- **The context meter shows the real size.** It reports what Claude Code, Antigravity and API models say is in their window, out of the model's true limit, and moves while they work.
- **Chats keep their memory.** Claude Code and Antigravity now continue their own session, so files they read and commands they ran stay in context between messages.
- **All your skills are usable.** Every skill is listed by name and opened only when needed. Claude Code loads them as its own skills. Before, only the first couple of dozen were listed.
- MCP tools are loaded when used, and the meter no longer counts them as if they were all sent.
- **Fewer tokens.** A project chat sends the project's context once, then only your message and anything in that context that changed. A general chat sends only what you type.
- The title bar can be dragged again after a click on it.
- A new chat shows the 1M window instead of 200k.
- Math written in LaTeX is typeset in chats.
- Chats are named after the point of the first message, without the greeting, and naming uses no tokens.

## 0.1.2 - 2026-12-14

### New

- **Automatic updates.** CiraCLI checks for new versions, downloads them in the background and asks once before restarting.
- **Auto-compact.** Long chats are summarized as they near a size limit (400k tokens by default), for every agent and API model. Nothing is removed from the chat.
- **Code map.** A built-in map of each project: files, names, subsystems and links. It updates as files change and is shared with every run.
- **Agent tasks.** Research, implement and review tasks that run in the background, optionally in their own git worktree, with a diff to review before applying.
- **Task board.** Plan a goal, approve the tasks, run them in order of their dependencies, have a second agent review, then accept, revise or reject.
- **Context controls.** See what is sent, pin files, exclude paths, switch layers off and correct the summary.
- **Git tools.** Staging, branches, pull and push, full-text search, and your build and test commands.
- **Settings.** Run limits and time limits, refused permission rules, backup and restore, an activity log and custom CLIs.
- **API endpoints.** Use your own OpenAI-compatible or Anthropic key for chat. Keys are stored in Windows Credential Manager.
- **MCP health.** Check a server's connection, see its tools and log, and block individual tools in Claude Code runs.
- **Attachments.** Images, screen snips, links and files in; images the agent produces out.
- **Model picker.** A compact list of models, with effort levels behind the arrow on each.

### Better

- Replies use the full width of the panel, so wide tables stay readable.
- Chats read like a document: the reply as plain text, with tool steps folded into short lines you can open.
- Chats can be forked from any message. Runs can be queued, retried and stopped all at once.
- Terminals gained find, copy, paste and clear.
- MCP secrets are kept in Windows Credential Manager, and server resources are listed.
- Claude Code usage is read from the CLI itself, and every usage bar names its window and reset time.
- Long replies stay scrolled to the newest text and no longer redraw the whole chat.
- Skills installed for any project are found.
- Calmer, compact sidebars: one line per chat and project, sections closed until wanted, empty sections hidden.

### Fixed

- A run stopped or interrupted keeps the text that had already arrived.
- Claude Code replies no longer wait half a minute on MCP servers that cannot start, or on the CLI shutting down.
- Each agent remembers its chosen model across new chats and restarts.
- Antigravity runs no longer fail on long chats.
- Claude Code can edit files in Accept Edits mode and streams its output.
- Syncing MCP servers never overwrites entries already in a CLI's configuration.
- CLIs are detected from the Windows registry and common install folders.

## 0.1.1

- Project chats and general chats, new motion and theme.
