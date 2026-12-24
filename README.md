# Inkwell

A small system-wide AI writing tool for macOS 14+, powered by Gemini.

## Build and run

Needs only the Xcode Command Line Tools.

```bash
scripts/build-app.sh
open build/Inkwell.app
```

Run tests with `swift test`.

To install into Applications, run `scripts/install.sh`. To make a `.dmg`, run
`scripts/package.sh` (see the script for notarizing).

Update checks appear in the menu once `InkwellUpdateRepo` in
`Resources/Info.plist` names a GitHub repository with releases.

## Setup

1. In Settings, grant Accessibility access.
2. Paste a [Gemini API key](https://aistudio.google.com/apikey) and click **Save Key**.

Run `scripts/setup-signing.sh` once so macOS keeps the Accessibility permission
across rebuilds. Without it, you may need to remove Inkwell from the list and
add it back after each build.

## Use

Press **⌃⌥Space** (changeable in Settings).

- With text selected: pick an action or type an instruction. **↩** replaces the
  selection, **Esc** cancels, **⌘Z** undoes in the target app.
- With nothing selected: Quick Chat.
- Summarize, Key Points and Table open a window you can ask follow-ups in.

## More

- **Show changes** marks removed and added words before you replace.
- **Refine** a result by typing what to change under it.
- **Shortcuts per action** run an action directly (Settings → Actions).
- **Translate**, a personal dictionary and a tone per app are under Settings → Writing.
- **History** is off by default, keeps 50 results and stays on your Mac.
- **Auto model** picks the newest `flash-lite` from Google's list. The list does
  not say what is free, and projects with billing enabled are charged.

- **3 Options**, **Draft Reply**, **Explain** and a translate (globe) menu.
- **Offline:** install [Ollama](https://ollama.com/download), run
  `ollama pull llama3.2`, then choose Ollama in Settings. Text stays on your Mac.

## Privacy

- No telemetry. The API key is stored in your Keychain.
- On Google's free tier, your content is used to improve their products.
- Text is sent to Google only when you pick an action or send a message.
- Inline edits are sent with `store: false`. Summaries and chats use
  `store: true` so follow-ups work, which means Google retains them for a
  limited time (1 day on the free tier, 55 days on paid).

## Limitations

- Formatting is kept for bold, italics and links where the app copies rich text.
  Lists and some apps fall back to plain text.
- Apps without Accessibility text support are handled through the clipboard
  (⌘C / ⌘V). Only its contents are restored afterwards.
- Some editors copy the whole line on ⌘C with no selection, so the action panel
  may appear there instead of Quick Chat.
