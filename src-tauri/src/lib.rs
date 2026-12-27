mod engine;
mod hasher;
mod models;
mod reports;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tauri::{AppHandle, Emitter, State};

use crate::models::{HashAlgorithm, ScanRequest, ScanSummary};

struct AppState {
    cancel_flag: Arc<AtomicBool>,
}

#[tauri::command]
fn get_algorithms() -> Vec<&'static str> {
    HashAlgorithm::all()
}

#[tauri::command]
fn cancel_scan(state: State<'_, AppState>) {
    state.cancel_flag.store(true, Ordering::Relaxed);
}

#[tauri::command]
async fn start_scan(
    app: AppHandle,
    state: State<'_, AppState>,
    request: ScanRequest,
) -> Result<ScanSummary, String> {
    state.cancel_flag.store(false, Ordering::Relaxed);
    let cancel_flag = state.cancel_flag.clone();

    tauri::async_runtime::spawn_blocking(move || {
        engine::run_scan(request, &cancel_flag, |progress| {
            let _ = app.emit("scan-progress", progress);
        })
    })
    .await
    .map_err(|e| format!("Worker thread failed: {e}"))?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(AppState {
            cancel_flag: Arc::new(AtomicBool::new(false)),
        })
        .invoke_handler(tauri::generate_handler![
            get_algorithms,
            start_scan,
            cancel_scan
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
