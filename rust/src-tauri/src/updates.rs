//! Update checks: manual status for the About page, native dialogs for the
//! menu/tray, and the once-a-day background check.

use inkwell_core::extras::{self, Release};
use inkwell_core::settings::now_millis;
use tauri::AppHandle;
use tauri_plugin_dialog::{
    DialogExt, MessageDialogButtons, MessageDialogKind, MessageDialogResult,
};

use crate::commands::open_url;
use crate::state::{APP_VERSION, AppSnapshot, UPDATE_REPO, UpdateInfo, emit_state, state};

const DAY_MS: u64 = 86_400_000;

async fn fetch_release(app: &AppHandle) -> Result<Release, String> {
    let http = state(app).http.clone();
    extras::latest_release(&http, UPDATE_REPO).await
}

/// Stores the result of a check, emits the new state and returns the release
/// when it is newer than this build.
fn record(app: &AppHandle, result: &Result<Release, String>) -> Option<Release> {
    let st = state(app);
    let mut inner = st.inner.lock().unwrap();
    let mut available = None;
    match result {
        Ok(release) if extras::is_newer(&release.version, APP_VERSION) => {
            inner.update = UpdateInfo {
                status: "available".to_string(),
                version: release.version.clone(),
                page: release.page.clone(),
                message: format!("Version {} is available.", release.version),
            };
            available = Some(release.clone());
        }
        Ok(_) => {
            inner.update = UpdateInfo {
                status: "up_to_date".to_string(),
                message: "You're up to date.".to_string(),
                ..Default::default()
            };
        }
        Err(error) => {
            inner.update = UpdateInfo {
                status: "error".to_string(),
                message: format!("Couldn't check: {error}"),
                ..Default::default()
            };
        }
    }
    drop(inner);
    emit_state(app);
    available
}

/// Manual check from the About page: the result is shown inline through
/// `UpdateInfo` instead of a dialog.
pub async fn check_for_updates(app: &AppHandle) -> AppSnapshot {
    {
        let st = state(app);
        st.inner.lock().unwrap().update = UpdateInfo {
            status: "checking".to_string(),
            message: "Checking…".to_string(),
            ..Default::default()
        };
    }
    emit_state(app);
    let result = fetch_release(app).await;
    record(app, &result);
    state(app).snapshot()
}

fn show_dialog(app: &AppHandle, result: Result<Release, String>, available: Option<Release>) {
    let dialog = app.dialog();
    match (result, available) {
        (Ok(_), Some(release)) => {
            let page = release.page.clone();
            dialog
                .message(format!("Inkwell {} is available", release.version))
                .title("Update Available")
                .kind(MessageDialogKind::Info)
                .buttons(MessageDialogButtons::OkCancelCustom(
                    "Download".to_string(),
                    "Later".to_string(),
                ))
                .show_with_result(move |outcome| {
                    if let MessageDialogResult::Custom(label) = outcome
                        && label == "Download"
                    {
                        let _ = open_url(&page);
                    }
                });
        }
        (Ok(_), None) => {
            dialog
                .message("Inkwell is up to date.")
                .title("Inkwell")
                .kind(MessageDialogKind::Info)
                .buttons(MessageDialogButtons::Ok)
                .show(|_| {});
        }
        (Err(error), _) => {
            dialog
                .message(error)
                .title("Couldn't check for updates")
                .kind(MessageDialogKind::Error)
                .buttons(MessageDialogButtons::Ok)
                .show(|_| {});
        }
    }
}

/// Manual check from the tray/menu: shows a native dialog like 1.6.
pub fn check_for_updates_dialog(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        {
            let st = state(&app);
            st.inner.lock().unwrap().update = UpdateInfo {
                status: "checking".to_string(),
                message: "Checking…".to_string(),
                ..Default::default()
            };
        }
        emit_state(&app);
        let result = fetch_release(&app).await;
        let available = record(&app, &result);
        show_dialog(&app, result, available);
    });
}

/// Once a day, when enabled: tells the user about a new version, once per
/// version. Failures are silent and don't count as today's check.
pub async fn auto_check_if_due(app: &AppHandle) {
    let st = state(app);
    let (due, enabled) = {
        let inner = st.inner.lock().unwrap();
        let last = inner.settings.last_update_check.unwrap_or(0);
        let due = now_millis().saturating_sub(last) >= DAY_MS;
        (due, inner.settings.auto_update_check)
    };
    if !enabled || !due || UPDATE_REPO.is_empty() {
        return;
    }
    let Ok(release) = fetch_release(app).await else {
        return;
    };
    let notify = {
        let mut inner = st.inner.lock().unwrap();
        inner.settings.last_update_check = Some(now_millis());
        let newer = extras::is_newer(&release.version, APP_VERSION);
        let fresh = inner.settings.notified_version != release.version;
        if newer && fresh {
            inner.settings.notified_version = release.version.clone();
            inner.update = UpdateInfo {
                status: "available".to_string(),
                version: release.version.clone(),
                page: release.page.clone(),
                message: format!("Version {} is available.", release.version),
            };
            true
        } else {
            false
        }
    };
    let _ = st.persist_settings();
    if notify {
        emit_state(app);
        show_dialog(app, Ok(release.clone()), Some(release));
    }
}
