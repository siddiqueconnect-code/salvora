// Salvora - data recovery and file integrity monitoring.
// Copyright (C) 2026 Salvora contributors.
// Recovery engine: PhotoRec, Copyright (C) Christophe Grenier <grenier@cgsecurity.org>.
//
// This program is free software; you can redistribute it and/or modify it under
// the terms of the GNU General Public License as published by the Free Software
// Foundation; either version 2 of the License, or (at your option) any later version.

mod disks;
mod fim;
mod recovery;

use tauri::Manager;

#[tauri::command]
fn app_info() -> serde_json::Value {
    serde_json::json!({
        "name": "Salvora",
        "version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "license": "GPL-2.0-or-later",
    })
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(recovery::RecoveryState::default())
        .manage(fim::FimState::default())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            app.state::<fim::FimState>().set_store_dir(dir.join("fim"));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            disks::list_sources,
            recovery::engine_status,
            recovery::start_recovery,
            recovery::stop_recovery,
            recovery::recovery_status,
            fim::fim_list,
            fim::fim_create_baseline,
            fim::fim_delete,
            fim::fim_scan,
            fim::fim_accept_changes,
            fim::fim_watch_start,
            fim::fim_watch_stop,
            fim::fim_export_report,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Salvora");
}
