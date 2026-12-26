//! Windows integration: Clipboard API, CF_HTML merging and simulated input.
//! Credentials are stored in Windows Credential Manager by the Tauri layer.

use std::thread::sleep;
use std::time::Duration;

use inkwell_core::html_merge;
use sysinfo::{Pid, ProcessRefreshKind, RefreshKind, System};
use windows_sys::Win32::Foundation::{GlobalFree, HGLOBAL, HWND, POINT};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, KEYEVENTF_KEYUP, VK_CONTROL, VK_MENU, VK_SHIFT, keybd_event,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, IsWindow, SetForegroundWindow,
};

use crate::{AppInfo, SelectionContext};

const CF_UNICODETEXT: u32 = 13;
const CF_BITMAP: u32 = 2;
const CF_METAFILEPICT: u32 = 3;
const CF_PALETTE: u32 = 9;
const CF_ENHMETAFILE: u32 = 14;
const CF_OWNERDISPLAY: u32 = 0x0080;
const CF_DSPBITMAP: u32 = 0x0082;
const CF_DSPMETAFILEPICT: u32 = 0x0083;
const CF_DSPENHMETAFILE: u32 = 0x008E;
const LEFT_WIN: i32 = 0x5B;
const RIGHT_WIN: i32 = 0x5C;

/// Ctrl+C interrupts the running program in terminals when nothing is selected.
const TERMINALS: [&str; 8] = [
    "windowsterminal",
    "cmd",
    "powershell",
    "pwsh",
    "conhost",
    "mintty",
    "wezterm-gui",
    "alacritty",
];

#[derive(Clone)]
pub(crate) struct Target {
    window: isize,
    process: String,
}

fn hwnd(target: &Target) -> HWND {
    target.window as HWND
}

pub fn accessibility_supported() -> bool {
    false
}

pub fn is_accessibility_trusted(_prompt: bool) -> bool {
    true
}

pub fn open_accessibility_settings() {}

// MARK: - Process names

fn process_name(pid: u32) -> String {
    let mut system = System::new_with_specifics(
        RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing()),
    );
    system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&[Pid::from_u32(pid)]),
        true,
        ProcessRefreshKind::nothing(),
    );
    system
        .process(Pid::from_u32(pid))
        .map(|process| process.name().to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

pub fn running_apps() -> Vec<AppInfo> {
    let mut system = System::new_with_specifics(
        RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing()),
    );
    system.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    let own = std::process::id();
    let mut apps: Vec<AppInfo> = Vec::new();
    for (pid, process) in system.processes() {
        if pid.as_u32() == own {
            continue;
        }
        let name = process.name().to_string_lossy().to_string();
        if name.is_empty() {
            continue;
        }
        let app_id = name.to_lowercase();
        if apps.iter().any(|existing| existing.app_id == app_id) {
            continue;
        }
        apps.push(AppInfo {
            app_id,
            app_name: name,
        });
    }
    apps.sort_by(|a, b| a.app_name.to_lowercase().cmp(&b.app_name.to_lowercase()));
    apps
}

// MARK: - Clipboard primitives

fn with_clipboard<T>(operation: impl FnOnce() -> T) -> Option<T> {
    for _ in 0..8 {
        let opened = unsafe { OpenClipboard(std::ptr::null_mut()) };
        if opened != 0 {
            let value = operation();
            unsafe { CloseClipboard() };
            return Some(value);
        }
        sleep(Duration::from_millis(25));
    }
    None
}

fn retry<T>(operation: impl Fn() -> Option<T>) -> Option<T> {
    for _ in 0..8 {
        if let Some(value) = operation() {
            return Some(value);
        }
        sleep(Duration::from_millis(25));
    }
    None
}

fn global_bytes(handle: HGLOBAL) -> Option<Vec<u8>> {
    if handle.is_null() {
        return None;
    }
    unsafe {
        let size = GlobalSize(handle);
        let pointer = GlobalLock(handle) as *const u8;
        if pointer.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(pointer, size).to_vec();
        GlobalUnlock(handle);
        Some(bytes)
    }
}

fn hglobal_from_bytes(bytes: &[u8]) -> Option<HGLOBAL> {
    unsafe {
        let handle = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1));
        if handle.is_null() {
            return None;
        }
        let pointer = GlobalLock(handle) as *mut u8;
        if pointer.is_null() {
            GlobalFree(handle);
            return None;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer, bytes.len());
        GlobalUnlock(handle);
        Some(handle)
    }
}

