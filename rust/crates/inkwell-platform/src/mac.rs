//! macOS integration: Accessibility API, NSPasteboard rich text and Keychain
//! credentials live in the Tauri layer via the `keyring` crate.

use std::ptr;
use std::thread::sleep;
use std::time::Duration;

use accessibility_sys::{
    __AXUIElement, AXIsProcessTrusted, AXIsProcessTrustedWithOptions,
    AXUIElementCopyAttributeValue, AXUIElementCreateApplication, AXUIElementCreateSystemWide,
    AXUIElementIsAttributeSettable, AXUIElementSetAttributeValue, kAXErrorSuccess,
    kAXTrustedCheckOptionPrompt,
};
use core_foundation::base::{CFRelease, CFRetain, CFTypeID, CFTypeRef, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::CFDictionary;
use core_foundation::string::{CFString, CFStringRef};
use core_foundation_sys::base::CFGetTypeID;
use core_foundation_sys::string::CFStringGetTypeID;
use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{AnyThread, MainThreadMarker, Message};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSApplicationActivationPolicy,
    NSAttributedStringAppKitDocumentFormats, NSAttributedStringDocumentAttributeKey,
    NSAttributedStringDocumentFormats, NSAttributedStringDocumentType,
    NSDocumentTypeDocumentAttribute, NSHTMLTextDocumentType, NSLinkAttributeName, NSPasteboard,
    NSPasteboardItem, NSPasteboardType, NSPasteboardTypeHTML, NSPasteboardTypeRTF,
    NSPasteboardTypeString, NSPasteboardWriting, NSRTFTextDocumentType, NSRunningApplication,
    NSWorkspace,
};
use objc2_foundation::{
    NSArray, NSAttributedString, NSAttributedStringKey, NSData, NSDate, NSDictionary,
    NSMutableAttributedString, NSMutableDictionary, NSRange, NSRunLoop, NSString,
};

use inkwell_core::diff::{DiffKind, segments};

use crate::{AppInfo, SelectionContext};

// MARK: - Accessibility

struct AxElement(*mut __AXUIElement);
unsafe impl Send for AxElement {}

impl AxElement {
    /// Takes ownership of a +1 reference.
    unsafe fn from_owned(pointer: *mut __AXUIElement) -> Self {
        Self(pointer)
    }

    fn retain(&self) -> Self {
        unsafe { CFRetain(self.0 as CFTypeRef) };
        Self(self.0)
    }
}

impl Drop for AxElement {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0 as CFTypeRef) };
        }
    }
}

impl Clone for AxElement {
    fn clone(&self) -> Self {
        self.retain()
    }
}

struct CfOwned(CFTypeRef);

impl Drop for CfOwned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

#[derive(Clone)]
pub(crate) struct Target {
    pid: i32,
    element: Option<AxElement>,
}

fn copy_attribute(element: &AxElement, name: &str) -> Option<CfOwned> {
    let attribute = CFString::new(name);
    let mut value: CFTypeRef = ptr::null();
    let status = unsafe {
        AXUIElementCopyAttributeValue(element.0, attribute.as_concrete_TypeRef(), &mut value)
    };
    if status == kAXErrorSuccess && !value.is_null() {
        Some(CfOwned(value))
    } else {
        None
    }
}

fn string_from_cf(value: CFTypeRef) -> Option<String> {
    if value.is_null() || unsafe { CFGetTypeID(value) } != unsafe { CFStringGetTypeID() } {
        return None;
    }
    let string = unsafe { CFString::wrap_under_get_rule(value as CFStringRef) };
    Some(string.to_string())
}

fn string_attribute(element: &AxElement, name: &str) -> Option<String> {
    copy_attribute(element, name).and_then(|value| string_from_cf(value.0))
}

fn element_from_cf(value: CFTypeRef) -> Option<AxElement> {
    if value.is_null() {
        return None;
    }
    let type_id: CFTypeID = unsafe { accessibility_sys::AXUIElementGetTypeID() };
    if unsafe { CFGetTypeID(value) } != type_id {
        return None;
    }
    Some(unsafe { AxElement::retain_from(value as *mut __AXUIElement) })
}

impl AxElement {
    /// Retains a borrowed element reference.
    unsafe fn retain_from(pointer: *mut __AXUIElement) -> Self {
        unsafe { CFRetain(pointer as CFTypeRef) };
        Self(pointer)
    }
}

fn focused_selection() -> Option<(AxElement, String)> {
    let system = unsafe { AxElement::from_owned(AXUIElementCreateSystemWide()) };
    let focused = copy_attribute(&system, "AXFocusedUIElement")?;
    let element = element_from_cf(focused.0)?;
    let text = string_attribute(&element, "AXSelectedText")?;
    if text.trim().is_empty() {
        return None;
    }
    Some((element, text))
}

