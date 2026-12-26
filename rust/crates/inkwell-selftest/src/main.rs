//! Real-desktop self-test for Inkwell's native layer: clipboard round trip,
//! credential storage and — when the OS allows it — reading, replacing and
//! undoing the selected text in another app.
//!
//! Run `inkwell-selftest` on a normal desktop session. It opens a helper
//! window in a child process and drives it through `inkwell-platform`, the
//! same code the app uses. On macOS the selection checks are skipped unless
//! the terminal running the test has Accessibility permission.

mod fgprobe;
mod helper;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use inkwell_core::actions::{ActionKind, WritingAction};
use inkwell_core::settings::{self, HistoryEntry, HistoryStore, Settings};
use inkwell_core::{diff, html_merge, markdown};
use inkwell_platform as platform;

const SAMPLE: &str = helper::SAMPLE;
const REPLACED: &str = "I have two cats";
const SENTINEL: &str = "keep me";

struct Report {
    failures: usize,
    log: Option<fs::File>,
}

impl Report {
    fn line(&mut self, line: &str) {
        println!("{line}");
        if let Some(file) = &mut self.log {
            use std::io::Write;
            let _ = writeln!(file, "{line}");
        }
    }

    fn ok(&mut self, name: &str, detail: &str) {
        if detail.is_empty() {
            self.line(&format!("ok   {name}"));
        } else {
            self.line(&format!("ok   {name} — {detail}"));
        }
    }

    fn fail(&mut self, name: &str, detail: &str) {
        self.failures += 1;
        if detail.is_empty() {
            self.line(&format!("FAIL {name}"));
        } else {
            self.line(&format!("FAIL {name} — {detail}"));
        }
    }

    fn skip(&mut self, name: &str, reason: &str) {
        self.line(&format!("skip {name} — {reason}"));
    }

