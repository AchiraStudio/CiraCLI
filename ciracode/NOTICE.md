# CiraCode

CiraCode is a build of **Code - OSS**, the open source project behind Visual Studio Code,
with CiraCLI's branding. It is made and distributed by the CiraCLI project.

## Upstream

- Source: <https://github.com/microsoft/vscode>
- The exact release and commit this build comes from are recorded in `ciracode/upstream.json`
  in the CiraCLI repository, and in `product.json` of the installed app.
- Copyright (c) Microsoft Corporation and the Code - OSS contributors.
- License: MIT. The license and third party notices ship unchanged inside the app
  (`resources/app/LICENSE.txt` and `ThirdPartyNotices.txt`).

## What CiraCode changes

- Product name, icons, identifiers and data folder.
- The extension gallery is [Open VSX](https://open-vsx.org).
- The built-in GitHub Copilot extension is left out of the build.
- Extension signatures are not checked, because Microsoft's verifier is not part of Code - OSS
  and does not accept Open VSX signatures. Extensions are downloaded from Open VSX over HTTPS.
- CiraCLI adds its assistant as an extension. No other source changes.

CiraCode is not Visual Studio Code and is not affiliated with or endorsed by Microsoft.
Visual Studio Code and VS Code are Microsoft's trademarks. Microsoft's Marketplace and
Microsoft-only extensions are not available in CiraCode.

[RSCode](https://github.com/rokartur/rscode) by Artur Rok was studied while planning CiraCode.
No RSCode code is part of this build.
