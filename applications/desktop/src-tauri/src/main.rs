mod bridge;
fn main() {
    tauri::Builder::default()
        .manage(bridge::Bus::default())
        .invoke_handler(tauri::generate_handler![bridge::service])
        .run(tauri::generate_context!())
        .expect("run Commons desktop");
}
