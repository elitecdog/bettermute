#![windows_subsystem = "windows"]
mod admin;
mod apps;
mod audio;
mod games;
mod keys;
mod ui;
use std::{
    fs,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows::Win32::System::Com::*;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
unsafe fn label(h: HWND, s: &str) {
    SetWindowTextW(h, wide(s).as_ptr());
    InvalidateRect(h, null(), 0);
}
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};
thread_local! {
    static SHUTDOWN_AUDIO: RefCell<Weak<RefCell<audio::Changes>>> = const { RefCell::new(Weak::new()) };
}
const RECOVER: usize = 102;
const TRAY_RETRY: usize = 101;
fn taskbar_created() -> u32 {
    static ID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *ID.get_or_init(|| unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) })
}
unsafe fn ensure_tray(h: HWND, tray: &NOTIFYICONDATAW) {
    if Shell_NotifyIconW(NIM_ADD, tray) != 0 || Shell_NotifyIconW(NIM_MODIFY, tray) != 0 {
        KillTimer(h, TRAY_RETRY);
        SetPropW(h, wide("tray").as_ptr(), h);
    } else {
        RemovePropW(h, wide("tray").as_ptr());
        SetTimer(h, TRAY_RETRY, 2000, None);
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        id if id != 0 && id == taskbar_created() => {
            PostMessageW(h, WM_TIMER, TRAY_RETRY, 0);
            0
        }
        WM_QUERYENDSESSION | WM_ENDSESSION => {
            if m == WM_QUERYENDSESSION || w != 0 {
                SHUTDOWN_AUDIO.with(|slot| {
                    if let Some(state) = slot.borrow().upgrade() {
                        if let Ok(mut changes) = state.try_borrow_mut() {
                            if changes.count() > 0 {
                                changes.restore();
                            }
                        }
                    }
                });
            } else {
                PostMessageW(h, WM_APP + 2, 0, 0);
            }
            1
        }
        WM_PRINTCLIENT => {
            ui::surface(h, w as HDC);
            0
        }
        WM_PAINT => {
            ui::paint(h);
            0
        }
        WM_ERASEBKGND => 1,
        WM_DRAWITEM => {
            ui::draw(h, &*(l as *const DRAWITEMSTRUCT));
            1
        }
        WM_MEASUREITEM => {
            (*(l as *mut MEASUREITEMSTRUCT)).itemHeight = 48;
            1
        }
        WM_ACTIVATE if w & 0xffff != 0 => {
            PostMessageW(h, WM_APP + 1, 1, 0);
            DefWindowProcW(h, m, w, l)
        }
        // IsDialogMessage can synthesize IDCANCEL (2) on Escape. Only the
        // actual Save button may dispatch action 2.
        WM_COMMAND if w == IDCANCEL as usize && l == 0 => 0,
        WM_COMMAND => {
            PostMessageW(h, WM_APP + 1, w, l);
            0
        }
        WM_CLOSE => {
            // Never strand the window if Windows could not create a tray icon.
            PostMessageW(h, WM_APP + 1, 16, 0);
            ShowWindow(
                h,
                if GetPropW(h, wide("tray").as_ptr()).is_null() {
                    SW_MINIMIZE
                } else {
                    SW_HIDE
                },
            );
            0
        }
        WM_APP if l as u32 == WM_LBUTTONUP || l as u32 == WM_RBUTTONUP => {
            ShowWindow(h, SW_RESTORE);
            SetForegroundWindow(h);
            0
        }
        WM_SIZE
            if w == SIZE_MINIMIZED as usize && GetPropW(h, wide("tray").as_ptr()) != null_mut() =>
        {
            PostMessageW(h, WM_APP + 1, 16, 0);
            ShowWindow(h, SW_HIDE);
            0
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}
unsafe fn control(
    h: HWND,
    class: &str,
    title: &str,
    id: usize,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    style: u32,
) -> HWND {
    let c = CreateWindowExW(
        0,
        wide(class).as_ptr(),
        wide(title).as_ptr(),
        WS_VISIBLE | WS_CHILD | style,
        x,
        y,
        width,
        height,
        h,
        id as HMENU,
        GetModuleHandleW(null()),
        null(),
    );
    if id != 20 {
        ui::watch(c, id);
    }
    c
}
unsafe fn shortcut(key: usize) -> String {
    format!(
        "{}{}{}{}",
        if key & 512 != 0 { "Ctrl + " } else { "" },
        if key & 256 != 0 { "Shift + " } else { "" },
        if key & 1024 != 0 { "Alt + " } else { "" },
        keys::name(key)
    )
}
fn binding(code: usize) -> (u32, u32) {
    let flags = code >> 8;
    let mods = ((flags & 1) << 2) | (flags & 2) | ((flags & 4) >> 2);
    (mods as u32 | MOD_NOREPEAT, (code & 255) as u32)
}
unsafe fn register(h: HWND, key: usize) -> bool {
    if matches!(key & 255,0 | 16..=18 | 91 | 92 | 160..=165) {
        return false;
    }
    if keys::use_listener(key) {
        return keys::listen(h, key);
    }
    let (mods, vk) = binding(key);
    RegisterHotKey(h, 1, mods, vk) != 0
}
fn session_lock(folder: &std::path::Path) -> std::io::Result<fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    fs::create_dir_all(folder)?;
    // Windows releases the exclusive handle even after an unexpected exit.
    fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .share_mode(0)
        .open(folder.join("instance.lock"))
}
fn main() {
    unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        run();
        CoUninitialize();
    }
}
// Active names remain unprefixed for compatibility with existing settings.
fn read_lists<'a>(lines: impl Iterator<Item = &'a str>, except: bool) -> ([Vec<String>; 2], bool) {
    let mut lists = [Vec::new(), Vec::new()];
    let mut configured = except;
    for line in lines {
        let (index, name) = if let Some(name) = line.strip_prefix(":except:") {
            configured = true;
            (1, name)
        } else if let Some(name) = line.strip_prefix(":include:") {
            (0, name)
        } else if line.starts_with(':') {
            continue;
        } else {
            (except as usize, line)
        };
        if !name.is_empty() {
            lists[index].push(name.to_owned());
        }
    }
    for list in &mut lists {
        list.sort_by_key(|s| s.to_ascii_lowercase());
        list.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    }
    (lists, configured)
}

