pub mod cleaner;
pub mod commands;
pub mod duplicates;
pub mod journal;
pub mod rules;
pub mod safety;
pub mod scan;
pub mod tree;
pub mod view;

use commands::AppState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let state = app.state::<AppState>();
            if let Ok(mut j) = state.journal.write() {
                *j = Some(journal::Journal::new(&dir));
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::scan_targets,
            commands::start_scan,
            commands::cancel_scan,
            commands::get_view,
            commands::node_info,
            commands::home_dir,
            commands::analyze_clean,
            commands::trash_paths,
            commands::read_journal,
            commands::open_journal_folder,
            commands::save_png,
            commands::find_duplicates,
            commands::cancel_duplicates,
        ])
        .run(tauri::generate_context!())
        .expect("error while running diskwise");
}
