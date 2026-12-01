#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// The desktop entry point. Android has no binary: its process starts from `sonora`'s library.
#[cfg(not(target_os = "android"))]
fn main() -> std::process::ExitCode {
    sonora::run()
}

#[cfg(target_os = "android")]
fn main() -> std::process::ExitCode {
    eprintln!("sonora: Android starts the app from the library, not this binary");
    std::process::ExitCode::from(1)
}
