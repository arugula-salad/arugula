fn main() {
    // The app's own commands, so capabilities can grant them to pages
    // (capabilities/default.json): the app's own pages call them.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&[
        "daemon_status",
        "setup",
        "retry",
        "compat",
        "compat_fix",
        "compat_skip",
        "cloud_status",
        "cloud_signin",
        "cloud_local",
        // The daemon's page, for First run v2's sign-in window
        // (signin_window.rs, Arugula #2449).
        "first_run_signin",
        // Control's page, for the app's notifications (notices.rs).
        "notices_keys",
        "notices_start",
        "notices_stop",
        "notices_state",
        // Control's page and the platform page, for a step that finishes in
        // the person's browser (#364).
        "open_outside",
        // Every page with chat, for its unread on the badge (#498).
        "chat_badge",
        // Every page with calls: macOS's word on the microphone, and its
        // settings (mic.rs, Arugula #2045).
        "mic_access",
        "mic_settings",
        // Control's page, whose channel to this machine's daemon the app
        // carries, as one of its own windows (own_daemon.rs, Arugula #1861).
        "own_daemon",
        "own_open",
        "own_send",
        "own_close",
        // Pages with calls: a guided session's screen recording on this Mac
        // (screen.rs, Arugula #2261).
        "screen_access",
        "screen_start",
        "screen_stop",
        "screen_settings",
    ])))
    .expect("tauri-build");
}