    fn check(&mut self, name: &str, passed: bool, detail: impl AsRef<str>) {
        if passed {
            self.ok(name, detail.as_ref());
        } else {
            self.fail(name, detail.as_ref());
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--fgprobe") {
        fgprobe::run();
    }
    #[cfg(target_os = "macos")]
    if args.first().map(String::as_str) == Some("--fgprobe-undo") {
        fgprobe::run_undo();
    }
    if args.first().map(String::as_str) == Some("--helper-window") {
        match args.get(1) {
            Some(path) => helper::run(path),
            None => {
                eprintln!("--helper-window needs an output file");
                std::process::exit(2);
            }
        }
    }

    let mut log = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--log" => {
                index += 1;
                let Some(path) = args.get(index) else {
                    eprintln!("--log needs a file path");
                    std::process::exit(2);
                };
                match fs::File::create(path) {
                    Ok(file) => log = Some(file),
                    Err(error) => {
                        eprintln!("couldn't open {path}: {error}");
                        std::process::exit(2);
                    }
                }
            }
            other => {
                eprintln!("unknown argument: {other}");
                eprintln!("usage: inkwell-selftest [--log <file>]");
                std::process::exit(2);
            }
        }
        index += 1;
    }

    let mut report = Report { failures: 0, log };
    report.line(&format!(
        "Inkwell self-test on {} ({})",
        platform::platform_name(),
        platform::key_storage_name()
    ));
    core_checks(&mut report);
    clipboard_checks(&mut report);
    credential_checks(&mut report);
    selection_checks(&mut report);

    if report.failures == 0 {
        report.line("All checks passed.");
    } else {
        let failures = report.failures;
        report.line(&format!("{failures} check(s) failed."));
        std::process::exit(1);
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("inkwell-selftest-{}-{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::create_dir_all(&dir);
    dir
}

// MARK: - Pure logic

fn core_checks(report: &mut Report) {
    let defaults = Settings::default();
    report.check(
        "core: default settings and actions",
        defaults.provider == "gemini"
            && defaults.hotkeys.get("main").map(String::as_str) == Some("Control+Alt+Space")
            && defaults.actions().len() == 11
            && defaults.keep_formatting
            && !defaults.history_enabled
            && defaults.auto_update_check,
        "",
    );

    let dir = temp_dir("core");
    let settings_path = dir.join("settings.json");
    let history_path = dir.join("history.json");

    let mut custom = defaults.clone();
    custom.provider = "ollama".into();
    custom.ollama_model = "llama3.2".into();
    custom.dictionary_text = "Inkwell, Bexley — café".into();
    custom.custom_commands.push(WritingAction::custom(
        "Shorten",
        "Shorten the text.",
        ActionKind::Inline,
    ));
    let roundtrip = settings::save_settings(&settings_path, &custom)
        .map(|_| settings::load_settings(&settings_path))
        .map(|loaded| {
            loaded == custom && loaded.actions().last().map(|a| a.name.as_str()) == Some("Shorten")
        });
    report.check(
        "core: settings save and load",
        matches!(roundtrip, Ok(true)),
        match &roundtrip {
            Ok(_) => String::new(),
            Err(error) => error.clone(),
        },
    );

    let mut store = HistoryStore::new(&history_path);
    for index in 0..55 {
        store.add(HistoryEntry::new("Proofread", "before", &index.to_string()));
    }
    let capped = store.entries.len() == HistoryStore::LIMIT
        && store.entries.first().map(|entry| entry.result.as_str()) == Some("54");
    store.clear();
    let cleared = store.entries.is_empty() && !history_path.exists();
    report.check(
        "core: history keeps 50 entries and clears",
        capped && cleared,
        format!("capped={capped} cleared={cleared}"),
    );

    let html = html_merge::apply(
        r#"<p>See <b>teh</b> <a href="https://x.y">docs</a> now</p>"#,
        "See teh docs now",
        "See the docs now",
    );
    let wrapped = html_merge::clipboard_value("<b>Héllo</b>");
    let html_ok = html.as_deref()
        == Some(r#"<p>See <b>the</b> <a href="https://x.y">docs</a> now</p>"#)
        && html_merge::fragment(&wrapped) == Some("<b>Héllo</b>");
    report.check(
        "core: HTML merge keeps bold and links",
        html_ok,
        format!("got {html:?}"),
    );

    let rendered = markdown::render("# Title\n\n- one\n- **two**\n\n<script>alert(1)</script>");
    report.check(
        "core: Markdown renders safely and drops raw HTML",
        rendered.contains("<h1>Title</h1>")
            && rendered.contains("<strong>two</strong>")
            && !rendered.contains("<script>"),
        "",
    );

    let segments = diff::segments("i has two cat", "I have two cats");
    let changed = segments.iter().any(|s| s.kind == diff::DiffKind::Removed)
        && segments.iter().any(|s| s.kind == diff::DiffKind::Added);
    report.check("core: word diff finds changes", changed, "");

    let _ = fs::remove_dir_all(&dir);
}

// MARK: - Clipboard

fn clipboard_checks(report: &mut Report) {
    let previous = platform::read_clipboard_text();
    platform::copy_to_clipboard(SENTINEL);
    let read = platform::read_clipboard_text();
    report.check(
        "clipboard: copy and read round trip",
        read.as_deref() == Some(SENTINEL),
        format!("got {read:?}"),
    );

    match &previous {
        Some(text) => platform::copy_to_clipboard(text),
        None => platform::copy_to_clipboard(""),
    }
    let restored = platform::read_clipboard_text();
    let restored_ok = match &previous {
        Some(text) => restored.as_deref() == Some(text.as_str()),
        None => restored.as_deref().is_none_or(str::is_empty),
    };
    report.check(
        "clipboard: previous text restored",
        restored_ok,
        format!("got {restored:?}"),
    );
}

// MARK: - Credentials

fn credential_checks(report: &mut Report) {
    let name = "credentials: save, read, replace and delete";
    let credential = platform::secrets::Credential::new(
        "com.inkwell.app.selftest",
        format!("selftest-{}", std::process::id()),
    );
    let _ = platform::secrets::delete(&credential);
    let result: Result<(), String> = (|| {
        platform::secrets::save(&credential, "first value")?;
        let first = platform::secrets::read(&credential)?;
        if first.as_deref() != Some("first value") {
            return Err(format!("read back {first:?} after saving"));
        }
        platform::secrets::save(&credential, "second value")?;
        let second = platform::secrets::read(&credential)?;
        if second.as_deref() != Some("second value") {
            return Err(format!("read back {second:?} after replacing"));
        }
        platform::secrets::delete(&credential)?;
        let after = platform::secrets::read(&credential)?;
        if after.is_some() {
            return Err(format!("still present after delete: {after:?}"));
        }
        Ok(())
    })();
    let _ = platform::secrets::delete(&credential);
    match result {
        Ok(()) => report.ok(name, ""),
        Err(error) => report.fail(name, &error),
    }
}

// MARK: - Selection

const SELECTION_CHECKS: [&str; 3] = [
    "selection: read the selected text in another app",
    "selection: replace the selection and keep the clipboard",
    "selection: undo the replacement",
];

struct SelectionOutcome {
    capture: Result<(), String>,
    replace: Result<(), String>,
    undo: Result<(), String>,
}

fn selection_checks(report: &mut Report) {
    if !matches!(platform::platform_name(), "macos" | "windows") {
        for name in SELECTION_CHECKS {
            report.skip(name, "selection capture isn't supported on this system");
        }
        return;
    }
    if platform::platform_name() == "macos" && !platform::is_accessibility_trusted(false) {
        let reason = "Accessibility permission isn't granted to this process. Allow your terminal under \
                      System Settings → Privacy & Security → Accessibility (Inkwell asks for the same \
                      permission) and run the self-test again.";
        for name in SELECTION_CHECKS {
            report.skip(name, reason);
        }
        return;
    }

    let dir = temp_dir("selection");
    let text_path = dir.join("target.txt");
    // Bring the driver's own application to the point where macOS honours a
    // cooperative yield, once, before the helper starts asking for the front.
    helper::prepare_to_yield();
    let outcome = match std::env::current_exe() {
        Ok(executable) => {
            match Command::new(executable)
                .arg("--helper-window")
                .arg(&text_path)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                Ok(mut child) => {
                    helper::allow_foreground(child.id());
                    let outcome = exercise_selection(&text_path, child.id());
                    let _ = child.kill();
                    let _ = child.wait();
                    outcome
                }
                Err(error) => failed_outcome(format!("couldn't start the helper window: {error}")),
            }
        }
        Err(error) => failed_outcome(format!("couldn't find the self-test binary: {error}")),
    };
    let _ = fs::remove_dir_all(&dir);

    let results = [outcome.capture, outcome.replace, outcome.undo];
    for (name, result) in SELECTION_CHECKS.iter().zip(results) {
        match result {
            Ok(()) => report.ok(name, ""),
            Err(error) => report.fail(name, &error),
        }
    }
}

fn failed_outcome(error: String) -> SelectionOutcome {
    SelectionOutcome {
        capture: Err(error.clone()),
        replace: Err("did not run because capture failed".into()),
        undo: Err("did not run because capture failed".into()),
    }
}

fn read_text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

fn wait_until(timeout: Duration, mut condition: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if condition() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        sleep(Duration::from_millis(40));
    }
}

