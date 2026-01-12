//! VibeViewer Tauri App Entry Point

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    vibeviewer_app_lib::run()
}
