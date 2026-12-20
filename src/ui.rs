use super::*;
const BG: u32 = 0x1d1526;
const PANEL: u32 = 0x30233e;
const INK: u32 = 0xfff6ef;
const SUB: u32 = 0xd1bddb;
const PEACH: u32 = 0xffbe97;
const LILAC: u32 = 0xd9b6ff;
fn rgb(v: u32) -> u32 {
    v.swap_bytes() >> 8
}
fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
unsafe fn shape(dc: HDC, r: RECT, c: u32, d: i32) {
    let b = CreateSolidBrush(rgb(c));
    let old = SelectObject(dc, b);
    let p = SelectObject(dc, GetStockObject(NULL_PEN));
    RoundRect(dc, r.left, r.top, r.right + 1, r.bottom + 1, d, d);
    SelectObject(dc, p);
    SelectObject(dc, old);
    DeleteObject(b);
}
unsafe fn text(dc: HDC, mut r: RECT, s: &str, size: i32, weight: i32, color: u32, center: bool) {
    let f = CreateFontW(
        -size,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        wide(if weight == 0 {
            "Segoe MDL2 Assets"
        } else {
            "Segoe UI"
        })
        .as_ptr(),
    );
    let old = SelectObject(dc, f);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, rgb(color));
    DrawTextW(
        dc,
        wide(s).as_ptr(),
        -1,
        &mut r,
        DT_SINGLELINE
            | DT_VCENTER
            | DT_END_ELLIPSIS
            | DT_NOPREFIX
            | if center { DT_CENTER } else { 0 },
    );
    SelectObject(dc, old);
    DeleteObject(f);
}
pub unsafe fn paint(h: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let dc = BeginPaint(h, &mut ps);
    surface(h, dc);
    EndPaint(h, &ps);
}
pub unsafe fn surface(h: HWND, dc: HDC) {
    let mut client = zeroed::<RECT>();
    GetClientRect(h, &mut client);
    shape(dc, client, BG, 0);
    // Decode once for the UI thread and reuse across repaints.
    thread_local! {
        static HEADER: HICON = unsafe {
            let data=include_bytes!(concat!(env!("OUT_DIR"),"/header.dib"));
            CreateIconFromResourceEx(data.as_ptr(),data.len() as u32,1,0x30000,52,52,0)
        };
    }
    HEADER.with(|logo| {
        DrawIconEx(dc, 19, 14, *logo, 52, 52, 0, null_mut(), DI_NORMAL);
    });
    text(
        dc,
        rect(78, 13, 240, 52),
        "Better Mute",
        30,
        700,
        INK,
        false,
    );
    text(
        dc,
        rect(300, 7, 232, 24),
        "GLOBAL SHORTCUT",
        12,
        700,
        SUB,
        true,
    );
    text(
        dc,
        rect(26, 153, 510, 28),
        if except(h) {
            "Keep selected apps audible and mute everything else."
        } else {
            if game_mode(h) {
                "Steam apps and games mute by default. Click one to keep it on."
            } else {
                "Choose which apps go silent when you toggle mute."
            }
        },
        16,
        400,
        SUB,
        false,
    );
    shape(dc, rect(24, 195, 512, 309), PANEL, 22);
    text(
        dc,
        rect(43, 201, 260, 48),
        "Applications",
        20,
        650,
        INK,
        false,
    );
    if SendDlgItemMessageW(h, 12, LB_GETCOUNT, 0, 0) == 0 {
        text(
            dc,
            rect(32, 328, 496, 50),
            "Open an app, then click Refresh.",
            17,
            400,
            SUB,
            true,
        );
    }
}
pub unsafe fn automatic(h: HWND) -> bool {
    game_mode(h) && !except(h)
}
pub unsafe fn admin_mode(h: HWND) -> bool {
    !GetPropW(h, wide("admin").as_ptr()).is_null()
}
pub unsafe fn admin(h: HWND, on: bool) {
    SetPropW(h, wide("admin").as_ptr(), on as usize as HANDLE);
    InvalidateRect(GetDlgItem(h, 17), null(), 0);
}
pub unsafe fn game_mode(h: HWND) -> bool {
    !GetPropW(h, wide("games").as_ptr()).is_null()
}
pub unsafe fn games(h: HWND, on: bool) {
    SetPropW(h, wide("games").as_ptr(), on as usize as HANDLE);
    InvalidateRect(GetDlgItem(h, 14), null(), 0);
    InvalidateRect(h, null(), 0);
}
pub unsafe fn except(h: HWND) -> bool {
    GetPropW(h, wide("except").as_ptr()) != null_mut()
}
pub unsafe fn mode(h: HWND, on: bool) {
    SetPropW(h, wide("except").as_ptr(), on as usize as HANDLE);
    InvalidateRect(h, null(), 0);
    for i in [11, 12, 13] {
        InvalidateRect(GetDlgItem(h, i), null(), 0);
    }
}
unsafe fn speaker(dc: HDC, x: i32, y: i32, off: bool) {
    text(
        dc,
        rect(x, y, 32, 36),
        if off { "\u{e992}" } else { "\u{e767}" },
        22,
        0,
        if off { INK } else { LILAC },
        true,
    );
    if off {
        shape(dc, rect(x + 17, y + 7, 20, 22), 0x522739, 10);
        text(
            dc,
            rect(x + 17, y + 5, 20, 24),
            "×",
            22,
            700,
            0xff737f,
            true,
        );
    }
}
pub unsafe fn draw(h: HWND, d: &DRAWITEMSTRUCT) {
    let dc = d.hDC;
    let mut r = d.rcItem;
    let id = d.CtlID;
    let focus = d.itemState & ODS_FOCUS != 0;
    let pressed = d.itemState & ODS_SELECTED != 0;
    let hover = GetPropW(d.hwndItem, wide("hover").as_ptr()) as usize;
    let mut buf = [0u16; 512];
    if id == 12 {
        shape(dc, r, PANEL, 0);
        if d.itemID == u32::MAX {
            return;
        }
        let i = d.itemID as usize;
        let auto = automatic(h) && d.itemData != 0;
        let off = pressed != except(h);
        if SendMessageW(d.hwndItem, LB_GETTEXTLEN, i, 0) as usize >= buf.len() {
            return;
        }
        SendMessageW(d.hwndItem, LB_GETTEXT, i, buf.as_mut_ptr() as _);
        let name =
            String::from_utf16_lossy(&buf[..buf.iter().position(|v| *v == 0).unwrap_or(512)]);
        let y = r.top;
        r.top += 2;
        r.bottom -= 2;
        if focus {
            shape(dc, r, PEACH, 15);
            InflateRect(&mut r, -2, -2);
        }
        shape(
            dc,
            r,
            if hover == i + 1 {
                0x534066
            } else if pressed {
                0x49355e
            } else {
                0x392b48
            },
            13,
        );
        text(dc, rect(16, y, 274, 48), &name, 17, 600, INK, false);
        text(
            dc,
            rect(293, y, 112, 48),
            if auto && off {
                "Games Mute"
            } else if off {
                "Mute"
            } else {
                "Keep on"
            },
            15,
            600,
            if off { 0xffa6aa } else { LILAC },
            true,
        );
        speaker(dc, 405, y + 6, off);
        return;
    }
    let len = GetWindowTextW(d.hwndItem, buf.as_mut_ptr(), 512);
    let s = String::from_utf16_lossy(&buf[..len as usize]);
    let active = (id == 11 && !except(h)) || (id == 13 && except(h));
    let base = if id == 1 || id == 14 { PANEL } else { BG };
    shape(dc, r, base, 0);
    if id == 17 {
        let y = if pressed { 6 } else { 4 };
        let checked = admin_mode(h);
        let color = if checked || focus || hover != 0 {
            PEACH
        } else {
            SUB
        };
        shape(dc, rect(3, y, 18, 18), color, 5);
        if checked {
            text(dc, rect(3, y, 18, 18), "\u{e73e}", 14, 0, BG, true);
        } else {
            shape(dc, rect(5, y + 2, 14, 14), BG, 3);
        }
        text(dc, rect(29, y - 4, 180, 26), &s, 14, 600, color, false);
        return;
    }
    if id == 15 {
        if focus {
            shape(dc, r, PEACH, 12);
            InflateRect(&mut r, -2, -2);
        }
        shape(
            dc,
            r,
            if pressed {
                0x513c66
            } else if hover != 0 {
                PANEL
            } else {
                BG
            },
            10,
        );
        if pressed {
            OffsetRect(&mut r, 0, 1);
        }
        text(
            dc,
            r,
            &s,
            14,
            600,
            if hover != 0 || focus { PEACH } else { SUB },
            true,
        );
        return;
    }
    if id == 14 {
        let y = if pressed { 13 } else { 11 };
        if focus {
            shape(dc, r, PEACH, 14);
            InflateRect(&mut r, -2, -2);
        }
        shape(dc, r, if hover != 0 { 0x513c66 } else { PANEL }, 12);
        shape(
            dc,
            rect(12, y, 22, 22),
            if game_mode(h) { PEACH } else { SUB },
            6,
        );
        if game_mode(h) {
            text(dc, rect(12, y, 22, 22), "\u{e73e}", 16, 0, BG, true);
        } else {
            shape(dc, rect(14, y + 2, 18, 18), PANEL, 4);
        }
        text(
            dc,
            rect(43, y - 3, 118, 28),
            "Games Mute",
            16,
            600,
            INK,
            false,
        );
        return;
    }
    if id == 20 {
        text(dc, r, &s, 15, 500, SUB, true);
        return;
    }
    let (face, edge, ink) = match id {
        3 => (PEACH, 0xad6149, BG),
        2 => (LILAC, 0x8354ac, BG),
        _ if active => (0x7540bd, 0x482271, INK),
        _ => (0x423251, 0x100b16, INK),
    };
    if focus {
        shape(dc, r, INK, 20);
    }
    InflateRect(&mut r, -2, -2);
    let depth = if id == 2 || id == 3 { 5 } else { 3 };
    let mut shadow = r;
    shadow.top += depth;
    shape(dc, shadow, edge, 18);
    r.bottom -= depth;
    if pressed {
        OffsetRect(&mut r, 0, depth);
    }
    let lit = if hover != 0 && !pressed {
        face + 0x000908
    } else {
        face
    };
    shape(
        dc,
        r,
        if pressed {
            match id {
                3 => 0xf59d79,
                2 => 0xc69afa,
                _ => edge,
            }
        } else {
            lit
        },
        18,
    );
    if !pressed {
        shape(
            dc,
            rect(r.left + 10, r.top + 1, r.right - r.left - 20, 1),
            if id == 2 || id == 3 { INK } else { 0x987bad },
            0,
        );
    }
    text(
        dc,
        r,
        &s,
        if id == 2 || id == 3 { 20 } else { 16 },
        650,
        ink,
        true,
    );
}
unsafe extern "system" fn hover(c: HWND, m: u32, w: usize, l: isize, id: usize, _: usize) -> isize {
    if m == WM_SETCURSOR {
        SetCursor(LoadCursorW(null_mut(), IDC_HAND));
        return 1;
    }
    if m == WM_MOUSEMOVE || m == WM_MOUSELEAVE {
        let key = wide("hover");
        let n = if m == WM_MOUSELEAVE {
            0
        } else if id == 12 {
            let item = SendMessageW(c, LB_ITEMFROMPOINT, 0, l) as usize;
            if item >> 16 == 0 {
                item + 1
            } else {
                0
            }
        } else {
            1
        };
        if GetPropW(c, key.as_ptr()) as usize != n {
            SetPropW(c, key.as_ptr(), n as HANDLE);
            let mut t = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as _,
                dwFlags: TME_LEAVE,
                hwndTrack: c,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut t);
            InvalidateRect(c, null(), 0);
        }
    }
    DefSubclassProc(c, m, w, l)
}
pub unsafe fn watch(c: HWND, id: usize) {
    SetWindowSubclass(c, Some(hover), id, 0);
}
