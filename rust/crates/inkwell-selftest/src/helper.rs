//! A small native window used as the "other app" during the self-test. It
//! opens with the sample sentence selected and mirrors its text to a file so
//! the driver process can see what Inkwell's capture/replace/undo did.

/// The sentence shown selected in the helper window.
pub const SAMPLE: &str = "i has two cat";

/// Starts the helper window. Never returns.
pub fn run(path: &str) -> ! {
    imp::run(path)
}

/// Lets the helper process take the foreground (Windows only).
#[cfg(target_os = "windows")]
pub fn allow_foreground(pid: u32) {
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(pid);
    }
}

/// On macOS, activation is cooperative: the helper can only come to the front
/// if the app that currently holds the foreground hands it over. The driver
/// therefore runs an `NSApplication` of its own (no dock icon) and yields the
/// active status to the helper, the way macOS 14 and later expect.
#[cfg(target_os = "macos")]
pub fn allow_foreground(pid: u32) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationOptions, NSRunningApplication};
    use objc2_foundation::{NSDate, NSRunLoop};
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    if let Some(helper) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32)
    {
        app.yieldActivationToApplication(&helper);
        helper.activateWithOptions(NSApplicationActivationOptions::empty());
    }
    // The yield is a request that this process's own main run loop has to
    // deliver to the window server. Servicing the loop here is what makes the
    // handoff take effect; without it the request sits undelivered while the
    // caller sleeps and the helper never comes forward.
    NSRunLoop::mainRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.05));
}

/// Prepares the driver to hand the foreground to the helper. Call once, on the
/// main thread, before the helper starts.
///
/// Creates the driver's `NSApplication` (no dock icon) so that
/// [`allow_foreground`] has an application to yield from.
#[cfg(target_os = "macos")]
pub fn prepare_to_yield() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.finishLaunching();
}

#[cfg(not(target_os = "macos"))]
pub fn prepare_to_yield() {}

/// Whether the given process currently owns the frontmost window.
#[cfg(target_os = "windows")]
pub fn is_frontmost(pid: u32) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return false;
        }
        let mut foreground = 0u32;
        GetWindowThreadProcessId(hwnd, &mut foreground);
        foreground == pid
    }
}

