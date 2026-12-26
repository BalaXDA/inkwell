//! Development probe: drives the real self-test activation path with the real
//! helper, skipping only the Accessibility-gated capture step. Run with
//! `inkwell-selftest --fgprobe`. Not part of the self-test results.
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::helper;

#[cfg(target_os = "macos")]
/// `--fgprobe-undo`: drives the *production* `undo_last` against the helper
/// while another app holds the foreground, on the main thread as Tauri does.
///
/// The helper starts with its sample text and an empty undo stack. A ⌘Z that
/// reaches it does nothing visible, so this checks the two observable effects
/// of the production path: the target ends up in front, and the key event was
/// only posted once it was.
pub fn run_undo() -> ! {
    use inkwell_platform as platform;

    use super::SAMPLE;

    let exe = std::env::current_exe().expect("current exe");
    let dir = std::env::temp_dir().join("inkwell-fgprobe-undo");
    let _ = std::fs::create_dir_all(&dir);
    let text = dir.join("target.txt");
    let _ = std::fs::remove_file(&text);

    let mut child = Command::new(exe)
        .arg("--helper-window")
        .arg(&text)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn helper");
    let pid = child.id() as i32;

    let start = Instant::now();
    while !matches!(std::fs::read_to_string(&text), Ok(t) if t == SAMPLE) {
        if start.elapsed() > Duration::from_secs(10) {
            let _ = child.kill();
            let _ = child.wait();
            println!("SETUP FAIL: helper never showed the sample text");
            std::process::exit(2);
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    // Make another app the front one, so undo_last has to hand over to the helper.
    let _ = Command::new("osascript")
        .args(["-e", "tell application \"Finder\" to activate"])
        .status();
    std::thread::sleep(Duration::from_millis(900));
    let front_before = helper::is_frontmost(child.id());

    // === production code, main thread ===
    let context = platform::context_for_process(pid);
    platform::undo_last(&context);

    let front_after = helper::is_frontmost(child.id());
    let _ = child.kill();
    let _ = child.wait();
    println!("frontmost before: {front_before} | after: {front_after}");
    let ok = !front_before && front_after;
    println!("{}", if ok { "ACTIVATE-OK" } else { "ACTIVATE-FAIL" });
    std::process::exit(if ok { 0 } else { 1 });
}

pub fn run() -> ! {
    let exe = std::env::current_exe().expect("current exe");
    let dir = std::env::temp_dir().join("inkwell-fgprobe");
    let _ = std::fs::create_dir_all(&dir);
    let text = dir.join("target.txt");
    let _ = std::fs::remove_file(&text);

    // Same order as selection_checks(): prepare, spawn, then keep yielding.
    helper::prepare_to_yield();
    let mut child = Command::new(exe)
        .arg("--helper-window")
        .arg(&text)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn helper");
    let pid = child.id();
    helper::allow_foreground(pid);

    let start = Instant::now();
    let mut polls = 0u32;
    let verdict = loop {
        if helper::is_frontmost(pid) {
            break format!(
                "FRONTMOST after {:.2}s ({polls} polls)",
                start.elapsed().as_secs_f64()
            );
        }
        if start.elapsed() >= Duration::from_secs(20) {
            break format!(
                "TIMEOUT after {polls} polls; helper text file: {:?}",
                std::fs::read_to_string(&text).ok()
            );
        }
        helper::allow_foreground(pid);
        polls += 1;
        std::thread::sleep(Duration::from_millis(150));
    };
    let _ = child.kill();
    let _ = child.wait();
    println!("{verdict}");
    std::process::exit(if verdict.starts_with("FRONTMOST") {
        0
    } else {
        1
    });
}
