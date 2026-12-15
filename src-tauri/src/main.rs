#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// CEF runs its helper processes (renderer, GPU, ...) from this same executable;
// the entry point hands those launches to CEF before the app itself starts.
#[tauri_runtime_cef::cef_entry_point]
fn main() {
    unicreate_lib::run()
}
