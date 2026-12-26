//! Inkwell 2.0 Tauri backend.
//!
//! Rust owns every bit of behavior: settings, credentials, provider calls,
//! native selection capture/replace, global shortcuts, windows, tray and
//! updates. The webview is only a view over snapshots and commands.

mod chat;
mod commands;
mod llm;
mod panel;
mod secrets;
mod shortcuts;
mod state;
mod updates;

use std::time::Duration;

use inkwell_platform as platform;
use tauri::menu::{MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, RunEvent, Runtime, WindowEvent};
use tauri_plugin_autostart::ManagerExt;

use crate::state::{AppState, state};

pub const MAIN_LABEL: &str = "main";

/// Shows the main window and asks it to open `route`. The route is also
/// stored as the pending route so a webview that hasn't mounted yet still
/// picks it up.
pub fn navigate_main<R: Runtime>(app: &AppHandle<R>, route: &str) {
    {
        let st = state(app);
        st.inner.lock().unwrap().pending_route = Some(route.to_string());
    }
    show_main_window(app);
    let _ = app.emit("main:navigate", route.to_string());
}

pub fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window(MAIN_LABEL) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub fn set_undo_enabled(app: &AppHandle, enabled: bool) {
    let st = state(app);
    let guard = st.undo_item.lock().unwrap();
    if let Some(item) = guard.as_ref() {
        let _ = item.set_enabled(enabled);
    }
}

pub fn quit(app: &AppHandle) {
    {
        let st = state(app);
        st.inner.lock().unwrap().quitting = true;
    }
    app.exit(0);
}

fn handle_menu_event(app: &AppHandle, id: &str) {
    match id {
        "open-main" | "window-main" => show_main_window(app),
        "open-chat" => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                chat::open_quick_chat(&app).await;
            });
        }
        "settings" => navigate_main(app, "settings"),
        "about" => navigate_main(app, "about"),
        "undo" => commands::undo_last_replacement(app),
        "check-updates" => updates::check_for_updates_dialog(app),
        "quit" => quit(app),
        "link-github" => {
            let _ = commands::open_url("https://github.com/BalaXDA/inkwell");
        }
        "link-issues" => {
            let _ = commands::open_url("https://github.com/BalaXDA/inkwell/issues/new");
        }
        _ => {}
    }
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let open_main = MenuItemBuilder::with_id("open-main", "Open Inkwell").build(app)?;
    let open_chat = MenuItemBuilder::with_id("open-chat", "Open Chat").build(app)?;
    let settings_item = MenuItemBuilder::with_id("settings", "Settings…").build(app)?;
    let undo = MenuItemBuilder::with_id("undo", "Undo Last Replacement")
        .enabled(false)
        .build(app)?;
    let check = MenuItemBuilder::with_id("check-updates", "Check for Updates…").build(app)?;
    let about = MenuItemBuilder::with_id("about", "About Inkwell").build(app)?;
    let quit_item = MenuItemBuilder::with_id("quit", "Quit Inkwell").build(app)?;
    *state(app.handle()).undo_item.lock().unwrap() = Some(undo.clone());

    let menu = MenuBuilder::new(app)
        .item(&open_main)
        .item(&open_chat)
        .item(&settings_item)
        .item(&undo)
        .item(&check)
        .item(&about)
        .separator()
        .item(&quit_item)
        .build()?;

    let mut tray = TrayIconBuilder::with_id("inkwell-tray")
        .menu(&menu)
        .tooltip("Inkwell")
        .show_menu_on_left_click(true);
    if let Some(icon) = app.default_window_icon().cloned() {
        tray = tray.icon(icon);
    }
    tray.build(app)?;
    Ok(())
}

/// The macOS menu bar. As a menu-bar app Inkwell needs an Edit menu for
/// ⌘C/⌘V/⌘X/⌘A/⌘Z to work in text fields.
#[cfg(target_os = "macos")]
fn setup_macos_menu(app: &tauri::App) -> tauri::Result<()> {
    let about = MenuItemBuilder::with_id("about", "About Inkwell").build(app)?;
    let check = MenuItemBuilder::with_id("check-updates", "Check for Updates…").build(app)?;
    let settings_item = MenuItemBuilder::with_id("settings", "Settings…")
        .accelerator("Cmd+,")
        .build(app)?;
    let quit_item = MenuItemBuilder::with_id("quit", "Quit Inkwell")
        .accelerator("Cmd+Q")
        .build(app)?;

    let app_menu = SubmenuBuilder::new(app, "Inkwell")
        .item(&about)
        .item(&check)
        .separator()
        .item(&settings_item)
        .separator()
        .item(&quit_item)
        .build()?;

    let open_main = MenuItemBuilder::with_id("open-main", "Open Inkwell").build(app)?;
    let open_chat = MenuItemBuilder::with_id("open-chat", "Open Chat").build(app)?;
    let file_menu = SubmenuBuilder::new(app, "File")
        .item(&open_main)
        .item(&open_chat)
        .separator()
        .close_window()
        .build()?;

    let edit_menu = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;

    let window_menu = SubmenuBuilder::new(app, "Window")
        .minimize()
        .separator()
        .item(&MenuItemBuilder::with_id("window-main", "Inkwell").build(app)?)
        .build()?;

    let github = MenuItemBuilder::with_id("link-github", "Inkwell on GitHub").build(app)?;
    let issues = MenuItemBuilder::with_id("link-issues", "Report an Issue").build(app)?;
    let help_menu = SubmenuBuilder::new(app, "Help")
        .item(&github)
        .item(&issues)
        .build()?;

    let menu = MenuBuilder::new(app)
        .item(&app_menu)
        .item(&file_menu)
        .item(&edit_menu)
        .item(&window_menu)
        .item(&help_menu)
        .build()?;
    app.set_menu(menu)?;
    Ok(())
}

