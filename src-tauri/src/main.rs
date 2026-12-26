// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if tauri_app_lib::relaunch::run_watcher_if_requested() {
        return;
    }
    if let Some(code) = tauri_app_lib::command_line::run() {
        std::process::exit(code);
    }
    #[cfg(target_os = "linux")]
    disable_dmabuf_on_nvidia();
    tauri_app_lib::run()
}

/// Turns off WebKit's DMABUF renderer when the NVIDIA driver is loaded. With it, WebKit's web
/// process crashes inside the driver when the application closes.
///
/// This must be called before any threads are started, because it changes the environment.
#[cfg(target_os = "linux")]
fn disable_dmabuf_on_nvidia() {
    const VARIABLE: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
    let nvidia = std::path::Path::new("/proc/driver/nvidia/version").exists();
    // A value set by the user wins.
    if nvidia && std::env::var_os(VARIABLE).is_none() {
        std::env::set_var(VARIABLE, "1");
    }
}
