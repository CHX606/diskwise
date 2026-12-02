pub mod commands;
pub mod scan;
pub mod tree;
pub mod view;

use commands::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::scan_targets,
            commands::start_scan,
            commands::cancel_scan,
            commands::get_view,
            commands::node_info,
        ])
        .run(tauri::generate_context!())
        .expect("error while running diskwise");
}