/// Runs once a day (and hourly for the Auto model): update check plus a quiet
/// model refresh so Auto keeps picking the newest Flash-Lite.
async fn background_loop(app: AppHandle) {
    loop {
        {
            let st = state(&app);
            let refresh = {
                let inner = st.inner.lock().unwrap();
                inner.api_key.is_some()
                    && !inner.settings.use_ollama()
                    && inner.settings.model_choice.trim().is_empty()
            };
            if refresh {
                let _ = llm::refresh_gemini_models(&app, false).await;
            }
        }
        updates::auto_check_if_due(&app).await;
        tokio::time::sleep(Duration::from_secs(3600)).await;
    }
}

pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            navigate_main(app, "home");
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    shortcuts::handle_event(app, shortcut, event.state());
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::take_pending_route,
            commands::save_settings,
            commands::save_api_key,
            commands::remove_api_key,
            commands::refresh_models,
            commands::refresh_ollama_models,
            commands::check_accessibility,
            commands::open_accessibility_settings,
            commands::set_launch_at_login,
            commands::dismiss_welcome,
            commands::clear_history,
            commands::running_apps,
            commands::open_chat,
            commands::check_for_updates,
            shortcuts::shortcut_recording,
            commands::copy_text,
            commands::open_external,
            panel::panel_get_state,
            panel::panel_action,
            panel::panel_translate,
            panel::panel_custom,
            panel::panel_refine,
            panel::panel_stop,
            panel::panel_retry,
            panel::panel_option,
            panel::panel_copy,
            panel::panel_replace,
            panel::panel_explain,
            panel::panel_close,
            panel::panel_open_settings,
            panel::panel_resize,
            chat::chat_get,
            chat::chat_send,
            chat::chat_stop,
            chat::chat_retry,
            chat::chat_close,
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let config_dir = app.path().app_config_dir()?;
            let settings_path = config_dir.join("settings.json");
            let history_path = config_dir.join("history.json");
            let mut settings = inkwell_core::settings::load_settings(&settings_path);
            let api_key = match secrets::read_key() {
                Ok(key) => key,
                Err(error) => {
                    eprintln!("Inkwell: {error}");
                    None
                }
            };
            let accessible = platform::is_accessibility_trusted(false);

            // The launch-at-login toggle reflects what the OS actually has.
            let launch_enabled = app.autolaunch().is_enabled().unwrap_or(false);
            if settings.launch_at_login != launch_enabled {
                settings.launch_at_login = launch_enabled;
                let _ = inkwell_core::settings::save_settings(&settings_path, &settings);
            }

            app.manage(AppState::new(
                settings_path,
                history_path,
                settings,
                api_key,
                accessible,
            ));

            setup_tray(app)?;
            #[cfg(target_os = "macos")]
            setup_macos_menu(app)?;

            // Register shortcuts and remember what the OS refused.
            let hotkeys = {
                let st = state(&handle);
                let inner = st.inner.lock().unwrap();
                inner.settings.hotkeys.clone()
            };
            let refused = shortcuts::register_all(&handle, &hotkeys);
            {
                let st = state(&handle);
                let mut inner = st.inner.lock().unwrap();
                inner.refused_shortcuts = refused.clone();
            }

            // Startup window, matching 1.6: a first run shows Welcome; after
            // that, missing setup or a refused main shortcut opens Settings.
            // Once everything works Inkwell stays in the tray until opened.
            let (needs_key, dismissed) = {
                let st = state(&handle);
                let inner = st.inner.lock().unwrap();
                (
                    !inner.settings.use_ollama()
                        && inner
                            .api_key
                            .as_deref()
                            .is_none_or(|key| key.trim().is_empty()),
                    inner.settings.welcome_dismissed,
                )
            };
            let needs_setup = needs_key
                || (platform::accessibility_supported() && !accessible)
                || refused.iter().any(|id| id == "main");
            if !dismissed {
                navigate_main(&handle, "welcome");
            } else if needs_setup {
                navigate_main(&handle, "settings");
            }

            let bg = handle.clone();
            tauri::async_runtime::spawn(async move {
                background_loop(bg).await;
            });
            Ok(())
        })
        .on_menu_event(|app, event| {
            handle_menu_event(app, event.id().as_ref());
        })
        .on_window_event(|window, event| {
            let label = window.label().to_string();
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    if label == MAIN_LABEL {
                        // Closing the main window keeps Inkwell in the tray.
                        api.prevent_close();
                        let _ = window.hide();
                    } else if label == panel::PANEL_LABEL {
                        api.prevent_close();
                        panel::handle_close_requested(window.app_handle());
                    } else if label.starts_with("chat-") {
                        chat::handle_close_requested(window.app_handle(), &label);
                    }
                }
                WindowEvent::Destroyed if label.starts_with("chat-") => {
                    chat::handle_window_destroyed(window.app_handle(), &label);
                }
                _ => {}
            }
        });

    let app = builder
        .build(tauri::generate_context!())
        .expect("error while building Inkwell");
    app.run(|app, event| match event {
        RunEvent::ExitRequested { code, api, .. } => {
            // Closing windows or Cmd+W never quits; only an explicit quit
            // (tray/menu Quit, which calls AppHandle::exit) does.
            let quitting = state(app).inner.lock().unwrap().quitting;
            if code.is_none() && !quitting {
                api.prevent_exit();
            }
        }
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => {
            show_main_window(app);
        }
        _ => {}
    });
}
