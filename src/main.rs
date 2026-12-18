#![windows_subsystem = "windows"]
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
    let saved_exception = lines
        .clone()
        .find_map(|s| s.strip_prefix(":except:"))
        .filter(|s| !s.is_empty());
    let mut names: Vec<String> = lines
        .filter(|s| !s.is_empty() && !s.starts_with(":keep:") && !s.starts_with(":except:"))
        .map(String::from)
        .collect();
    names.sort_by_key(|s| s.to_ascii_lowercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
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
    button(11, 24, 91, 253, 56, "Mute selected");
    button(13, 283, 91, 253, 56, "Keep one on");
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
    let mut changes = audio::Changes::default();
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
        let default = if ui::except(h) {
            catalog.default_exception(picked)
        } else {
            None
        };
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
            if !protected && (manual || auto || default == Some(s.as_str())) {
                SendMessageW(list, LB_SETSEL, 1, i as _);
            }
        }
        SendMessageW(list, LB_SETTOPINDEX, top.max(0) as usize, 0);
    };
    let mut categories = [Vec::new(), Vec::new()];
    categories[except as usize] = names.clone();
    if !except {
        categories[1].extend(saved_exception.map(String::from));
    }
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
        let mut physical_press = false;
        if msg.message == WM_INPUT {
            if let Some((vk, down)) = keys::event(msg.lParam, key) {
                let mods = if GetAsyncKeyState(16) < 0 { 256 } else { 0 }
                    | if GetAsyncKeyState(17) < 0 { 512 } else { 0 }
                    | if GetAsyncKeyState(18) < 0 { 1024 } else { 0 };
                let win = GetAsyncKeyState(91) < 0 || GetAsyncKeyState(92) < 0;
                physical_press = press.trigger(key, vk, down, mods, capture || win);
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
        // A suggested Discord row follows the open windows until clicked or saved.
        if sync_list && (current == 0 || !categories[1].is_empty() || action == 2) {
            catalog.update(
                &mut categories[current],
                selected(&catalog.names),
                ui::except(h),
            );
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
            catalog.update(&mut draft_keep, visible_keep, false);
        }
        match action {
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
                    ui::mode(h, action == 13);
                    render(&categories[ui::except(h) as usize], &catalog, &draft_keep);
                    InvalidateRect(game_button, null(), 0);
                    label(status, "Choose your apps and save settings.");
                }
            }
            12 if ui::except(h) && msg.wParam >> 16 == LBN_SELCHANGE as usize => {
                let idx = SendMessageW(list, LB_GETCARETINDEX, 0, 0);
                SendMessageW(list, LB_SETSEL, 0, -1);
                SendMessageW(list, LB_SETSEL, 1, idx);
                if let Some(name) = catalog.names.get(idx as usize) {
                    categories[1] = vec![name.clone()];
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
                if changes.count() > 0 {
                    label(status, "Restore audio before changing settings.");
                    continue;
                }
                let picked = categories[current].clone();
                let protect = ui::except(h);
                let auto = ui::automatic(h) && !protect;
                if (!auto && picked.is_empty()) || protect && picked.len() != 1 {
                    label(
                        status,
                        "Select at least one app, or exactly one in exception mode.",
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
                let mut records = names.clone();
                if !except {
                    if let Some(app) = categories[1].first() {
                        records.push(format!(":except:{app}"));
                    }
                }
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
            3 if changes.count() > 0 => {
                let lost = changes.restore();
                label(
                    status,
                    if changes.count() == 0 && lost > 0 {
                        "Audio device disconnected. Check the Windows mixer."
                    } else if changes.count() == 0 {
                        "Audio restored."
                    } else {
                        "Some sessions failed to restore. Toggle to retry."
                    },
                );
            }
            3 => {
                if (!games && names.is_empty())
                    || (IsWindowVisible(h)!=0 && (!apps::same_names(&categories[current], &names)
                    || ui::except(h) != except
                    || ui::game_mode(h) != games
                    || (games && !apps::same_names(&keep, &draft_keep))))
                {
                    label(
                        status,
                        if categories[current].is_empty() && !ui::automatic(h) {
                            "Choose at least one app and save settings."
                        } else {
                            "Save your app selection first."
                        },
                    );
                    continue;
                }
                match changes.apply(&names, except, games, &keep) {
                    Ok((0, 0)) if changes.count() == 0 => {
                        label(status, "No matching playback sessions. Start audio and try again.")
                    }
                    Ok((0, _)) if changes.count() == 0 => {
                        label(status, "Matching apps are already muted in Windows.")
                    }
                    Ok((n, _)) => label(
                        status,
                        &format!("Muted {} sessions. {} failed.", changes.count(), n),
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
                if changes.count() > 0 {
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
