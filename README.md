<div align="center">

<img src="assets/banner.png" alt="CiraCLI: AI Workspace for dynamic chats and a built-in IDE" width="100%" />

# CiraCLI

**Your AI coding agents and your editor, in one window.**

Chat with Claude Code, Antigravity and the rest. Flip to **Code** and the same window becomes
CiraCode, a full editor with that chat in its sidebar.

![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-c2540f)
![Tauri 2](https://img.shields.io/badge/Tauri-2-c2540f)
![React 19](https://img.shields.io/badge/React-19-c2540f)
![Rust](https://img.shields.io/badge/Rust-stable-c2540f)

[**Download**](../../releases/latest) · [Changelog](CHANGELOG.md) · [CiraCode](docs/ciracode.md) · [Report a problem](../../issues)

</div>

## Chat

![CiraCLI in Chat mode: chats on the left, a reply with an image in the middle, context and usage on the right](docs/images/chat.png)

- **Any agent, in a project or on its own.** Attachments in, pictures out, each tool step shown
  as it happens, with what it made right under it. Fork a chat or hand it to another agent. Queue follow-ups, or schedule a message for a date and time.
- **See what you send.** Pin files, exclude paths, switch context layers off, edit the summary.
  Long chats compact themselves and keep your request and unfinished work.
- **Watch the meter.** Context, input, cached and output tokens, cost and usage limits, live
  while a reply runs.
- **Review what changed.** Diffs, staging, commits, branches, pull and push, checkpoints, and
  your build and test commands.
- **Plan bigger work.** Approve a list of tasks, run them side by side in git worktrees, then
  accept, revise or reject.

## Code

![CiraCLI in Code mode: CiraCode with its file explorer, a TypeScript file and the CiraCLI chat in the right sidebar](docs/images/code.png)

<sub>CiraCode wearing the GitHub Dark theme from Open VSX.</sub>

- **A real editor.** CiraCode is built from [Code - OSS](https://github.com/microsoft/vscode),
  with extensions from [Open VSX](https://open-vsx.org), a terminal, search, git and debugging.
- **The same assistant.** Your agents, models and chats, for this project or any other. It can
  send the open file, selection and problems with your message, and you choose which.
- **One window.** The title bar and bottom bar are shared, and match the editor's theme.
- **Looked after for you.** CiraCLI downloads it, updates it quietly and can go back a version.

CiraCode is not Visual Studio Code and is not affiliated with Microsoft. Microsoft's Marketplace
and Microsoft-only extensions, such as Pylance and C/C++, are not available. See
[CiraCode](docs/ciracode.md) for what has been tested.

## Also in the box

| | |
| --- | --- |
| **MCP and skills** | Managed in one place and synced to your agents when you ask. |
| **Code map** | Files, names, subsystems and links of each project, kept current and shared with runs. |
| **Agent updates** | Installed CLIs are checked for new versions and updated while no agent is running. |
| **Remote Control** | Type `/rc` to chat with your agents from a phone or browser. The link carries a private token. Anyone who has it can run your agents, so keep it to yourself. |
| **Yours** | Local data, backup and restore, keys in Windows Credential Manager, automatic app updates. |

## Agents

| Agent | State |
| --- | --- |
| Claude Code | Verified |
| Antigravity CLI (`agy`) | Verified |
| Codex CLI, Gemini CLI, OpenCode | Detected, not yet verified |
| Any other command-line agent | Add it in Settings |
| OpenAI-compatible APIs (OpenAI, Gemini, Ollama) and Anthropic | Chat only, with your own key |

## Get started

1. Install the MSI from [Releases](../../releases/latest).
2. Install at least one agent CLI and sign in to it, or add an API key under **Models**.
3. Open a folder, pick a model and ask.
4. Press **Code** when you want the editor. The first time, it downloads CiraCode (about 320 MB).

CiraCLI finds installed CLIs by itself and never asks for their credentials.

## Shortcuts

| Keys | Action |
| --- | --- |
| `Ctrl` `K` | Command palette |
| `Ctrl` `N` | New chat |
| `Ctrl` `M` | Choose agent and model |
| `Ctrl` `B` | Show or hide the sidebar |
| `Ctrl` `,` | Settings |
| `Ctrl` `Shift` `C` / `V` | Copy and paste in a terminal |
| `Ctrl` `Alt` `I` | Show the assistant in CiraCode |

Move the pointer to the bottom edge for the navigation bar.

## Safety

Agents run with your own user account. **Accept Edits**, **Plan** and **Autonomous** set how much
an agent may do, and each CLI enforces them only as far as its own permission system goes. This is
not a sandbox. CiraCLI changes a CLI's own configuration only when you sync, and never overwrites
entries already there.

## Build from source

You need Node 22+, Rust (stable) and the [Tauri prerequisites](https://tauri.app/start/prerequisites/).

```sh
npm install
npm run tauri dev               # run the app
npm run build                   # type-check and build the frontend
cargo test --manifest-path src-tauri/Cargo.toml
npm run release -- 1.2.3        # bump, tag and push; CI publishes the MSI
```

Releases need the updater signing key in the repository secrets. CiraCode is built by its own
workflow, described in [CiraCode](docs/ciracode.md#building-and-publishing). If Vite reports
another dev server while none is running, delete the files in `node_modules/.vite/lock/`.

**Stack:** Tauri 2, Rust, React, TypeScript, Zustand, SQLite.

## Credits

CiraCode is built from [Code - OSS](https://github.com/microsoft/vscode) by Microsoft and its
contributors, under the MIT license; its license and third-party notices ship with every build,
and [`ciracode/NOTICE.md`](ciracode/NOTICE.md) lists what we changed. Extensions come from the
[Open VSX Registry](https://open-vsx.org). Remote Control's public links use
[cloudflared](https://github.com/cloudflare/cloudflared).
