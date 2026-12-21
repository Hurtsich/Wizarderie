fn main() {
    let attributes =
        tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&[
            "server_info",
            "open_external",
            "lead_start",
            "lead_write",
            "lead_resize",
            "lead_stop",
        ]));
    if let Err(err) = tauri_build::try_build(attributes) {
        panic!("failed to run tauri-build: {err}");
    }
}
