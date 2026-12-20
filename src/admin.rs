use super::*;
use std::{
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::Path,
    process::Command,
};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};

pub fn preference(folder: &Path) -> Option<bool> {
    match fs::read_to_string(folder.join("startup-mode.txt")).as_deref() {
        Ok("standard") => Some(false),
        Ok("admin") => Some(true),
        _ => None,
    }
}

fn remember(folder: &Path, enabled: bool) -> bool {
    use std::io::Write;
    let temp = folder.join(format!("startup-{}.tmp", std::process::id()));
    let Ok(mut file) = fs::File::create_new(&temp) else {
        return false;
    };
    let result = file.write_all(if enabled { b"admin" } else { b"standard" });
    drop(file);
    result
        .and_then(|_| fs::rename(temp, folder.join("startup-mode.txt")))
        .is_ok()
}

fn configure(folder: &Path, enabled: bool) -> bool {
    let Some(system) = std::env::var_os("SystemRoot") else {
        return false;
    };
    let ps = Path::new(&system).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    Command::new(ps)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("startup.ps1"),
        ])
        .env_remove("PSModulePath")
        .env("BM_PARENT", std::process::id().to_string())
        .env("BM_MODE", if enabled { "on" } else { "off" })
        .creation_flags(0x08000000)
        .status()
        .is_ok_and(|s| s.success())
        && remember(folder, enabled)
}

// Pass the profile only as an identity check. Never configure another
// account when Windows asks a standard user for administrator credentials.
unsafe fn request(folder: &Path, action: &str, wait: bool) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let file: Vec<_> = exe.as_os_str().encode_wide().chain([0]).collect();
    let verb = wide("runas");
    let suffix = if action == "--approved" && std::env::args_os().any(|s| s == "--startup") {
        " --startup"
    } else {
        ""
    };
    let args = wide(&format!("{} \"{}\"{}", action, folder.display(), suffix));
    let mut info: SHELLEXECUTEINFOW = zeroed();
    info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
    info.lpVerb = verb.as_ptr();
    info.lpFile = file.as_ptr();
    info.lpParameters = args.as_ptr();
    info.nShow = SW_SHOWNORMAL;
    if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
        return false;
    }
    let mut code = 1;
    if wait {
        WaitForSingleObject(info.hProcess, INFINITE);
        GetExitCodeProcess(info.hProcess, &mut code);
    }
    CloseHandle(info.hProcess);
    !wait || code == 0
}

pub unsafe fn set(folder: &Path, enabled: bool) -> bool {
    if !enabled && preference(folder) != Some(true) {
        return remember(folder, false);
    }
    if IsUserAnAdmin() != 0 {
        configure(folder, enabled)
    } else {
        request(
            folder,
            if enabled {
                "--enable-admin"
            } else {
                "--disable-admin"
            },
            true,
        )
    }
}

pub unsafe fn prepare(folder: &Path, startup: bool) -> bool {
    let mut args = std::env::args_os().skip(1);
    let arg = args.next().unwrap_or_default();
    let elevated = IsUserAnAdmin() != 0;
    let pref = preference(folder);
    if arg == "--enable-admin" || arg == "--disable-admin" || arg == "--approved" {
        if !elevated || args.next().as_deref() != Some(folder.as_os_str()) {
            MessageBoxW(
                null_mut(),
                wide("Use the same Windows account for BetterMute and administrator approval.")
                    .as_ptr(),
                wide("BetterMute").as_ptr(),
                MB_ICONERROR,
            );
            std::process::exit(1);
        }
        if arg != "--approved" {
            std::process::exit(if configure(folder, arg == "--enable-admin") {
                0
            } else {
                1
            });
        }
    }
    if startup && std::env::args_os().any(|s| s == "--scheduled") {
        // Never run a leftover scheduled copy after uninstalling the main app.
        let installed = std::env::current_exe()
            .ok()
            .and_then(|exe| fs::read_to_string(exe.with_file_name("source.txt")).ok())
            .is_some_and(|source| Path::new(&source).is_file());
        return elevated && pref == Some(true) && installed;
    }
    if startup && pref == Some(true) && !elevated {
        // Give the logon task priority over the original Startup shortcut.
        // If Task Scheduler is unavailable, still provide normal hotkeys.
        for _ in 0..40 {
            if session_lock(folder).is_err_and(|e| e.raw_os_error() == Some(32)) {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }
    if (startup && pref.is_some()) || pref == Some(false) {
        return true;
    }
    // Already running: let the normal single-instance path reopen the UI.
    if arg != "--approved" && session_lock(folder).is_err() {
        return true;
    }
    if !elevated {
        if request(folder, "--approved", false) {
            return false;
        }
        if pref.is_none() {
            remember(folder, false);
        }
        return true;
    }
    if !configure(folder, true) {
        MessageBoxW(null_mut(),wide("BetterMute is elevated for this session, but Windows could not configure administrator startup.").as_ptr(),wide("BetterMute").as_ptr(),MB_ICONWARNING);
    }
    true
}

#[test]
fn preference_survives_restarts_and_is_separate_from_audio_rules() {
    let dir = std::env::temp_dir().join(format!("better-mute-pref-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    assert_eq!(preference(&dir), None);
    for on in [true, false, true, false] {
        assert!(remember(&dir, on));
        assert_eq!(preference(&dir), Some(on));
    }
    fs::remove_file(dir.join("startup-mode.txt")).unwrap();
    fs::remove_dir(dir).unwrap();
}
