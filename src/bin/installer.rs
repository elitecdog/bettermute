#![windows_subsystem = "windows"]

use std::{os::windows::process::CommandExt, process::Command};
use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR};

const SETUP: &str = include_str!("../../installer/setup.ps1");

fn run(script: &str) -> std::io::Result<std::process::ExitStatus> {
    let shell =
        std::path::PathBuf::from(std::env::var_os("SystemRoot").expect("Windows directory"))
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    Command::new(shell)
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-STA",
            "-Command",
        ])
        .arg(script)
        .env_remove("PSModulePath") // Use Windows PowerShell's built-in modules even under pwsh.
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .status()
}

fn main() {
    let result = run(SETUP);
    match result {
        Ok(status) if status.success() => (),
        Ok(status) if status.code() == Some(2) => std::process::exit(2),
        _ => {
            let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
            unsafe {
                MessageBoxW(
                    std::ptr::null_mut(),
                    wide("Setup could not run. Check that Windows PowerShell is available.")
                        .as_ptr(),
                    wide("BetterMute Setup").as_ptr(),
                    MB_ICONERROR,
                );
            }
            std::process::exit(1)
        }
    }
}

#[cfg(test)]
fn check_setup(live: bool) {
    let (functions, _) = SETUP.split_once("# Desktop entry point").unwrap();
    let tests = include_str!("../../installer/test.ps1");
    assert!(run(&format!("{functions}\n$live = ${live}\n{tests}"))
        .unwrap()
        .success());
}

#[test]
fn install_and_upgrade() {
    check_setup(false)
}

#[test]
#[ignore = "downloads the published Windows release"]
fn public_download() {
    check_setup(true)
}
