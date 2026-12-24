![Inkwell](docs/images/banner.png)

# Inkwell

AI writing help in any Mac app. Select text, press **⌃⌥Space**, pick what to do.
Native Swift, no third-party dependencies, no telemetry.

## Features

- **Edit in place:** Proofread, Rewrite, Concise, Friendly, Professional, 3 Options, or your own instruction
- **Show changes** before you replace, then **Refine** or **Explain** the result
- **Translate** into 16 languages
- **Summarize, Key Points, Table, Draft Reply**, with follow-up questions
- **Quick Chat** when nothing is selected
- **Custom commands**, a shortcut per action, a tone per app and a personal dictionary
- **Gemini** (picks a Flash-Lite model automatically) or **Ollama** for offline use
- **History**, off by default and stored only on your Mac

## Screenshots

Screens are drawn by the app with sample text.

| Action bar | Show changes |
|---|---|
| ![Action bar](docs/images/action-bar.png) | ![Show changes](docs/images/show-changes.png) |
| **Three options** | **Summary with follow-up** |
| ![Options](docs/images/options.png) | ![Summary](docs/images/summary.png) |

<img src="docs/images/settings.png" alt="Settings" width="420">

## Install

Download the `.dmg` from [Releases](https://github.com/BalaXDA/inkwell/releases)
and drag Inkwell into Applications. It is not notarized, so on first launch open
**System Settings → Privacy & Security** and choose **Open Anyway**.

To build it yourself:

Needs macOS 14 or later. Building needs only the Xcode Command Line Tools.

```bash
scripts/setup-signing.sh   # once: keeps permissions across rebuilds
scripts/install.sh         # build and install into Applications
```

`scripts/package.sh` makes a `.dmg`. It is not notarized unless you have an
Apple Developer account (see the script).

## Setup

1. Grant Accessibility access when asked.
2. Paste a [Gemini API key](https://aistudio.google.com/apikey) in Settings, or
   install [Ollama](https://ollama.com/download), run `ollama pull llama3.2` and
   choose Ollama.

## Use

With text selected, pick an action. **↩** replaces, **Esc** cancels, **⌘Z** undoes.

## Privacy

- The API key is stored in your Keychain.
- With Gemini, text is sent to Google only when you pick an action or send a
  message. On the free tier, Google uses it to improve its products.
- Inline edits are sent with `store: false`. Summaries and chats are stored by
  Google for a limited time so follow-ups work.
- With Ollama, text stays on your Mac.

## Limitations

- Formatting is kept for bold, italics and links where the app copies rich text.
  Lists and some apps fall back to plain text.
- Some editors copy the whole line on ⌘C with no selection, so the action bar may
  appear instead of Quick Chat.

## Development

```bash
swift test
swift run Inkwell --screenshots docs/images && swift scripts/make-banner.swift
```

Manual checks are listed in [docs/TESTING.md](docs/TESTING.md).

## License

MIT, see [LICENSE](LICENSE).
