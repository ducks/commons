mod bridge;
mod connections;
use tauri::Manager;
fn main() {
    tauri::Builder::default()
        .manage(bridge::Bus::default())
        .setup(|app| {
            let path = app.path().app_config_dir()?.join("connections.json");
            let connections = connections::Connections::new(path)
                .map_err(|e| std::io::Error::other(e.message))?;
            app.manage(connections);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            bridge::service,
            connections::connections
        ])
        .run(tauri::generate_context!())
        .expect("run Commons desktop");
}