fn exercise_selection(text_path: &Path, helper_pid: u32) -> SelectionOutcome {
    let mut outcome = SelectionOutcome {
        capture: Err("did not run".into()),
        replace: Err("did not run because capture failed".into()),
        undo: Err("did not run because capture failed".into()),
    };

    if !wait_until(Duration::from_secs(20), || read_text(text_path) == SAMPLE) {
        outcome.capture = Err(format!(
            "the helper window didn't show the sample text (file: {:?})",
            read_text(text_path)
        ));
        return outcome;
    }
    // Keep handing the foreground to the helper until it takes it. On macOS
    // the first request can land before the helper has finished launching,
    // and on Windows the helper is allowed to call SetForegroundWindow. The
    // helper asks for activation on its own side as well, until it is in front.
    // The helper gives up after 15 seconds; outlast it so it never stops asking
    // while this side is still willing to hand the foreground over.
    let deadline = Instant::now() + Duration::from_secs(20);
    while !helper::is_frontmost(helper_pid) {
        if Instant::now() >= deadline {
            outcome.capture = Err("the helper window didn't come to the front".into());
            return outcome;
        }
        helper::allow_foreground(helper_pid);
        sleep(Duration::from_millis(150));
    }
    sleep(Duration::from_millis(500));

    platform::copy_to_clipboard(SENTINEL);

    // 1. Capture the selection.
    let deadline = Instant::now() + Duration::from_secs(6);
    let mut context = None;
    let mut last_seen = String::new();
    while Instant::now() < deadline {
        if let Some(found) = platform::capture_selection() {
            last_seen = found.original_text.clone();
            if found.original_text == SAMPLE {
                context = Some(found);
                break;
            }
        }
        sleep(Duration::from_millis(250));
    }
    let Some(context) = context else {
        let hint = if last_seen.is_empty() {
            "nothing was captured".to_string()
        } else {
            format!("captured {last_seen:?}")
        };
        outcome.capture = Err(format!("expected {SAMPLE:?}, {hint}"));
        return outcome;
    };
    outcome.capture = Ok(());

    // 2. Replace the selection and make sure the clipboard is untouched.
    match platform::replace_selection(&context, REPLACED, false) {
        Ok(()) => {
            if wait_until(Duration::from_secs(3), || read_text(text_path) == REPLACED) {
                let clipboard = platform::read_clipboard_text();
                if clipboard.as_deref() == Some(SENTINEL) {
                    outcome.replace = Ok(());
                } else {
                    outcome.replace = Err(format!(
                        "the selection was replaced but the clipboard now holds {clipboard:?}"
                    ));
                }
            } else {
                outcome.replace = Err(format!(
                    "helper text is {:?}, expected {REPLACED:?}",
                    read_text(text_path)
                ));
            }
        }
        Err(error) => outcome.replace = Err(error),
    }

    // 3. Undo the replacement.
    if outcome.replace.is_ok() {
        platform::undo_last(&context);
        if wait_until(Duration::from_secs(3), || read_text(text_path) == SAMPLE) {
            outcome.undo = Ok(());
        } else {
            // Windows: the helper records how it handled the shortcut.
            let undo_report = text_path.with_extension("undo.txt");
            let detail = if undo_report.exists() {
                format!(" ({})", read_text(&undo_report).trim())
            } else {
                String::new()
            };
            outcome.undo = Err(format!(
                "helper text is {:?}, expected {SAMPLE:?}{detail}",
                read_text(text_path)
            ));
            let _ = fs::remove_file(&undo_report);
        }
    }
    outcome
}