#[cfg(target_os = "macos")]
pub fn is_frontmost(pid: u32) -> bool {
    use objc2_app_kit::NSWorkspace;
    let workspace = NSWorkspace::sharedWorkspace();
    let front = workspace.frontmostApplication();
    front
        .map(|app| app.processIdentifier() == pid as i32)
        .unwrap_or(false)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn is_frontmost(_pid: u32) -> bool {
    false
}

#[cfg(target_os = "macos")]
mod imp {
    use std::cell::RefCell;

    use objc2::rc::Retained;
    use objc2::runtime::ProtocolObject;
    use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSBackingStoreType,
        NSMenu, NSMenuItem, NSTextDelegate, NSTextView, NSTextViewDelegate, NSView, NSWindow,
        NSWindowStyleMask,
    };
    use objc2_foundation::{
        NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
    };

    use super::SAMPLE;

    struct DelegateIvars {
        path: String,
        window: RefCell<Option<Retained<NSWindow>>>,
        view: RefCell<Option<Retained<NSTextView>>>,
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "InkwellSelfTestDelegate"]
        #[ivars = DelegateIvars]
        struct TextDelegate;

        unsafe impl NSObjectProtocol for TextDelegate {}

        unsafe impl NSTextDelegate for TextDelegate {
            #[unsafe(method(textDidChange:))]
            fn text_did_change(&self, _notification: &NSNotification) {
                if let Some(view) = self.ivars().view.borrow().as_ref() {
                    let text = view.string().to_string();
                    let _ = std::fs::write(&self.ivars().path, text);
                }
            }
        }

        unsafe impl NSTextViewDelegate for TextDelegate {}

        unsafe impl NSApplicationDelegate for TextDelegate {
            #[unsafe(method(applicationDidFinishLaunching:))]
            fn did_finish_launching(&self, _notification: &NSNotification) {
                let Some(mtm) = MainThreadMarker::new() else {
                    return;
                };
                if let Some(window) = self.ivars().window.borrow().as_ref() {
                    if let Some(view) = self.ivars().view.borrow().as_ref() {
                        window.makeFirstResponder(Some(view));
                        unsafe { view.selectAll(None) };
                    }
                    window.makeKeyAndOrderFront(None);
                }
                NSApplication::sharedApplication(mtm).activate();
                // Activation is cooperative on macOS 14 and later, so the
                // first request can arrive before the driver has yielded. Keep
                // asking until the window is really in front.
                request_activation(mtm);
            }
        }
    );

    /// Polls `activate` until this process is frontmost, like an app that was
    /// just opened. Gives up after a while so a stuck test still finishes.
    fn request_activation(mtm: MainThreadMarker) {
        use objc2_app_kit::NSWorkspace;
        use objc2_foundation::{NSComparisonResult, NSDate, NSRunLoop};

        let app = NSApplication::sharedApplication(mtm);
        let deadline = NSDate::dateWithTimeIntervalSinceNow(15.0);
        loop {
            if NSWorkspace::sharedWorkspace()
                .frontmostApplication()
                .is_some_and(|front| front.processIdentifier() == std::process::id() as i32)
            {
                return;
            }
            if deadline.compare(&NSDate::now()) != NSComparisonResult::Ascending {
                return;
            }
            app.activate();
            // Let the run loop deliver the window and activation events.
            NSRunLoop::mainRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.1));
        }
    }

    fn edit_menu(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
        let item = NSMenuItem::new(mtm);
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("Edit"));
        for (title, action, key) in [
            ("Undo", sel!(undo:), "z"),
            ("Redo", sel!(redo:), "Z"),
            ("Cut", sel!(cut:), "x"),
            ("Copy", sel!(copy:), "c"),
            ("Paste", sel!(paste:), "v"),
            ("Select All", sel!(selectAll:), "a"),
        ] {
            let entry = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(title),
                    Some(action),
                    &NSString::from_str(key),
                )
            };
            menu.addItem(&entry);
        }
        item.setSubmenu(Some(&menu));
        item
    }

    pub fn run(path: &str) -> ! {
        let Some(mtm) = MainThreadMarker::new() else {
            eprintln!("helper window must start on the main thread");
            std::process::exit(2);
        };
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);

        let main_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("Main"));
        main_menu.addItem(&edit_menu(mtm));
        app.setMainMenu(Some(&main_menu));

        let frame = NSRect::new(NSPoint::new(240.0, 240.0), NSSize::new(460.0, 240.0));
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable;
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                frame,
                style,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        window.setTitle(&NSString::from_str("Inkwell test"));
        unsafe { window.setReleasedWhenClosed(false) };

        let content: Retained<NSView> = window.contentView().expect("window content view");
        let bounds = content.bounds();
        let inset = 14.0;
        let view = NSTextView::initWithFrame(
            NSTextView::alloc(mtm),
            NSRect::new(
                NSPoint::new(inset, inset),
                NSSize::new(
                    bounds.size.width - inset * 2.0,
                    bounds.size.height - inset * 2.0,
                ),
            ),
        );
        view.setEditable(true);
        view.setRichText(false);
        view.setAllowsUndo(true);
        view.setString(&NSString::from_str(SAMPLE));
        content.addSubview(&view);

        let delegate = TextDelegate::alloc(mtm).set_ivars(DelegateIvars {
            path: path.to_string(),
            window: RefCell::new(Some(window.clone())),
            view: RefCell::new(Some(view.clone())),
        });
        let delegate: Retained<TextDelegate> = unsafe { msg_send![super(delegate), init] };
        view.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

        // Let the driver know the window has its text even before AppKit runs.
        let _ = std::fs::write(path, SAMPLE);

        window.makeFirstResponder(Some(&view));
        window.center();
        window.makeKeyAndOrderFront(None);
        app.activate();
        unsafe { view.selectAll(None) };
        app.run();

        drop(delegate);
        std::process::exit(0);
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};

    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Controls::{EM_CANUNDO, EM_SETSEL};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{SetFocus, VK_Z};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CS_HREDRAW, CS_VREDRAW, CallWindowProcW, CreateWindowExW, DefWindowProcW, DispatchMessageW,
        EN_CHANGE, ES_AUTOVSCROLL, ES_MULTILINE, ES_WANTRETURN, GWLP_WNDPROC, GetForegroundWindow,
        GetMessageW, GetWindowTextLengthW, GetWindowTextW, IDC_ARROW, KillTimer, LoadCursorW, MSG,
        PostQuitMessage, RegisterClassExW, SW_SHOW, SendMessageW, SetForegroundWindow, SetTimer,
        SetWindowLongPtrW, ShowWindow, TranslateMessage, WM_COMMAND, WM_CREATE, WM_DESTROY,
        WM_SETFOCUS, WM_TIMER, WNDCLASSEXW, WS_BORDER, WS_CHILD, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
        WS_VSCROLL,
    };

    use super::SAMPLE;

    static OUTPUT: OnceLock<String> = OnceLock::new();
    static EDIT: AtomicIsize = AtomicIsize::new(0);
    static ORIGINAL_EDIT_PROC: AtomicIsize = AtomicIsize::new(0);
    static TICKS: AtomicU32 = AtomicU32::new(0);
    static SELECTED: AtomicU32 = AtomicU32::new(0);
    /// 1 once Z was released while the control still had something to undo,
    /// 2 if it had nothing, 0 if the keystroke never arrived.
    static UNDO_STATE: AtomicU32 = AtomicU32::new(0);

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn edit_text(edit: HWND) -> String {
        let length = unsafe { GetWindowTextLengthW(edit) };
        if length <= 0 {
            return String::new();
        }
        let mut buffer = vec![0u16; length as usize + 1];
        let copied = unsafe { GetWindowTextW(edit, buffer.as_mut_ptr(), buffer.len() as i32) };
        String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
    }

    fn write_output() {
        let edit = EDIT.load(Ordering::SeqCst) as HWND;
        if let Some(path) = OUTPUT.get() {
            let _ = std::fs::write(path, edit_text(edit));
        }
    }

    /// Records what the edit control saw when Z was released, next to the text
    /// file, so a failed self-test can say whether the keystroke arrived and
    /// whether the control had anything to undo.
    fn write_undo_report() {
        if let Some(path) = OUTPUT.get() {
            let text = edit_text(EDIT.load(Ordering::SeqCst) as HWND);
            let report = format!(
                "undo_state={} text={:?}\n",
                UNDO_STATE.load(Ordering::SeqCst),
                text
            );
            let _ = std::fs::write(
                std::path::Path::new(path).with_extension("undo.txt"),
                report,
            );
        }
    }

    /// Observes Ctrl+Z inside the edit control without handling it.
    ///
    /// A Win32 edit control undoes on its own: `TranslateMessage` turns the
    /// keystroke into a `WM_CHAR` 0x1A, which the control acts on. Sending
    /// `EM_UNDO` here as well would undo twice and end up as a redo, so this
    /// only records what the control had to undo, for the failure message.
    unsafe extern "system" fn edit_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        unsafe {
            const WM_KEYUP: u32 = 0x0101;
            if msg == WM_KEYUP && wparam == VK_Z as usize {
                UNDO_STATE.store(
                    if SendMessageW(hwnd, EM_CANUNDO, 0, 0) != 0 {
                        1
                    } else {
                        2
                    },
                    Ordering::SeqCst,
                );
                write_undo_report();
            }
            let original: WNDPROC = std::mem::transmute(ORIGINAL_EDIT_PROC.load(Ordering::SeqCst));
            CallWindowProcW(original, hwnd, msg, wparam, lparam)
        }
    }

    type WNDPROC = Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>;

    fn edit_proc_address() -> isize {
        let procedure: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT = edit_proc;
        procedure as usize as isize
    }

    fn activate_if_possible(hwnd: HWND) {
        let edit = EDIT.load(Ordering::SeqCst) as HWND;
        if unsafe { GetForegroundWindow() } == hwnd {
            if SELECTED.swap(1, Ordering::SeqCst) == 0 {
                unsafe {
                    SetFocus(edit);
                    SendMessageW(edit, EM_SETSEL, 0, -1);
                }
            }
            return;
        }
        if TICKS.fetch_add(1, Ordering::SeqCst) < 60 {
            unsafe { SetForegroundWindow(hwnd) };
        } else {
            unsafe { KillTimer(hwnd, 1) };
        }
    }

    unsafe extern "system" fn window_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        unsafe {
            match msg {
                WM_CREATE => {
                    let class = wide("EDIT");
                    let text = wide(SAMPLE);
                    let style = WS_CHILD
                        | WS_VISIBLE
                        | WS_BORDER
                        | WS_VSCROLL
                        | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32;
                    let edit = CreateWindowExW(
                        0,
                        class.as_ptr(),
                        text.as_ptr(),
                        style,
                        12,
                        12,
                        420,
                        170,
                        hwnd,
                        ptr::null_mut(),
                        ptr::null_mut(),
                        ptr::null(),
                    );
                    EDIT.store(edit as isize, Ordering::SeqCst);
                    let previous = SetWindowLongPtrW(edit, GWLP_WNDPROC, edit_proc_address());
                    ORIGINAL_EDIT_PROC.store(previous, Ordering::SeqCst);
                    SetTimer(hwnd, 1, 100, None);
                    0
                }
                WM_SETFOCUS => {
                    let edit = EDIT.load(Ordering::SeqCst) as HWND;
                    if !edit.is_null() {
                        SetFocus(edit);
                    }
                    0
                }
                WM_TIMER => {
                    activate_if_possible(hwnd);
                    0
                }
                WM_COMMAND => {
                    if (wparam >> 16) as u32 == EN_CHANGE {
                        write_output();
                    }
                    0
                }
                WM_DESTROY => {
                    PostQuitMessage(0);
                    0
                }
                _ => DefWindowProcW(hwnd, msg, wparam, lparam),
            }
        }
    }

    pub fn run(path: &str) -> ! {
        let _ = OUTPUT.set(path.to_string());
        unsafe {
            let instance = GetModuleHandleW(ptr::null());
            let class_name = wide("InkwellSelfTestWindow");
            let window_class = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(window_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: instance,
                hIcon: ptr::null_mut(),
                hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
                hbrBackground: (5 + 1) as *mut c_void, // COLOR_WINDOW + 1
                lpszMenuName: ptr::null(),
                lpszClassName: class_name.as_ptr(),
                hIconSm: ptr::null_mut(),
            };
            RegisterClassExW(&window_class);
            let title = wide("Inkwell test");
            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                300,
                300,
                470,
                250,
                ptr::null_mut(),
                ptr::null_mut(),
                instance,
                ptr::null(),
            );
            if hwnd.is_null() {
                eprintln!("could not create the helper window");
                std::process::exit(2);
            }
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
            let edit = EDIT.load(Ordering::SeqCst) as HWND;
            SetFocus(edit);
            SendMessageW(edit, EM_SETSEL, 0, -1);
            write_output();

            let mut message = MSG::default();
            while GetMessageW(&mut message, ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        std::process::exit(0);
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod imp {
    pub fn run(_path: &str) -> ! {
        eprintln!("helper window is not supported on this system");
        std::process::exit(2);
    }
}