fn selected_text(element: &AxElement) -> Option<String> {
    string_attribute(element, "AXSelectedText")
}

fn set_selected_text(element: &AxElement, text: &str) -> bool {
    let attribute = CFString::new("AXSelectedText");
    let mut settable: u8 = 0;
    let check = unsafe {
        AXUIElementIsAttributeSettable(element.0, attribute.as_concrete_TypeRef(), &mut settable)
    };
    if check != kAXErrorSuccess || settable == 0 {
        return false;
    }
    let before = string_attribute(element, "AXValue");
    let selected = selected_text(element);
    let value = CFString::new(text);
    let status = unsafe {
        AXUIElementSetAttributeValue(
            element.0,
            attribute.as_concrete_TypeRef(),
            value.as_CFTypeRef(),
        )
    };
    if status != kAXErrorSuccess {
        return false;
    }
    if selected.as_deref() == Some(text) {
        return true;
    }
    // Some apps report success without changing anything.
    sleep(Duration::from_millis(150));
    if let (Some(before), Some(after)) = (before, string_attribute(element, "AXValue")) {
        return after != before;
    }
    selected_text(element).as_deref() != selected.as_deref()
}

pub fn accessibility_supported() -> bool {
    true
}

pub fn is_accessibility_trusted(prompt: bool) -> bool {
    if !prompt {
        return unsafe { AXIsProcessTrusted() };
    }
    let key = unsafe { CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt) };
    let truth = CFBoolean::true_value();
    let options = CFDictionary::from_CFType_pairs(&[(key.as_CFType(), truth.as_CFType())]);
    unsafe { AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef()) }
}

pub fn open_accessibility_settings() {
    let _ = std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .spawn();
}

// MARK: - Selection capture

pub fn capture_selection() -> Option<SelectionContext> {
    let workspace = NSWorkspace::sharedWorkspace();
    let front = workspace.frontmostApplication()?;
    let pid = front.processIdentifier();
    if pid == std::process::id() as i32 {
        return None;
    }
    let bundle_id = front
        .bundleIdentifier()
        .map(|value| value.to_string())
        .unwrap_or_default();
    let app_name = front
        .localizedName()
        .map(|value| value.to_string())
        .unwrap_or_else(|| bundle_id.clone());

    let found = focused_selection().or_else(|| {
        // Chromium/Electron apps expose their accessibility tree lazily.
        let app = unsafe { AxElement::from_owned(AXUIElementCreateApplication(pid)) };
        let attribute = CFString::new("AXManualAccessibility");
        let truth = CFBoolean::true_value();
        let status = unsafe {
            AXUIElementSetAttributeValue(
                app.0,
                attribute.as_concrete_TypeRef(),
                truth.as_CFTypeRef(),
            )
        };
        if status == kAXErrorSuccess {
            focused_selection()
        } else {
            None
        }
    });

    if let Some((element, text)) = found {
        return Some(SelectionContext {
            original_text: text,
            app_id: bundle_id.clone(),
            app_name,
            target: Target {
                pid,
                element: Some(element),
            },
        });
    }

    copy_selection(|pasteboard| {
        unsafe { pasteboard.stringForType(NSPasteboardTypeString) }.map(|value| value.to_string())
    })
    .map(|text| text.trim().to_string())
    .filter(|text| !text.is_empty())
    .map(|text| SelectionContext {
        original_text: text,
        app_id: bundle_id.clone(),
        app_name: app_name.clone(),
        target: Target { pid, element: None },
    })
}

/// Presses ⌘C, reads the pasteboard with `read`, then restores it.
fn copy_selection<T>(read: impl FnOnce(&NSPasteboard) -> Option<T>) -> Option<T> {
    let pasteboard = NSPasteboard::generalPasteboard();
    let snapshot = snapshot_pasteboard(&pasteboard);
    let change_count = pasteboard.changeCount();
    post_command_key(8); // C
    for _ in 0..20 {
        sleep(Duration::from_millis(20));
        if pasteboard.changeCount() != change_count {
            break;
        }
    }
    if pasteboard.changeCount() == change_count {
        return None;
    }
    let value = read(&pasteboard);
    restore_pasteboard(&pasteboard, &snapshot);
    value
}

