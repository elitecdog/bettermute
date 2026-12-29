//! Opt-in Windows integration check. Run serially with --ignored --nocapture.
//! Uses a silent playback stream in this test executable and a private config.
#![allow(dead_code)]
#[path = "../src/audio.rs"]
mod audio;
#[path = "../src/games.rs"]
mod games;
use std::{
    fs,
    mem::size_of,
    os::windows::io::AsRawHandle,
    process::{Child, Command},
    thread::sleep,
    time::{Duration, Instant},
};
use windows::Win32::System::Com::*;
use windows_sys::Win32::{Foundation::*, UI::WindowsAndMessaging::*};

#[link(name = "winmm")]
extern "system" {
    fn PlaySoundW(sound: *const u16, module: HMODULE, flags: u32) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn K32GetProcessMemoryInfo(h: HANDLE, info: *mut Memory, size: u32) -> i32;
    fn GetProcessHandleCount(h: HANDLE, count: *mut u32) -> i32;
    fn GetProcessTimes(
        h: HANDLE,
        start: *mut u64,
        end: *mut u64,
        kernel: *mut u64,
        user: *mut u64,
    ) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn GetGuiResources(h: HANDLE, kind: u32) -> u32;
}
#[repr(C)]
#[derive(Default)]
struct Memory {
    size: u32,
    faults: u32,
    peak: usize,
    working: usize,
    pools: [usize; 4],
    page: usize,
    peak_page: usize,
    private: usize,
}
unsafe fn measure(child: &Child, label: &str) {
    let h = child.as_raw_handle();
    let mut m = Memory {
        size: size_of::<Memory>() as u32,
        ..Default::default()
    };
    let (mut handles, mut start, mut end, mut kernel, mut user) = (0, 0, 0, 0, 0);
    assert_ne!(K32GetProcessMemoryInfo(h, &mut m, m.size), 0);
    assert_ne!(GetProcessHandleCount(h, &mut handles), 0);
    assert_ne!(
        GetProcessTimes(h, &mut start, &mut end, &mut kernel, &mut user),
        0
    );
    println!(
        "{label}: private={} KiB working={} KiB handles={handles} GDI={} USER={} cpu={}ms",
        m.private / 1024,
        m.working / 1024,
        GetGuiResources(h, 0),
        GetGuiResources(h, 1),
        (kernel + user) / 10000
    );
}
struct SilentStream(Box<[u8]>);
impl Drop for SilentStream {
    fn drop(&mut self) {
        unsafe {
            PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0);
        }
    }
}
struct Instance(Child);
impl Drop for Instance {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
unsafe extern "system" fn find(h: HWND, ctx: LPARAM) -> BOOL {
    let state = &mut *(ctx as *mut (u32, HWND));
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    if pid == state.0 && !GetDlgItem(h, 12).is_null() {
        state.1 = h;
        return 0;
    }
    1
}
fn wait(mut done: impl FnMut() -> bool) {
    let t = Instant::now();
    while !done() {
        assert!(t.elapsed() < Duration::from_secs(5), "timeout");
        sleep(Duration::from_millis(1));
    }
}
#[test]
#[ignore = "starts a tray instance and silent playback on the default output"]
fn tray_soak() {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
        let dir = std::env::temp_dir().join(format!("bm-soak-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let config = dir.join("BetterMute");
        fs::create_dir(&config).unwrap();
        // The audio fixture must never request elevation or enroll a logon task.
        fs::write(config.join("startup-mode.txt"), "standard").unwrap();
        let name = std::env::current_exe()
            .unwrap()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        fs::write(config.join("settings.txt"), format!("0\ninclude\n{name}")).unwrap();
        let mut app = Instance(
            Command::new(env!("CARGO_BIN_EXE_better-mute"))
                .arg("--startup")
                .env("LOCALAPPDATA", &dir)
                .spawn()
                .unwrap(),
        );
        let mut state = (app.0.id(), std::ptr::null_mut::<std::ffi::c_void>());
        wait(|| {
            EnumWindows(Some(find), &mut state as *mut _ as LPARAM);
            !state.1.is_null()
        });
        let h = state.1;
        sleep(Duration::from_secs(1));
        assert_eq!(IsWindowVisible(h), 0);
        measure(&app.0, "startup");
        sleep(Duration::from_secs(5));
        measure(&app.0, "idle");
        // One second of zero-valued mono 16-bit PCM, looped asynchronously.
        let mut wav=b"RIFF\xa4\x3e\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\x40\x1f\x00\x00\x80\x3e\x00\x00\x02\x00\x10\x00data\x80\x3e\x00\x00".to_vec();
        wav.resize(16044, 0);
        let wav = wav.into_boxed_slice();
        let _playing = SilentStream(wav);
        assert_ne!(
            PlaySoundW(_playing.0.as_ptr().cast(), std::ptr::null_mut(), 0x0f),
            0
        );
        let mut volume = None;
        wait(|| {
            volume = audio::sessions(false)
                .unwrap()
                .into_iter()
                .find(|(s, _, _)| s == &name)
                .map(|(_, v, _)| v);
            volume.is_some()
        });
        let v = volume.unwrap();
        assert!(!v.GetMute().unwrap().as_bool());
        let level = v.GetMasterVolume().unwrap();
        // An already muted session must never be claimed by Better Mute.
        v.SetMute(true, std::ptr::null()).unwrap();
        assert_ne!(PostMessageW(h, WM_HOTKEY, 1, 0), 0);
        let mut buf = [0u16; 128];
        wait(|| {
            let len = SendDlgItemMessageW(h, 20, WM_GETTEXT, buf.len(), buf.as_mut_ptr() as isize);
            String::from_utf16_lossy(&buf[..len as usize]).contains("already muted")
        });
        assert!(v.GetMute().unwrap().as_bool());
        v.SetMute(false, std::ptr::null()).unwrap();
        let toggle = |expected| {
            assert_ne!(PostMessageW(h, WM_HOTKEY, 1, 0), 0);
            wait(|| v.GetMute().unwrap().as_bool() == expected)
        };
        let rounds: usize = std::env::var("BM_ROUNDS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(100);
        let t = Instant::now();
        for i in 1..=rounds {
            toggle(true);
            toggle(false);
            if i == 10 || i % 100 == 0 || i == rounds {
                measure(&app.0, &format!("{i} pairs"))
            }
        }
        println!("{} toggles in {:?}", 2 * rounds, t.elapsed());
        assert_eq!(v.GetMasterVolume().unwrap(), level);
        toggle(true);
        let record = config.join("audio-recovery.txt");
        assert!(record.exists());
        assert_eq!(SendMessageW(h, WM_QUERYENDSESSION, 0, 0), 1);
        assert!(!v.GetMute().unwrap().as_bool());
        assert!(!record.exists());
        SendMessageW(h, WM_ENDSESSION, 0, 0); // cancelled shutdown
        toggle(true);
        // A forced exit skips both WM_ENDSESSION and Rust destructors.
        app.0.kill().unwrap();
        app.0.wait().unwrap();
        assert!(record.exists());
        assert!(v.GetMute().unwrap().as_bool());
        let mut app = Instance(
            Command::new(env!("CARGO_BIN_EXE_better-mute"))
                .arg("--startup")
                .env("LOCALAPPDATA", &dir)
                .spawn()
                .unwrap(),
        );
        let mut state = (app.0.id(), std::ptr::null_mut::<std::ffi::c_void>());
        wait(|| {
            EnumWindows(Some(find), &mut state as *mut _ as LPARAM);
            !state.1.is_null() && !record.exists() && !v.GetMute().unwrap().as_bool()
        });
        let h = state.1;
        PostMessageW(h, WM_HOTKEY, 1, 0);
        wait(|| v.GetMute().unwrap().as_bool());
        PostMessageW(h, WM_QUIT, 0, 0);
        wait(|| app.0.try_wait().unwrap().is_some());
        assert!(!v.GetMute().unwrap().as_bool(), "exit did not restore");
        drop(v);
        drop(_playing);
        fs::remove_file(config.join("settings.txt")).unwrap();
        fs::remove_file(config.join("startup-mode.txt")).unwrap();
        fs::remove_file(config.join("instance.lock")).unwrap();
        fs::remove_dir(config).unwrap();
        fs::remove_dir(dir).unwrap();
        CoUninitialize();
    }
}
