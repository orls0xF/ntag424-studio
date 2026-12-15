//! NTAG 424 Studio: Tauri application entry point.
//!
//! The protocol code lives in [`ntag`], PC/SC access in [`reader`], the key
//! vault in [`vault`] and the Tauri commands in [`api`].

pub mod api;
pub mod error;
pub mod ntag;
pub mod reader;
pub mod vault;

use tauri::menu::{AboutMetadata, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

/// Label of the Settings window, opened from the app menu (Cmd+, / Ctrl+,).
const SETTINGS_WINDOW: &str = "settings";

/// Opens the Settings window, or brings it to the front when it is open.
fn open_settings(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(SETTINGS_WINDOW) {
        window.unminimize()?;
        return window.set_focus();
    }
    WebviewWindowBuilder::new(
        app,
        SETTINGS_WINDOW,
        WebviewUrl::App("index.html?window=settings".into()),
    )
    .title("Settings")
    .inner_size(560.0, 680.0)
    .min_inner_size(480.0, 420.0)
    .resizable(true)
    .minimizable(false)
    .maximizable(false)
    .center()
    .build()?;
    Ok(())
}

/// The native menu bar, following each platform's pattern: on macOS the app
/// menu holds Settings… (Cmd+,); elsewhere the File menu does (Ctrl+,).
fn build_menu(app: &tauri::App) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    let settings = MenuItemBuilder::with_id(SETTINGS_WINDOW, "Settings…")
        .accelerator("CmdOrCtrl+,")
        .build(app)?;
    let edit = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;
    let window = SubmenuBuilder::new(app, "Window")
        .minimize()
        .maximize()
        .separator()
        .close_window()
        .build()?;

    #[cfg(target_os = "macos")]
    let first = SubmenuBuilder::new(app, "NTAG 424 Studio")
        .about(Some(AboutMetadata::default()))
        .separator()
        .item(&settings)
        .separator()
        .services()
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .quit()
        .build()?;
    #[cfg(not(target_os = "macos"))]
    let first = SubmenuBuilder::new(app, "File")
        .item(&settings)
        .separator()
        .about(Some(AboutMetadata::default()))
        .separator()
        .quit()
        .build()?;

    MenuBuilder::new(app)
        .items(&[&first, &edit, &window])
        .build()
}

/// Builds and runs the Tauri application.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let menu = build_menu(app)?;
            app.set_menu(menu)?;
            app.on_menu_event(|app, event| {
                if event.id() == SETTINGS_WINDOW {
                    let _ = open_settings(app);
                }
            });
            let config_dir = app.path().app_config_dir().ok();
            app.manage(api::AppState::new(config_dir));
            let handle = app.handle().clone();
            // Without the monitor the UI still works by polling reader_status,
            // so a failure to start it is not fatal.
            let _ = app.state::<api::AppState>().start_background(&handle);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            api::reader_list,
            api::reader_connect,
            api::reader_disconnect,
            api::reader_status,
            api::tag_info,
            api::auth,
            api::auth_logout,
            api::session_info,
            api::tag_get_card_uid,
            api::originality_check,
            api::file_get_settings,
            api::file_read,
            api::file_write,
            api::file_change_settings,
            api::file_get_counters,
            api::ndef_read,
            api::ndef_write,
            api::key_get_version,
            api::key_generate,
            api::key_change,
            api::config_set_random_id,
            api::tt_get_status,
            api::config_tag_tamper,
            api::config_enable_lrp,
            api::config_failed_ctr,
            api::config_set,
            api::native_in_session,
            api::file_change_settings_raw,
            api::sun_build_template,
            api::file_settings_encode,
            api::sun_verify,
            api::apdu_raw,
            api::vault_status,
            api::vault_create,
            api::vault_open,
            api::vault_lock,
            api::vault_list,
            api::vault_reveal_key,
            api::vault_set_key_status,
            api::vault_put_key,
            api::vault_set_label,
            api::vault_change_password,
            api::vault_backup,
            api::vault_set_auto_lock,
        ])
        .run(tauri::generate_context!())
        .expect("error while running the NTAG 424 Studio application");
}