fn list_records(lists: &[Vec<String>; 2], except: bool, configured: bool) -> Vec<String> {
    let mut records = lists[except as usize].clone();
    if except {
        records.extend(lists[0].iter().map(|app| format!(":include:{app}")));
    } else if configured {
        // An empty marker prevents reapplying Discord after a deliberate deselection.
        if lists[1].is_empty() {
            records.push(":except:".into());
        }
        records.extend(lists[1].iter().map(|app| format!(":except:{app}")));
    }
    records
}

unsafe fn run() {
    if std::env::args().any(|a| a == "--check") {
        let ok = audio::sessions(false).is_ok();
        if !ok {
            std::process::exit(1)
        }
        return;
    }
    let startup = std::env::args().any(|arg| arg == "--startup");
    let folder = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("BetterMute");
    let path = folder.join("settings.txt");
    if !admin::prepare(&folder, startup) {
        return;
    }
    let _instance = match session_lock(&folder) {
        Ok(file) => file,
        Err(e) if e.raw_os_error() == Some(32) => {
            if !startup {
                let existing = FindWindowW(
                    wide("BetterMuteWindow").as_ptr(),
                    wide("Better Mute").as_ptr(),
                );
                if !existing.is_null() {
                    ShowWindowAsync(existing, SW_RESTORE);
                    SetForegroundWindow(existing);
                }
            }
            return;
        }
        Err(_) => {
            if !startup {
                MessageBoxW(null_mut(),wide("Cannot open the Better Mute settings folder. Check your Windows account permissions.").as_ptr(),wide("Better Mute").as_ptr(),MB_ICONERROR);
            }
            return;
        }
    };
    InitCommonControls();
    let class = wide("BetterMuteWindow");
    let instance = GetModuleHandleW(null());
    let mut wc: WNDCLASSW = zeroed();
    wc.lpfnWndProc = Some(proc);
    wc.hInstance = instance;
    wc.hIcon = LoadIconW(instance, 1usize as *const u16);
    wc.lpszClassName = class.as_ptr();
    wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
    wc.hbrBackground = (COLOR_BTNFACE + 1) as HBRUSH;
    if RegisterClassW(&wc) == 0 {
        return;
    }
    let style = WS_CLIPCHILDREN | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    let mut frame = RECT {
        left: 0,
        top: 0,
        right: 560,
        bottom: 646,
    };
    AdjustWindowRect(&mut frame, style, 0);
    let h = CreateWindowExW(
        0,
        class.as_ptr(),
        wide("Better Mute").as_ptr(),
        style,
        CW_USEDEFAULT,
        CW_USEDEFAULT,
        frame.right - frame.left,
        frame.bottom - frame.top,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    if h.is_null() {
        return;
    }
    let mut tray: NOTIFYICONDATAW = zeroed();
    tray.cbSize = size_of::<NOTIFYICONDATAW>() as _;
    tray.hWnd = h;
    tray.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    tray.uCallbackMessage = WM_APP;
    tray.hIcon = LoadImageW(
        instance,
        1usize as *const u16,
        IMAGE_ICON,
        GetSystemMetrics(SM_CXSMICON),
        GetSystemMetrics(SM_CYSMICON),
        LR_SHARED,
    ) as HICON;
    SendMessageW(h, WM_SETICON, ICON_SMALL as usize, tray.hIcon as isize);
    let tip = wide("Better Mute - click to open");
    tray.szTip[..tip.len()].copy_from_slice(&tip);
    ensure_tray(h, &tray);

    let saved = fs::read_to_string(&path).unwrap_or_default();
    let mut lines = saved.lines();
    let mut key = lines.next().and_then(|s| s.parse().ok()).unwrap_or(0x034d);
    let mode = lines.next();
    let mut except = matches!(mode, Some("except" | "except+games"));
    let mut games = matches!(mode, Some("games" | "except+games"));
    let mut keep: Vec<String> = lines
        .clone()
        .filter_map(|s| s.strip_prefix(":keep:"))
        .map(String::from)
        .collect();
    keep.sort_by_key(|s| s.to_ascii_lowercase());
    let mut draft_keep = keep.clone();
    let (mut categories, mut configured) = read_lists(lines, except);
    let mut names = categories[except as usize].clone();
    let button = |id, x, y, w, height, title: &str| {
        control(
            h,
            "BUTTON",
            title,
            id,
            x,
            y,
            w,
            height,
            BS_OWNERDRAW as u32 | WS_TABSTOP,
        )
    };
    let hot = button(10, 310, 32, 216, 44, &shortcut(key));
    button(11, 24, 91, 253, 56, "Mute Selected");
    button(13, 283, 91, 253, 56, "Don't Mute Selected");
    let game_button = button(14, 229, 202, 168, 44, "Games Mute");
    ui::games(h, games);
    button(1, 407, 202, 115, 44, "Refresh");
    let list = control(
        h,
        "LISTBOX",
        "",
        12,
        38,
        252,
        484,
        240,
        WS_TABSTOP
            | WS_VSCROLL
            | LBS_DISABLENOSCROLL as u32
            | LBS_NOTIFY as u32
            | LBS_OWNERDRAWFIXED as u32
            | LBS_HASSTRINGS as u32
            | LBS_MULTIPLESEL as u32,
    );
    let status = control(
        h,
        "STATIC",
        "Open an app, then click Refresh to add it to the list.",
        20,
        20,
        507,
        520,
        41,
        0xD, // SS_OWNERDRAW
    );
    button(2, 24, 551, 224, 68, "Save settings");
    let toggle = button(3, 255, 551, 281, 68, "Toggle mute");
    button(15, 404, 619, 130, 26, "Exit Better Mute");
    button(17, 24, 619, 210, 27, "Run as Administrator");
    ui::admin(h, admin::preference(&folder).unwrap_or(false));
    ui::mode(h, except);
    let mut pending = key;
    let mut capture = false;
    let mut press = keys::Press::default();
    let mut registered = register(h, key);
    if !registered {
        label(
            status,
            "Shortcut unavailable. Choose another combination and save.",
        )
    }
    let Ok(state) = audio::Changes::new(&folder) else {
        MessageBoxW(
            h,
            wide("Cannot read BetterMute audio recovery settings.").as_ptr(),
            wide("Better Mute").as_ptr(),
            MB_ICONERROR,
        );
        return;
    };
    let changes = Rc::new(RefCell::new(state));
    SHUTDOWN_AUDIO.with(|slot| *slot.borrow_mut() = Rc::downgrade(&changes));
    changes.borrow_mut().recover();
    let mut retry_ms = 2000;
    if changes.borrow().needs_recovery() {
        SetTimer(h, RECOVER, retry_ms, None);
    }
    // No window or game discovery until the settings UI opens.
    let mut catalog = apps::Catalog::default();
    let selected = |apps: &Vec<String>| {
        apps.iter()
            .enumerate()
            .filter(|(i, _)| {
                SendMessageW(list, LB_GETSEL, *i, 0) > 0
                    && (!ui::automatic(h) || SendMessageW(list, LB_GETITEMDATA, *i, 0) != 1)
            })
            .map(|(_, s)| s.clone())
            .collect::<Vec<_>>()
    };
    let render = |picked: &[String], catalog: &apps::Catalog, exclusions: &[String]| {
        let apps = &catalog.names;
        let top = SendMessageW(list, LB_GETTOPINDEX, 0, 0);
        ShowWindow(list, if apps.is_empty() { SW_HIDE } else { SW_SHOW });
        InvalidateRect(h, null(), 0);
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        for (i, s) in apps.iter().enumerate() {
            SendMessageW(
                list,
                LB_ADDSTRING,
                0,
                wide(&apps::display_name(s)).as_ptr() as _,
            );
            let manual = picked.iter().any(|p| p.eq_ignore_ascii_case(s));
            let protected =
                ui::automatic(h) && exclusions.iter().any(|k| k.eq_ignore_ascii_case(s));
            let auto = ui::automatic(h) && (catalog.game(s) || protected);
            // Item 1 is automatic only. Item 2 also has a pre-existing manual selection.
            if auto {
                SendMessageW(list, LB_SETITEMDATA, i, if manual { 2 } else { 1 });
            }
            if !protected && (manual || auto) {
                SendMessageW(list, LB_SETSEL, 1, i as _);
            }
        }
        SendMessageW(list, LB_SETTOPINDEX, top.max(0) as usize, 0);
    };
    if !startup {
        ShowWindow(h, SW_SHOW);
        if GetActiveWindow() != h {
            PostMessageW(h, WM_APP + 1, 1, 0);
        }
    }
    let mut msg: MSG = zeroed();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        if msg.message == WM_TIMER && msg.hwnd == h && msg.wParam == TRAY_RETRY {
            ensure_tray(h, &tray);
            continue;
        }
        if msg.message == WM_TIMER && msg.hwnd == h && msg.wParam == RECOVER {
            KillTimer(h, RECOVER);
            changes.borrow_mut().recover();
            retry_ms = (retry_ms * 2).min(60000);
            if changes.borrow().needs_recovery() {
                SetTimer(h, RECOVER, retry_ms, None);
            }
            continue;
        }
        if msg.message == WM_APP + 2 && msg.hwnd == h {
            if changes.borrow().count() == 0 {
                label(toggle, "Toggle mute");
                label(status, "Shutdown cancelled. Mute is off.");
            }
            continue;
        }
        let mut physical_press = false;
        if msg.message == WM_INPUT {
            if let Some((vk, down)) = keys::event(msg.lParam, key) {
                let mods = if GetAsyncKeyState(16) < 0 { 256 } else { 0 }
                    | if GetAsyncKeyState(17) < 0 { 512 } else { 0 }
                    | if GetAsyncKeyState(18) < 0 { 1024 } else { 0 };
                let win = GetAsyncKeyState(91) < 0 || GetAsyncKeyState(92) < 0;
                physical_press = if keys::mouse(key) && key & 0x700 == 0 {
                    keys::exclusive::raw_side(vk, down, mods != 0 || win || capture, msg.time)
                } else {
                    press.trigger(key, vk, down, mods, capture || win)
                };
            }
            DispatchMessageW(&msg);
            if !physical_press {
                continue;
            }
        }
        let side = if capture && matches!(msg.message, WM_XBUTTONDOWN | WM_XBUTTONDBLCLK) {
            keys::side_button(msg.wParam)
        } else {
            None
        };
        if capture && (side.is_some() || msg.message == WM_KEYDOWN || msg.message == WM_SYSKEYDOWN)
        {
            let v = msg.wParam;
            if side.is_none() && (16..=18).contains(&v) {
                continue;
            }
            if side.is_some() || v != 27 {
                pending = side.unwrap_or_else(|| keys::capture(v, msg.lParam))
                    | if GetKeyState(16) < 0 { 256 } else { 0 }
                    | if GetKeyState(17) < 0 { 512 } else { 0 }
                    | if GetKeyState(18) < 0 { 1024 } else { 0 };
            }
            label(hot, &shortcut(pending));
            label(
                status,
                if pending != key {
                    "Save settings to activate the new shortcut."
                } else {
                    "Shortcut unchanged."
                },
            );
            capture = false;
            keys::exclusive::recording(false);
            continue;
        }
        let action = if physical_press || msg.message == WM_HOTKEY {
            3
        } else if msg.message == WM_APP + 1 {
            msg.wParam & 65535
        } else {
            0
        };
        if capture && action != 0 {
            capture = false;
            keys::exclusive::recording(false);
            label(hot, &shortcut(pending));
            label(
                status,
                if pending != key {
                    "Save settings to activate the new shortcut."
                } else {
                    "Shortcut unchanged."
                },
            );
        }
        let current = ui::except(h) as usize;
        let sync_list =
            matches!(action, 1 | 2 | 11 | 13 | 14) || (action == 3 && IsWindowVisible(h) != 0);
        if sync_list {
            catalog.update(&mut categories[current], selected(&catalog.names));
        }
        if ui::automatic(h) && sync_list {
            let visible_keep = catalog
                .names
                .iter()
                .enumerate()
                .filter(|(i, _)| {
                    SendMessageW(list, LB_GETITEMDATA, *i, 0) > 0
                        && SendMessageW(list, LB_GETSEL, *i, 0) == 0
                })
                .map(|(_, s)| s.clone())
                .collect();
            catalog.update(&mut draft_keep, visible_keep);
        }
        match action {
            17 => {
                let enabled = !ui::admin_mode(h);
                if admin::set(&folder, enabled) {
                    ui::admin(h, enabled);
                    label(status, if enabled {
                        "Administrator startup saved. Restart BetterMute to apply."
                    } else {
                        "Standard startup saved. Restart BetterMute to apply."
                    });
                } else {
                    label(status, "Startup unchanged. Check Windows approval and Task Scheduler.");
                }
            }
            15=>{
                if MessageBoxW(h,wide("Are you sure you want to fully close BetterMute?\r\n\r\nYour mute keybind will no longer work until you reopen Better Mute.").as_ptr(),wide("Exit Better Mute").as_ptr(),MB_YESNO|MB_DEFBUTTON2|MB_ICONQUESTION)==IDYES{
                    break;
                }
            }
            10 => {
                capture = true;
                keys::exclusive::recording(true);
                label(hot, "Press shortcut…");
                label(
                    status,
                    "Press a key or side mouse button here. Esc cancels.",
                );
            }
            14 => {
                let picked = categories[current].clone();
                ui::games(h, !ui::game_mode(h));
                if ui::game_mode(h) {
                    let (updated,complete)=apps::Catalog::scan(true);
                    if complete {catalog=updated;}
                }
                render(&picked, &catalog, &draft_keep);
                label(
                    status,
                    if ui::except(h) {
                        "Save to remember Games Mute for Mute selected."
                    } else if ui::automatic(h) {
                        "Save to mute detected games plus your selected apps."
                    } else {
                        "Save to mute only your selected apps."
                    },
                );
            }
            11 | 13 => {
                if ui::except(h) != (action == 13) {
                    if action == 13 && !configured {
                        if let Some(app) = catalog.default_exception(&categories[1]) {
                            categories[1].push(app.to_owned());
                        }
                        configured = true;
                    }
                    ui::mode(h, action == 13);
                    render(&categories[ui::except(h) as usize], &catalog, &draft_keep);
                    InvalidateRect(game_button, null(), 0);
                    label(status, "Choose your apps and save settings.");
                }
            }
            1 => {
                let picked = categories[current].clone();
                let (updated, complete) = apps::Catalog::scan(ui::game_mode(h));
                if !complete {
                    label(status, "Some apps could not be listed. Try Refresh.");
                }
                if complete || catalog.names.is_empty() {
                    catalog = updated;
                    render(&picked, &catalog, &draft_keep);
                }
            }
            2 => {
                if changes.borrow().count() > 0 {
                    label(status, "Restore audio before changing settings.");
                    continue;
                }
                let picked = categories[current].clone();
                let protect = ui::except(h);
                let auto = ui::automatic(h) && !protect;
                if !protect && !auto && picked.is_empty() {
                    label(
                        status,
                        "Select at least one app or enable Games Mute.",
                    );
                    continue;
                }
                // A global shortcut conflict must never block saving playback targets.
                if pending != key || !registered {
                    if registered {
                        keys::release(h, key);
                    }
                    press = keys::Press::default();
                    key = pending;
                    registered = register(h, key);
                }
                names = picked;
                except = protect;
                games = ui::game_mode(h);
                keep = draft_keep.clone();
                let mut records = list_records(&categories, except, configured);
                records.extend(keep.iter().map(|k| format!(":keep:{k}")));
                let data = format!(
                    "{}\n{}\n{}",
                    key,
                    if except && games {
                        "except+games"
                    } else if except {
                        "except"
                    } else if games {
                        "games"
                    } else {
                        "include"
                    },
                    records.join("\n")
                );
                if fs::write(folder.join("settings.tmp"), data)
                    .and_then(|_| fs::rename(folder.join("settings.tmp"), &path))
                    .is_ok()
                {
                    label(
                        status,
                        if registered {
                            "Settings saved. Ready to mute."
                        } else {
                            "Saved. Shortcut unavailable. Use Toggle mute or change shortcut."
                        },
                    )
                } else {
                    label(status, "Settings active for this run only. Could not save.")
                }
            }
            3 if changes.borrow().count() > 0 => {
                let lost = changes.borrow_mut().restore();
                if changes.borrow().needs_recovery() {
                    SetTimer(h, RECOVER, 2000, None);
                }
                label(
                    status,
                    if changes.borrow().count() == 0 && lost > 0 {
                        "Audio device disconnected. Check the Windows mixer."
                    } else if changes.borrow().count() == 0 {
                        "Audio restored."
                    } else {
                        "Some sessions failed to restore. Toggle to retry."
                    },
                );
            }
            3 => {
                if (!except && !games && names.is_empty())
                    || (IsWindowVisible(h)!=0 && (!apps::same_names(&categories[current], &names)
                    || ui::except(h) != except
                    || ui::game_mode(h) != games
                    || (games && !apps::same_names(&keep, &draft_keep))))
                {
                    label(
                        status,
                        if !ui::except(h) && categories[current].is_empty() && !ui::automatic(h) {
                            "Choose at least one app and save settings."
                        } else {
                            "Save your app selection first."
                        },
                    );
                    continue;
                }
                let result = changes.borrow_mut().apply(&names, except, games, &keep);
                match result {
                    Ok((0, 0)) if changes.borrow().count() == 0 => {
                        label(status, "No matching playback sessions. Start audio and try again.")
                    }
                    Ok((0, _)) if changes.borrow().count() == 0 => {
                        label(status, "Matching apps are already muted in Windows.")
                    }
                    Ok((n, _)) => label(
                        status,
                        &format!("Muted {} sessions. {} failed.", changes.borrow().count(), n),
                    ),
                    Err(_) => label(status, "Unable to access Windows audio."),
                }
            }
            _ => {
                if IsDialogMessageW(h, &msg) == 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        if action == 3 {
            label(
                toggle,
                if changes.borrow().count() > 0 {
                    "Restore audio"
                } else {
                    "Toggle mute"
                },
            );
        }
    }
    drop(changes);
    keys::release(h, key);
    Shell_NotifyIconW(NIM_DELETE, &tray);
    DestroyWindow(h);
}

#[cfg(test)]
mod selection_tests {
    use super::*;

    #[test]
    fn both_modes_remember_multiple_and_empty_exceptions() {
        for except in [false, true] {
            for protected in [vec![], vec!["Brave.exe".into(), "Discord.exe".into()]] {
                let lists = [vec!["game.exe".into()], protected];
                let records = list_records(&lists, except, true);
                assert_eq!(
                    read_lists(records.iter().map(String::as_str), except),
                    (lists, true)
                );
            }
        }
    }

    #[test]
    fn legacy_settings_distinguish_first_use_from_a_saved_exception() {
        assert!(!read_lists(["game.exe", ":keep:steam.exe"].into_iter(), false).1);
        let expected = ([vec![], vec!["Music.exe".to_owned()]], true);
        assert_eq!(read_lists(["Music.exe"].into_iter(), true), expected);
        assert_eq!(
            read_lists([":except:Music.exe"].into_iter(), false),
            expected
        );
    }
}
