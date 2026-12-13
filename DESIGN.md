# CiraCLI design direction

Desktop AI coding workspace for developers. Warm, legible, a bit of character, easy to use.

Dial: ENERGY 2 / RHYTHM 2 / MOTION 2

## Color says where you are

The one identity rule: the accent follows the workspace.

| Context | Accent | Why |
| --- | --- | --- |
| Project chat | Ember (orange) | CiraCLI's existing brand color. Agent is working on your files. |
| General chat | Pine (green) | Clearly different. No folder is attached. |

Color is never the only signal: the title bar chip, chat header and sidebar also say it in words.
Neutrals are warm (paper in light, roasted brown in dark) so long sessions feel less clinical.
Both themes ship, light by default, user's choice is remembered.

## Type

- Headings: Bricolage Grotesque. Irregular, friendly shapes give the app a voice.
- Text and controls: Atkinson Hyperlegible Next. Drawn for legibility, so dense UI stays readable.
- Code: Cascadia Code, already on Windows.
- Fonts are bundled. The app never fetches them from the network.

## Shape

One gesture, repeated: a tight bottom-right corner (`--notch`) on the things that are *yours*:
your messages, New chat, Send, the workspace chip. Everything else uses 8px or 14px.

## Motion

Springs, short, and only to explain a change:

- Selection pill and row highlight slide to where you went.
- Composer glides from the middle to the bottom when a chat starts.
- Messages, list rows, dialogs and toasts enter and leave where they belong.
- Nothing loops except progress indicators for a real running task.
- `prefers-reduced-motion` turns movement off.

## Ease of use

- `Ctrl+K` command palette reaches every workspace, chat and view.
- `Ctrl+N` new chat, `Ctrl+B` sidebar, `Ctrl+M` model picker. Terminal keeps its own keys.
- Destructive actions ask first.