fn snapshot_pasteboard(pasteboard: &NSPasteboard) -> Vec<Vec<(Retained<NSString>, Vec<u8>)>> {
    let mut items = Vec::new();
    let Some(pasteboard_items) = pasteboard.pasteboardItems() else {
        return items;
    };
    for item in pasteboard_items.iter() {
        let mut entries = Vec::new();
        for kind in item.types().iter() {
            if let Some(data) = item.dataForType(&kind) {
                entries.push((kind.clone(), data.to_vec()));
            }
        }
        if !entries.is_empty() {
            items.push(entries);
        }
    }
    items
}

fn restore_pasteboard(pasteboard: &NSPasteboard, snapshot: &[Vec<(Retained<NSString>, Vec<u8>)>]) {
    pasteboard.clearContents();
    if snapshot.is_empty() {
        return;
    }
    let mut objects: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = Vec::new();
    for entries in snapshot {
        let item = NSPasteboardItem::new();
        for (kind, bytes) in entries {
            let data = NSData::with_bytes(bytes);
            item.setData_forType(&data, kind);
        }
        objects.push(ProtocolObject::from_retained(item));
    }
    let array = NSArray::from_retained_slice(&objects);
    pasteboard.writeObjects(&array);
}

fn post_command_key(key_code: u16) {
    let Ok(source) = CGEventSource::new(CGEventSourceStateID::HIDSystemState) else {
        return;
    };
    let Ok(down) = CGEvent::new_keyboard_event(source.clone(), key_code, true) else {
        return;
    };
    let Ok(up) = CGEvent::new_keyboard_event(source, key_code, false) else {
        return;
    };
    down.set_flags(CGEventFlags::CGEventFlagCommand);
    up.set_flags(CGEventFlags::CGEventFlagCommand);
    down.post(CGEventTapLocation::HID);
    up.post(CGEventTapLocation::HID);
}

// MARK: - Plain clipboard helpers

pub fn copy_to_clipboard(text: &str) {
    let pasteboard = NSPasteboard::generalPasteboard();
    pasteboard.clearContents();
    let string = NSString::from_str(text);
    pasteboard.setString_forType(&string, unsafe { NSPasteboardTypeString });
}

pub fn read_clipboard_text() -> Option<String> {
    let pasteboard = NSPasteboard::generalPasteboard();
    unsafe { pasteboard.stringForType(NSPasteboardTypeString) }.map(|value| value.to_string())
}

// MARK: - Replacing the selection

pub fn replace_selection(
    context: &SelectionContext,
    text: &str,
    keep_formatting: bool,
) -> Result<(), String> {
    let pid = context.target.pid;
    let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) else {
        copy_to_clipboard(text);
        return Err(
            "The app you were writing in has closed. The result was copied to your clipboard."
                .into(),
        );
    };

    activate(&app);
    // Give the handoff up to 110ms to land, returning as soon as it has.
    wait_while_pumping(110, || frontmost_pid() == Some(pid));

    // Formatted text has to be pasted; plain text goes through Accessibility.
    if keep_formatting && paste_formatted(text, context) {
        return Ok(());
    }

    // 1. Accessibility on the freshly focused selection, if it still matches.
    if let Some((element, current)) = focused_selection()
        && current == context.original_text
        && set_selected_text(&element, text)
    {
        return Ok(());
    }

    // 2. Accessibility on the element captured when the shortcut was pressed.
    if let Some(element) = &context.target.element
        && set_selected_text(element, text)
    {
        return Ok(());
    }

    // 3. Fallback: paste the result over the selection through the clipboard.
    if paste_plain(text, pid) {
        return Ok(());
    }

    copy_to_clipboard(text);
    Err("Inkwell couldn't write into that app. The result was copied to your clipboard, so you can paste it manually.".into())
}

fn frontmost_pid() -> Option<i32> {
    let workspace = NSWorkspace::sharedWorkspace();
    let front = workspace.frontmostApplication()?;
    Some(front.processIdentifier())
}

/// Brings another app to the front. Cooperative activation replaces the
/// deprecated "ignore other apps" flag: macOS 14 ignores that flag anyway.
fn activate(app: &NSRunningApplication) {
    if let Some(mtm) = MainThreadMarker::new() {
        NSApplication::sharedApplication(mtm).yieldActivationToApplication(app);
    }
    app.activateWithOptions(NSApplicationActivationOptions::empty());
}

