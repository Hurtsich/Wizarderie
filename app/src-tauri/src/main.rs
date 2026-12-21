//! The desktop shell: the board's page and the lead's terminal.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod external;
mod lead;
mod server;

use std::sync::Arc;

use tauri::Manager;

fn main() -> tauri::Result<()> {
    let server_manager = server::ServerManager::new();
    server_manager.clear_stop_marker();
    let lead_manager = Arc::new(lead::LeadManager::new());

    let app = tauri::Builder::default()
        .manage(server_manager)
        .manage(Arc::clone(&lead_manager))
        .invoke_handler(tauri::generate_handler![
            server::server_info,
            external::open_external,
            lead::lead_start,
            lead::lead_write,
            lead::lead_resize,
            lead::lead_stop,
        ])
        .build(tauri::generate_context!())?;

    app.run(move |app_handle, event| {
        if let tauri::RunEvent::Exit = event {
            let lead = app_handle.state::<Arc<lead::LeadManager>>();
            lead.stop();
        }
    });

    Ok(())
}
