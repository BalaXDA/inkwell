![Inkwell](docs/images/banner.png)

# Inkwell

AI writing help on **Mac** and **Windows**. Select text, press the shortcut, pick
what to do. No telemetry.

| | macOS | Windows (beta) |
|---|---|---|
| Download | [Inkwell .dmg](https://github.com/BalaXDA/inkwell/releases/latest) | [Inkwell.exe](https://github.com/BalaXDA/inkwell/releases/latest) |
| Needs | macOS 14+, Apple Silicon | Windows 10 or 11, 64-bit Intel or AMD |
| Shortcut | **⌃⌥Space** | **Ctrl+Alt+Space** |
| Built with | Swift, SwiftUI | C#, WPF |

> **Inkwell 2.0 beta:** the same app is being rebuilt in Rust (Tauri 2) so one
> codebase drives both systems. It keeps the feature set above, adds a System /
> Light / Dark theme and a refreshed look. The beta is built from the `v2`
> branch and published as pre-releases on the
> [releases page](https://github.com/BalaXDA/inkwell/releases). 1.6 stays the
> stable download until 2.0 is proven; building 2.0 is described under
> [Development](#development).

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

## Screenshots

Screens are drawn by the apps with sample text.

### macOS

| Action bar | Show changes |
|---|---|
| ![Action bar](docs/images/action-bar.png) | ![Show changes](docs/images/show-changes.png) |
| **Three options** | **Summary with follow-up** |
| ![Options](docs/images/options.png) | ![Summary](docs/images/summary.png) |

<img src="docs/images/settings.png" alt="macOS settings" width="380"> <img src="docs/images/about.png" alt="macOS About" width="380">

### Windows

| Action bar | Show changes |
|---|---|
| ![Action bar](docs/images/windows/action-bar.png) | ![Show changes](docs/images/windows/show-changes.png) |
| **Three options** | **Summary with follow-up** |
| ![Options](docs/images/windows/options.png) | ![Summary](docs/images/windows/summary.png) |

<img src="docs/images/windows/settings.png" alt="Windows settings" width="380"> <img src="docs/images/windows/about.png" alt="Windows About" width="380">

## Install on macOS

1. Download the `.dmg` and drag Inkwell into Applications.
2. It is not notarized, so on first launch open **System Settings → Privacy &
   Security** and choose **Open Anyway**.
3. Grant Accessibility access when asked.

To build it yourself (Xcode Command Line Tools only):

```bash
scripts/setup-signing.sh   # once: keeps permissions across rebuilds
scripts/install.sh         # build and install into Applications
```

## Install on Windows

1. Download `Inkwell.exe`, put it anywhere and run it. It lives in the tray.
2. It is not code-signed, so if Windows warns you choose **More info → Run anyway**.

To build it yourself (.NET 8 SDK):

```bash
dotnet publish windows/Inkwell -c Release -r win-x64 --self-contained -p:PublishSingleFile=true -p:IncludeNativeLibrariesForSelfExtract=true -o dist
```

## Setup

Paste a [Gemini API key](https://aistudio.google.com/apikey) in Settings, or
install [Ollama](https://ollama.com/download), run `ollama pull llama3.2` and
choose Ollama.

## Use

With text selected, pick an action. **Enter/↩** replaces, **Esc** cancels.

## Privacy

- The API key is stored in the macOS Keychain or Windows Credential Manager.
- With Gemini, text is sent to Google only when you pick an action or send a
  message. On the free tier, Google uses it to improve its products.
- Inline edits are sent with `store: false`. Summaries and chats are stored by
  Google for a limited time so follow-ups work.
- With Ollama, text stays on your computer.

## Limitations

- **Windows is beta:** it passes automated tests on Windows but has had little
  hands-on use. Please [report problems](https://github.com/BalaXDA/inkwell/issues).
- Formatting falls back to plain text in some apps. On Windows the app must copy
  HTML (most browsers, Word and Outlook do).
- Undo sends the app's own undo, so anything typed afterwards is undone first.
- Windows: Inkwell can't type into apps running as administrator, and may not
  read selections in terminals.
- Mac: some editors copy the whole line on ⌘C with no selection, so the action
  bar may appear instead of Quick Chat.

## Development

Inkwell 1.6 (Swift / WPF):

```bash
swift test
dotnet test windows/Inkwell.Tests
swift run Inkwell --screenshots docs/images && swift scripts/make-banner.swift
```

Windows screenshots come from the GitHub Actions run. Manual checks are listed in
[docs/TESTING.md](docs/TESTING.md).

Inkwell 2.0 (Rust / Tauri) lives under `rust/` and needs Rust stable, Node 22
and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for
your system:

```bash
cd rust/ui && npm ci          # once
cd .. && cargo test --workspace
cargo run -p inkwell-selftest # real clipboard, credential and selection checks
npm --prefix ui run tauri dev
npm --prefix ui run tauri build -- --bundles dmg   # or `nsis` on Windows
```

`inkwell-selftest` asks for Accessibility permission on macOS when it checks
another app's selection; the other checks still run without it. The CI workflow
`.github/workflows/rust.yml` runs the tests, the self-test and the installers on
macOS and Windows, and publishes a pre-release for `v2*` tags. The UI can also
be previewed without Tauri through `rust/ui/mock.html` (see
`rust/ui/src/mock.ts`).

## License

MIT, see [LICENSE](LICENSE).
