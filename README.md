![Inkwell](docs/images/banner.png)

# Inkwell

AI writing help on **Mac** and **Windows**. Select text, press the shortcut, pick
what to do. One Rust codebase for both systems. No telemetry.

| | macOS | Windows |
|---|---|---|
| Download | [Inkwell.dmg](https://github.com/BalaXDA/inkwell/releases) | [Inkwell-setup.exe](https://github.com/BalaXDA/inkwell/releases) |
| Needs | macOS 14+, Apple Silicon | Windows 10 or 11, 64-bit |
| Shortcut | **⌃⌥Space** | **Ctrl+Alt+Space** |
| Built with | Rust + Tauri 2 | Rust + Tauri 2 |

**Inkwell 2.0 is in beta.** It is the same app rebuilt as a single Rust codebase
so Mac and Windows share one implementation, with a refreshed look and a
System / Light / Dark theme. Download it from the
[2.0 pre-release](https://github.com/BalaXDA/inkwell/releases/tag/v2.0.0-beta.2).
The previous version, [1.6](https://github.com/BalaXDA/inkwell/releases/tag/v1.6.0),
remains available as the stable release until 2.0 is proven.

## Features

- **Edit in place:** Proofread, Rewrite, Concise, Friendly, Professional, 3 Options, or your own instruction
- **Show changes** before you replace, then **Refine** or **Explain** the result
- Keeps **bold, italics and links** where the app supports it
- **Undo Last Replacement** from the menu bar or tray
- **Translate** into 16 languages
- **Summarize, Key Points, Table, Draft Reply**, with follow-up questions
- **Quick Chat** when nothing is selected
- **Custom commands**, a shortcut per action, a tone per app and a personal dictionary
- **Gemini** (picks a Flash-Lite model automatically) or **Ollama** for offline use
- **About** tab with the version, update check and optional daily check
- **History**, off by default and stored only on your computer

## Screens

![Inkwell main window](docs/images/main-window.png)

| The floating panel | Three options |
|---|---|
| ![Panel with a result](docs/images/panel-result.png) | ![Three options](docs/images/panel-options.png) |

| Settings | AI Models |
|---|---|
| ![Settings](docs/images/settings.png) | ![AI Models](docs/images/models.png) |

| Custom commands | Quick Chat |
|---|---|
| ![Custom commands](docs/images/custom-commands.png) | ![Quick Chat](docs/images/chat.png) |

Screens are drawn by the app with sample text.

## Install on macOS

1. Download the `.dmg` and drag Inkwell into Applications.
2. The app is not notarized, so macOS shows *"unidentified developer"* on first
   launch. Open **System Settings → Privacy & Security**, scroll down and choose
   **Open Anyway**. You only do this once.
3. Grant Accessibility access when asked. Inkwell needs it to read and replace
   the text you select.

## Install on Windows

1. Download `Inkwell-setup.exe` and run it. Inkwell lives in the tray.
2. It is not code-signed, so if SmartScreen warns you choose
   **More info → Run anyway**.

## Setup

Paste a [Gemini API key](https://aistudio.google.com/apikey) in Settings, or
install [Ollama](https://ollama.com/download), run `ollama pull llama3.2` and
choose Ollama.

## Use

With text selected, press the shortcut and pick an action.
**Enter/↩** replaces the text, **Esc** cancels. With nothing selected, the
shortcut opens Quick Chat.

## Privacy

- The API key is stored in the macOS Keychain or Windows Credential Manager.
- With Gemini, text is sent to Google only when you pick an action or send a
  message. On the free tier, Google uses it to improve its products.
- Inline edits are sent with `store: false`. Summaries and chats are stored by
  Google for a limited time so follow-ups work.
- With Ollama, text stays on your computer.
- Inkwell has no telemetry. History is kept on your computer and is off by default.

## Limitations

- **2.0 is a beta.** It passes its automated checks on both systems, including
  real selection, replace and undo in another app. Please
  [report problems](https://github.com/BalaXDA/inkwell/issues).
- Formatting falls back to plain text in some apps. On Windows the app must copy
  HTML (most browsers, Word and Outlook do).
- Undo sends the app's own undo, so anything typed afterwards is undone first.
- Windows: Inkwell can't type into apps running as administrator, and may not
  read selections in terminals.
- Mac: some editors copy the whole line on ⌘C with no selection, so the action
  panel may appear instead of Quick Chat.

## Development

Inkwell 2.0 lives under `rust/` and needs Rust stable, Node 22 and the
[Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your system:

```bash
cd rust/ui && npm ci          # once
cd .. && cargo test --workspace
cargo run -p inkwell-selftest # real clipboard, credential and selection checks
npm --prefix ui run tauri dev
npm --prefix ui run tauri build -- --bundles dmg   # or `nsis` on Windows
```

The workspace has three parts:

| Crate | What it holds |
|---|---|
| `inkwell-core` | Settings, prompts, actions, diffing, HTML merge, Markdown and the Gemini / Ollama providers |
| `inkwell-platform` | Selection capture and replace, the clipboard, and Keychain / Credential Manager access on each system |
| `src-tauri` + `ui` | The app itself, with the interface in Svelte |

`inkwell-selftest` asks for Accessibility permission on macOS when it checks
another app's selection; the other checks still run without it. The CI workflow
`.github/workflows/rust.yml` runs the tests, the self-test and the installers on
macOS and Windows, refuses to ship an unsealed macOS build, and publishes a
pre-release for `v2*` tags. The interface can be previewed without Tauri through
`rust/ui/mock.html` (see `rust/ui/src/mock.ts`).

The Swift and WPF sources for 1.6 are kept at the top level for reference until
2.0 is final; see the `v1.6` branch for the last 1.6 release.

## License

MIT, see [LICENSE](LICENSE).