/// Waits for about `millis` while keeping the main run loop running.
///
/// The activation request made by [`activate`] is delivered by this process's
/// own main run loop. A blocking `thread::sleep` right after it freezes that
/// loop, so the request sits undelivered until the sleep is over and any
/// "is the target in front yet?" check made straight afterwards reads stale
/// state. Servicing the loop here lets the handoff land inside the wait.
/// Returns early once `done` holds. Must be called on the main thread.
fn wait_while_pumping(millis: u64, done: impl Fn() -> bool) {
    let deadline = Duration::from_millis(millis);
    let start = std::time::Instant::now();
    let step = Duration::from_millis(10);
    while !done() {
        let remaining = deadline.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            return;
        }
        let slice = remaining.min(step).as_secs_f64();
        if MainThreadMarker::new().is_none() {
            // Off the main thread the main loop can't be serviced here.
            sleep(step);
            continue;
        }
        NSRunLoop::mainRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(slice));
    }
}

fn paste_plain(text: &str, target_pid: i32) -> bool {
    if frontmost_pid() != Some(target_pid) {
        return false;
    }
    let pasteboard = NSPasteboard::generalPasteboard();
    let snapshot = snapshot_pasteboard(&pasteboard);
    pasteboard.clearContents();
    let string = NSString::from_str(text);
    pasteboard.setString_forType(&string, unsafe { NSPasteboardTypeString });
    post_command_key(9); // V
    sleep(Duration::from_millis(350));
    restore_pasteboard(&pasteboard, &snapshot);
    true
}

fn paste_formatted(text: &str, context: &SelectionContext) -> bool {
    if frontmost_pid() != Some(context.target.pid) {
        return false;
    }
    let rich = match copy_selection(read_rich_text) {
        Some(rich) => rich,
        None => return false,
    };
    let words_match = words(&rich.string().to_string()) == words(&context.original_text);
    if !words_match || !has_mixed_formatting(&rich) {
        return false;
    }
    let Some(result) = apply_rich_edit(text, &rich) else {
        return false;
    };
    let result_string = result.string();

    let pasteboard = NSPasteboard::generalPasteboard();
    let snapshot = snapshot_pasteboard(&pasteboard);
    let item = NSPasteboardItem::new();
    item.setString_forType(&result_string, unsafe { NSPasteboardTypeString });
    let range = NSRange::new(0, result.length());
    if let Some(data) = attributed_data(&result, range, unsafe { NSRTFTextDocumentType }) {
        item.setData_forType(&data, unsafe { NSPasteboardTypeRTF });
    }
    if let Some(data) = attributed_data(&result, range, unsafe { NSHTMLTextDocumentType }) {
        item.setData_forType(&data, unsafe { NSPasteboardTypeHTML });
    }
    pasteboard.clearContents();
    let objects = [ProtocolObject::from_retained(item.clone())];
    let array = NSArray::from_retained_slice(&objects);
    pasteboard.writeObjects(&array);
    post_command_key(9); // V
    sleep(Duration::from_millis(350));
    restore_pasteboard(&pasteboard, &snapshot);
    true
}

fn read_rich_text(pasteboard: &NSPasteboard) -> Option<Retained<NSAttributedString>> {
    let rtf_type: &NSPasteboardType = unsafe { NSPasteboardTypeRTF };
    if let Some(data) = pasteboard.dataForType(rtf_type)
        && let Some(text) = unsafe {
            NSAttributedString::initWithRTF_documentAttributes(
                NSAttributedString::alloc(),
                &data,
                None,
            )
        }
    {
        return Some(text);
    }
    let html_type: &NSPasteboardType = unsafe { NSPasteboardTypeHTML };
    if let Some(data) = pasteboard.dataForType(html_type)
        && let Some(text) = unsafe {
            NSAttributedString::initWithHTML_documentAttributes(
                NSAttributedString::alloc(),
                &data,
                None,
            )
        }
    {
        return Some(text);
    }
    None
}

fn words(text: &str) -> Vec<&str> {
    text.split_whitespace().collect()
}

fn has_mixed_formatting(text: &NSAttributedString) -> bool {
    let length = text.length();
    if length == 0 {
        return false;
    }
    let mut runs = 0usize;
    let mut has_link = false;
    let mut location = 0usize;
    while location < length {
        let mut effective = NSRange::new(0, 0);
        let attributes = unsafe {
            text.attributesAtIndex_longestEffectiveRange_inRange(
                location,
                &mut effective,
                NSRange::new(0, length),
            )
        };
        runs += 1;
        if attributes
            .objectForKey(unsafe { NSLinkAttributeName })
            .is_some()
        {
            has_link = true;
        }
        if effective.length == 0 {
            break;
        }
        location = effective.location + effective.length;
    }
    runs > 1 || has_link
}

