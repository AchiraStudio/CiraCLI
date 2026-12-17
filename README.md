<div align="center">

<img src="public/icon.png" alt="CiraCLI logo" width="112" />

# CiraCLI

**One desktop workspace for your AI coding agents.**

Keep your projects, chats and context in one place while you switch between Claude Code,
Antigravity and the rest.

![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-c2540f)
![Tauri 2](https://img.shields.io/badge/Tauri-2-c2540f)
![React 19](https://img.shields.io/badge/React-19-c2540f)
![Rust](https://img.shields.io/badge/Rust-stable-c2540f)

[Download](../../releases) · [Changelog](CHANGELOG.md) · [Report a problem](../../issues)

</div>

## Features

| | |
| --- | --- |
| **Chat** | Any agent, in a project or on its own. Attachments in, pictures out, each tool step shown as it happens. Fork a chat or hand it to another agent. |
| **Context** | See what goes with every request. Pin files, exclude paths, switch layers off, edit the summary. Long chats compact themselves. |
| **CiraCode** | A code editor built from Code - OSS, installed and updated by CiraCLI, with the same chat in its sidebar. One click between Chat and Code. See [CiraCode](docs/ciracode.md). |
| **Review** | Diffs, staging, commits, branches, pull and push, checkpoints, and your build and test commands. |
| **Tasks** | Plan a goal, approve the steps, run them side by side in git worktrees, then accept, revise or reject. |
| **Tools** | MCP servers and skills managed in one place, built-in terminals, a code map, usage limits. |
| **Remote Control** | Type `/rc` to chat with your agents from a phone or browser. The link carries a private token; anyone who has it can run your agents, so keep it to yourself. |
| **Yours** | Local data, backup and restore, keys in Windows Credential Manager, automatic updates. |

## Agents

| Agent | State |
| --- | --- |
| Claude Code | Verified |
| Antigravity CLI (`agy`) | Verified |
| Codex CLI, Gemini CLI, OpenCode | Supported, not yet verified |
| Any other command-line agent | Add it in Settings |
| OpenAI-compatible APIs (OpenAI, Gemini, Ollama) and Anthropic | Chat only, with your own key |

## Get started

1. Install the MSI from [Releases](../../releases).
2. Install at least one agent CLI and sign in to it, or add an API key under **Models**.
3. Open a folder, pick a model and ask.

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
npm run release -- 0.1.3        # bump, changelog, tag and push; CI publishes the MSI
```

Releases need the updater signing key in the repository secrets. If Vite reports another dev
server while none is running, delete the files in `node_modules/.vite/lock/`.

**Stack:** Tauri 2, Rust, React, TypeScript, Zustand, SQLite.