fn wide_bytes(text: &str) -> Vec<u8> {
    let mut units: Vec<u16> = text.encode_utf16().collect();
    units.push(0);
    let mut bytes = Vec::with_capacity(units.len() * 2);
    for unit in units {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

fn read_unicode(handle: HGLOBAL) -> Option<String> {
    let bytes = global_bytes(handle)?;
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|unit| *unit != 0)
        .collect();
    Some(String::from_utf16_lossy(&units))
}

fn html_format() -> u32 {
    let name: Vec<u16> = "HTML Format\0".encode_utf16().collect();
    unsafe { RegisterClipboardFormatW(name.as_ptr()) }
}

fn clipboard_format_skipped(format: u32) -> bool {
    matches!(
        format,
        CF_BITMAP
            | CF_METAFILEPICT
            | CF_PALETTE
            | CF_ENHMETAFILE
            | CF_OWNERDISPLAY
            | CF_DSPBITMAP
            | CF_DSPMETAFILEPICT
            | CF_DSPENHMETAFILE
    )
}

/// Copies every HGLOBAL-backed clipboard format so it can be put back later.
fn snapshot() -> Option<Vec<(u32, Vec<u8>)>> {
    retry(|| {
        with_clipboard(|| {
            let mut entries = Vec::new();
            let mut format = 0u32;
            loop {
                format = unsafe { EnumClipboardFormats(format) };
                if format == 0 {
                    break;
                }
                if clipboard_format_skipped(format) {
                    continue;
                }
                let handle = unsafe { GetClipboardData(format) } as HGLOBAL;
                if let Some(bytes) = global_bytes(handle) {
                    entries.push((format, bytes));
                }
            }
            entries
        })
    })
}

fn restore(saved: &[(u32, Vec<u8>)]) {
    retry(|| {
        with_clipboard(|| {
            unsafe { EmptyClipboard() };
            for (format, bytes) in saved {
                if let Some(handle) = hglobal_from_bytes(bytes) {
                    let result = unsafe { SetClipboardData(*format, handle as _) };
                    if result.is_null() {
                        unsafe { GlobalFree(handle) };
                    }
                }
            }
            true
        })
        .filter(|ok| *ok)
    });
}

fn write_bytes(formats: &[(u32, Vec<u8>)]) -> bool {
    retry(|| {
        with_clipboard(|| {
            unsafe { EmptyClipboard() };
            let mut all_ok = true;
            for (format, bytes) in formats {
                if let Some(handle) = hglobal_from_bytes(bytes) {
                    let result = unsafe { SetClipboardData(*format, handle as _) };
                    if result.is_null() {
                        unsafe { GlobalFree(handle) };
                        all_ok = false;
                    }
                } else {
                    all_ok = false;
                }
            }
            all_ok
        })
        .filter(|ok| *ok)
    })
    .is_some()
}

fn clipboard_text() -> Option<String> {
    retry(|| {
        with_clipboard(|| {
            let handle = unsafe { GetClipboardData(CF_UNICODETEXT) } as HGLOBAL;
            read_unicode(handle)
        })
        .flatten()
    })
}

fn set_plain_clipboard(text: &str) -> bool {
    write_bytes(&[(CF_UNICODETEXT, wide_bytes(text))])
}

fn set_rich_clipboard(plain: &str, html: &str) -> bool {
    let mut html_bytes: Vec<u8> = html.as_bytes().to_vec();
    html_bytes.push(0);
    write_bytes(&[
        (CF_UNICODETEXT, wide_bytes(plain)),
        (html_format(), html_bytes),
    ])
}

pub fn copy_to_clipboard(text: &str) {
    set_plain_clipboard(text);
}

pub fn read_clipboard_text() -> Option<String> {
    clipboard_text()
}

// MARK: - Keyboard

fn wait_modifiers_released() {
    let keys = [
        VK_CONTROL as i32,
        VK_MENU as i32,
        VK_SHIFT as i32,
        LEFT_WIN,
        RIGHT_WIN,
    ];
    for _ in 0..100 {
        let held = keys
            .iter()
            .any(|key| (unsafe { GetAsyncKeyState(*key) } as u16 & 0x8000) != 0);
        if !held {
            break;
        }
        sleep(Duration::from_millis(20));
    }
}

fn send_ctrl(letter: u8) {
    unsafe {
        keybd_event(VK_CONTROL as u8, 0, 0, 0);
        keybd_event(letter, 0, 0, 0);
        keybd_event(letter, 0, KEYEVENTF_KEYUP, 0);
        keybd_event(VK_CONTROL as u8, 0, KEYEVENTF_KEYUP, 0);
    }
}

// MARK: - Capture and replace

pub fn capture_selection() -> Option<SelectionContext> {
    let window = unsafe { GetForegroundWindow() };
    if window.is_null() {
        return None;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    if pid == 0 || pid == std::process::id() {
        return None;
    }
    let process = process_name(pid);
    let mut text = copy_selection(clipboard_text);
    if text.as_deref().map(str::trim).unwrap_or("").is_empty()
        && !TERMINALS.contains(&process.as_str())
    {
        text = None;
    }
    let text = text.filter(|value| !value.trim().is_empty())?;
    Some(SelectionContext {
        original_text: text,
        app_id: process.clone(),
        app_name: process.clone(),
        target: Target {
            window: window as isize,
            process,
        },
    })
}

/// Presses Ctrl+C, reads the clipboard with `read`, then restores it.
fn copy_selection(mut read: impl FnMut() -> Option<String>) -> Option<String> {
    wait_modifiers_released();
    let saved = snapshot();
    let sequence = unsafe { GetClipboardSequenceNumber() };
    send_ctrl(b'C');
    for _ in 0..20 {
        if unsafe { GetClipboardSequenceNumber() } != sequence {
            break;
        }
        sleep(Duration::from_millis(20));
    }
    if unsafe { GetClipboardSequenceNumber() } == sequence {
        return None;
    }
    sleep(Duration::from_millis(30));
    let mut text = None;
    for _ in 0..8 {
        if let Some(value) = read() {
            text = Some(value);
            break;
        }
        sleep(Duration::from_millis(25));
    }
    match &saved {
        Some(entries) => restore(entries),
        None => {
            let _ = with_clipboard(|| unsafe { EmptyClipboard() });
        }
    }
    text
}

pub fn replace_selection(
    context: &SelectionContext,
    text: &str,
    keep_formatting: bool,
) -> Result<(), String> {
    wait_modifiers_released();
    let window = hwnd(&context.target);
    if unsafe { IsWindow(window) } == 0 {
        copy_to_clipboard(text);
        return Err(
            "The app you were writing in has closed. The result was copied to your clipboard."
                .into(),
        );
    }
    unsafe { SetForegroundWindow(window) };
    sleep(Duration::from_millis(150));
    if unsafe { GetForegroundWindow() } != window {
        copy_to_clipboard(text);
        return Err(
            "Inkwell couldn't switch back to that app. The result was copied to your clipboard."
                .into(),
        );
    }

    let plain = text.replace("\r\n", "\n").replace('\n', "\r\n");
    let html = if keep_formatting && !TERMINALS.contains(&context.target.process.as_str()) {
        formatted(context, text)
    } else {
        None
    };
    let saved = snapshot();
    let written = match &html {
        Some(html) => set_rich_clipboard(&plain, html),
        None => set_plain_clipboard(&plain),
    };
    if !written {
        copy_to_clipboard(text);
        return Err(
            "Inkwell couldn't access the clipboard. The result was copied there instead.".into(),
        );
    }
    send_ctrl(b'V');
    // Give the app time to read the clipboard before restoring it.
    sleep(Duration::from_millis(500));
    match &saved {
        Some(entries) => restore(entries),
        None => {
            let _ = with_clipboard(|| unsafe { EmptyClipboard() });
        }
    }
    Ok(())
}

/// The new text with the selection's formatting, if it has any.
fn formatted(context: &SelectionContext, text: &str) -> Option<String> {
    let format = html_format();
    let copied = copy_selection(|| {
        with_clipboard(|| {
            let handle = unsafe { GetClipboardData(format) } as HGLOBAL;
            let bytes = global_bytes(handle)?;
            let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
            Some(String::from_utf8_lossy(&bytes[..end]).into_owned())
        })
        .flatten()
    })?;
    let fragment = html_merge::fragment(&copied)?;
    let merged = html_merge::apply(fragment, &context.original_text, text)?;
    Some(html_merge::clipboard_value(&merged))
}

/// Undoes the last edit in the app, which is the replacement unless more was typed.
pub fn undo_last(context: &SelectionContext) {
    let window = hwnd(&context.target);
    if unsafe { IsWindow(window) } == 0 {
        return;
    }
    unsafe { SetForegroundWindow(window) };
    sleep(Duration::from_millis(200));
    if unsafe { GetForegroundWindow() } == window {
        send_ctrl(b'Z');
    }
}

#[allow(dead_code)]
fn cursor_position() -> Option<(i32, i32)> {
    let mut point = POINT { x: 0, y: 0 };
    let ok = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut point) };
    (ok != 0).then_some((point.x, point.y))
}