fn attributed_data(
    text: &NSAttributedString,
    range: NSRange,
    document_type: &NSAttributedStringDocumentType,
) -> Option<Retained<NSData>> {
    let attributes: Retained<
        NSMutableDictionary<NSAttributedStringDocumentAttributeKey, AnyObject>,
    > = NSMutableDictionary::new();
    attributes.insert(
        unsafe { NSDocumentTypeDocumentAttribute },
        any_object(document_type),
    );
    unsafe { text.dataFromRange_documentAttributes_error(range, &attributes) }.ok()
}

fn any_object<T: Message>(object: &T) -> &AnyObject {
    // Every Objective-C object shares the same layout (an isa pointer).
    unsafe { &*(object as *const T as *const AnyObject) }
}

/// Applies edits to `original`, keeping formatting on unchanged words.
/// Replaced words take the formatting of the words they replace.
fn apply_rich_edit(
    edited: &str,
    original: &NSAttributedString,
) -> Option<Retained<NSAttributedString>> {
    let original_string = original.string().to_string();
    let output = NSMutableAttributedString::new();
    let mut location = 0usize;
    let mut replaced: Option<Retained<NSDictionary<NSAttributedStringKey, AnyObject>>> = None;

    for segment in segments(&original_string, edited) {
        let length = segment.text.encode_utf16().count();
        match segment.kind {
            DiffKind::Same => {
                if location + length > original.length() {
                    return None;
                }
                let piece = original.attributedSubstringFromRange(NSRange::new(location, length));
                output.appendAttributedString(&piece);
                location += length;
                replaced = None;
            }
            DiffKind::Removed => {
                if location >= original.length() {
                    return None;
                }
                let mut effective = NSRange::new(0, 0);
                replaced = Some(unsafe {
                    original.attributesAtIndex_longestEffectiveRange_inRange(
                        location,
                        &mut effective,
                        NSRange::new(0, original.length()),
                    )
                });
                location += length;
            }
            DiffKind::Added => {
                let text = NSString::from_str(&segment.text);
                let piece = if let Some(attributes) = &replaced {
                    unsafe {
                        NSAttributedString::initWithString_attributes(
                            NSAttributedString::alloc(),
                            &text,
                            Some(attributes),
                        )
                    }
                } else if original.length() > 0 {
                    let mut effective = NSRange::new(0, 0);
                    let attributes = unsafe {
                        original.attributesAtIndex_longestEffectiveRange_inRange(
                            location.saturating_sub(1),
                            &mut effective,
                            NSRange::new(0, original.length()),
                        )
                    };
                    let piece = unsafe {
                        NSMutableAttributedString::initWithString_attributes(
                            NSMutableAttributedString::alloc(),
                            &text,
                            Some(&attributes),
                        )
                    };
                    piece.removeAttribute_range(
                        unsafe { NSLinkAttributeName },
                        NSRange::new(0, piece.length()),
                    );
                    piece.into_super()
                } else {
                    NSAttributedString::from_nsstring(&text)
                };
                output.appendAttributedString(&piece);
            }
        }
    }
    Some(output.into_super())
}

/// Sends ⌘Z to the app, undoing the replacement unless more was typed since.
/// Builds a context that names a process but no accessibility element.
///
/// Only the process-targeted operations (`undo_last`) work with it. It exists
/// so the desktop self-test can exercise those operations against a helper
/// window without going through selection capture.
#[doc(hidden)]
pub fn context_for_process(pid: i32) -> SelectionContext {
    SelectionContext {
        original_text: String::new(),
        app_id: String::new(),
        app_name: String::new(),
        target: Target { pid, element: None },
    }
}

pub fn undo_last(context: &SelectionContext) {
    let pid = context.target.pid;
    let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) else {
        return;
    };
    activate(&app);
    wait_while_pumping(200, || frontmost_pid() == Some(pid));
    if frontmost_pid() == Some(pid) {
        post_command_key(6); // Z
    }
}

// MARK: - Running apps

pub fn running_apps() -> Vec<AppInfo> {
    let workspace = NSWorkspace::sharedWorkspace();
    let own_pid = std::process::id() as i32;
    let mut apps: Vec<AppInfo> = Vec::new();
    for app in workspace.runningApplications().iter() {
        if app.activationPolicy() != NSApplicationActivationPolicy::Regular {
            continue;
        }
        if app.processIdentifier() == own_pid {
            continue;
        }
        let Some(bundle_id) = app.bundleIdentifier() else {
            continue;
        };
        let app_id = bundle_id.to_string();
        if apps.iter().any(|existing| existing.app_id == app_id) {
            continue;
        }
        let app_name = app
            .localizedName()
            .map(|name| name.to_string())
            .unwrap_or_else(|| app_id.clone());
        apps.push(AppInfo { app_id, app_name });
    }
    apps.sort_by_key(|a| a.app_name.to_lowercase());
    apps
}
