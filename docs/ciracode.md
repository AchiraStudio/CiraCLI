# CiraCode

CiraCode is CiraCLI's editor: a build of [Code - OSS](https://github.com/microsoft/vscode),
installed and kept up to date by CiraCLI. It is not Visual Studio Code and is not affiliated
with Microsoft. What differs from upstream is listed in [`ciracode/NOTICE.md`](../ciracode/NOTICE.md).

## Using it

Press **Code** in the title bar. The window becomes CiraCode: its name and logo, with the
editor's menu, search and layout buttons in the same title bar. The first time, CiraCLI
downloads CiraCode and checks it. **Chat** takes you back, and the editor stays as you left it.
CiraCode's own light and dark themes follow CiraCLI's. With a theme of your own, the shared title bar
matches that theme instead.

CiraCode is the web server build of Code - OSS. CiraCLI runs it on this computer only, behind
a sign-in token, and shows it in its window. Extensions run on your computer, in the server's
Node.js.

In CiraCode:

- The **right sidebar** is CiraCLI's chat, with the same agents, models, conversations and
  execution modes. The menu at its top opens any chat of this project, of another project or a
  general one. Chips above the message show what will be sent with it (open file, selection,
  problems, other open files); click one to leave it out.
- The **bottom bar** (move the pointer to the bottom edge) opens Explorer, Search, Git, Run,
  Extensions, the terminal, the assistant and the **MCP Hub**. The sidebar has no tabs of its
  own.
- **Ctrl+Alt+I** shows the assistant. Right-click a selection to ask about it.

The assistant reaches CiraCLI through a second server that listens on this computer only. The
addresses and tokens of both servers are in CiraCLI's app data folder, readable by your user
account.

## Where things live

| What | Where |
| --- | --- |
| Installed versions | `%APPDATA%\com.ciracli.app\ciracode\versions\` |
| Your extensions and server data | `%APPDATA%\com.ciracli.app\ciracode\server-data\` |
| Your settings and layout | CiraCLI's own web view storage |
| What the server printed | `%APPDATA%\com.ciracli.app\ciracode\server.log` |

Updates never touch your settings or extensions.

## Updates

CiraCLI checks every few hours. A newer release is downloaded beside the current one and
switched to the next time CiraCode starts. If it does not start, CiraCLI goes back to the previous
version, and you can do the same under **Settings > CiraCode**. A release is installed only if
its manifest is signed with CiraCLI's update key and the download matches the hash in it.

## Extensions

Extensions come from [Open VSX](https://open-vsx.org). Microsoft's Marketplace and
Microsoft-only extensions (Pylance, C/C++, Remote-SSH, Live Share and others) are not
available, and some extensions on Open VSX depend on them. CI installs and activates the
extensions in [`ciracode/smoke/extensions.json`](../ciracode/smoke/extensions.json) on every
build; the result of a release is attached to it as `ciracode-smoke.json`. Passing that test
means an extension installs and activates, not that every feature of it works.

## Building and publishing

- `ciracode/upstream.json` pins the Code - OSS release, commit and tool versions.
- `.github/workflows/ciracode.yml` builds, smoke tests, signs the manifest and, from `main`
  or when asked, publishes `ciracode-v<version>` and points the `ciracode-channel` release at
  it. These releases are never marked "latest", so CiraCLI's own updater ignores them.
- `.github/workflows/ciracode-upstream.yml` opens a pull request when Code - OSS releases.
- To publish again from the same upstream release, raise `revision` in `upstream.json`.
