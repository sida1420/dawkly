fn main() {
    println!("cargo:rerun-if-changed=icons/icon.ico");

    const COMMANDS: &[&str] = &[
        "window_action",
        "window_caption_appearance",
        "presentation",
        "timetable_ready",
        "timetable_suspended",
        "tray_snapshot",
        "tray_layout",
        "tray_action",
        "load_workspace",
        "open_data_folder",
        "open_external_link",
        "import_range",
        "export_range",
        "export_backup",
        "preview_backup",
        "cancel_restore",
        "restore_backup",
        "save_workspace",
        "sync_view",
        "list_sounds",
        "import_reminder_sound",
        "startup_registration",
        "set_startup_registration",
        "pending_plan",
        "finish_plan",
        "preview_reminder_sound",
    ];
    let manifest = tauri_build::AppManifest::new().commands(COMMANDS);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("failed to configure the Dawkly application");
}
