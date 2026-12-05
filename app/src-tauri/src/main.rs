// Sin Rastro desktop shell. All file processing happens in the WebAssembly core
// inside the window; this process only opens the folder picker and writes the
// clean copies the person chose to save. It makes no network connections.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .run(tauri::generate_context!())
        .expect("error while running Sin Rastro");
}
