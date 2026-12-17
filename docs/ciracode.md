# CiraCode

CiraCode is CiraCLI's editor: a build of [Code - OSS](https://github.com/microsoft/vscode),
installed and kept up to date by CiraCLI. It is not Visual Studio Code and is not affiliated
with Microsoft. What differs from upstream is listed in [`ciracode/NOTICE.md`](../ciracode/NOTICE.md).

## Using it

Press **Code** in the title bar. The first time, CiraCLI downloads CiraCode, checks it, and
opens your project in it. After that the same button opens or focuses the editor; an open
editor takes the new folder itself, so there is never a second copy.

In CiraCode:

- The **right sidebar** is CiraCLI's chat, with the same agents, models, conversations and
  execution modes. It shows what will be sent with your next message (open file, selection,
  problems, other open files); click a chip to leave it out.
- The status bar switches back to **CiraCLI Chat** or the **MCP Hub**.
- **Ctrl+Alt+I** shows the assistant. Right-click a selection to ask about it.

The assistant needs CiraCLI running. It reaches it through a server that listens on this
computer only; its address and token are in CiraCLI's app data folder, readable by your user
account.

## Where things live

| What | Where |
| --- | --- |
| Installed versions | `%APPDATA%\com.ciracli.app\ciracode\versions\` |
| Your settings and layout | `%APPDATA%\CiraCode\` |
| Your extensions | `%USERPROFILE%\.ciracode\extensions\` |

Updates never touch your settings or extensions.

## Updates

CiraCLI checks every few hours. A newer release is downloaded beside the current one and
switched to when CiraCode is closed. If it does not start, CiraCLI goes back to the previous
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
