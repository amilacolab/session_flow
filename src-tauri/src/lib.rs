use tauri::Manager;
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::menu::{Menu, MenuItem}; // <-- Add this import

#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--minimized"])))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_sql::Builder::default().build())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            // 1. Create a "Quit" menu item
            let quit_i = MenuItem::with_id(app, "quit", "Quit Focus Planner", true, None::<&str>)?;
            
            // 2. Add it to a new Menu
            let menu = Menu::with_items(app, &[&quit_i])?;

            // 3. Attach the menu to the TrayIconBuilder
            let _tray = TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .menu(&menu) // <-- Attach the menu here
                .show_menu_on_left_click(false) // Keep left click exclusively for restoring
                .on_menu_event(|app, event| {
                    // Listen for the quit option to be clicked
                    if event.id.as_ref() == "quit" {
                        app.exit(0); // Fully kill the application
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, .. } = event {
                        if let Some(window) = tray.app_handle().get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                })
                .build(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![greet])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}