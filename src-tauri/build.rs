fn main() {
    // On Windows the app must run as Administrator: raw disk access needs it.
    let windows = tauri_build::WindowsAttributes::new().app_manifest(include_str!("salvora.exe.manifest"));
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
        .expect("failed to run tauri-build");
}
