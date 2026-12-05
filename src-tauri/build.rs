fn main() {
    println!("cargo:rerun-if-changed=icons/icon.ico");

    const COMMANDS: &[&str] = &[
        "window_action",
        "window_caption_appearance",
        "presentation",
        "timetable_ready",
        "timetable_suspended",
    ];
    let manifest = tauri_build::AppManifest::new().commands(COMMANDS);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("failed to configure the Dawkly application");
}
