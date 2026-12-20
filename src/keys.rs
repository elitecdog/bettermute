use super::*;
use windows_sys::Win32::UI::Input::*;

// (scan code, dedicated virtual key, keypad virtual key, label).
// Windows reports the same virtual key for both locations with Num Lock off.
const PAIRS: [(usize, usize, usize, &str); 6] = [
    (0x49, 0x21, 0x69, "Page Up"),
    (0x51, 0x22, 0x63, "Page Down"),
    (0x52, 0x2d, 0x60, "Insert"),
    (0x53, 0x2e, 0x6e, "Delete"),
    (0x47, 0x24, 0x67, "Home"),
    (0x4f, 0x23, 0x61, "End"),
];
fn location(scan: usize, extended: bool) -> Option<usize> {
    PAIRS
        .iter()
        .find(|p| p.0 == scan)
        .map(|p| if extended { p.1 } else { p.2 })
}
pub fn capture(vk: usize, l: isize) -> usize {
    let scan = (l as usize >> 16) & 255;
    location(scan, l & (1 << 24) != 0).unwrap_or(vk)
}
const MOUSE4: usize = 0x05;
const MOUSE5: usize = 0x06;
pub fn mouse(key: usize) -> bool {
    matches!(key & 255, MOUSE4 | MOUSE5)
}
pub fn side_button(w: usize) -> Option<usize> {
    match (w >> 16) & 0xffff {
        1 => Some(MOUSE4),
        2 => Some(MOUSE5),
        _ => None,
    }
}
// RAWMOUSE carries button transitions as independent bits, including
// packets where both buttons change. Ignore movement and other buttons.
fn mouse_event(flags: u16, key: usize) -> Option<(usize, bool)> {
    let vk = key & 255;
    let down = match vk {
        MOUSE4 => 0x40,
        MOUSE5 => 0x100,
        _ => return None,
    };
    if flags & (down << 1) != 0 {
        Some((vk, false))
    } else if flags & down != 0 {
        Some((vk, true))
    } else {
        None
    }
}
pub fn physical(code: usize) -> bool {
    mouse(code) || PAIRS.iter().any(|p| p.1 == code & 255 || p.2 == code & 255)
}
pub unsafe fn name(code: usize) -> String {
    let vk = code & 255;
    if mouse(vk) {
        return format!("Mouse {}", vk - 1);
    }
    if let Some(p) = PAIRS.iter().find(|p| p.1 == vk) {
        return p.3.into();
    }
    if (0x60..=0x69).contains(&vk) {
        return format!("Num {}", vk - 0x60);
    }
    if vk == 0x6e {
        return "Num Decimal".into();
    }
    let sc = MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC_EX);
    let bits = ((sc & 255) << 16) | if sc >> 8 == 0xe0 { 1 << 24 } else { 0 };
    let mut buf = [0u16; 64];
    let n = GetKeyNameTextW(bits as i32, buf.as_mut_ptr(), 64);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn dedicated(key: usize) -> bool {
    matches!(key,MOUSE4 | MOUSE5 | 0x21..=0x24 | 0x2d | 0x2e | 0x70..=0x87)
}
// RegisterHotKey consumes input. Observe all other standalone keys via Raw Input.
pub fn use_listener(key: usize) -> bool {
    key & 0x700 == 0 || physical(key)
}
pub unsafe fn listen(h: HWND, key: usize) -> bool {
    if dedicated(key) {
        let hooked = exclusive::install(h, key);
        // A game can prevent delivery to the desktop hook. Keep it for
        // Back/Forward suppression, and listen for device events as well.
        return (mouse(key) && raw_device(h, key)) || hooked;
    }
    raw_device(h, key)
}
unsafe fn raw_device(h: HWND, key: usize) -> bool {
    let device = RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: if mouse(key) { 2 } else { 6 },
        dwFlags: if h.is_null() {
            RIDEV_REMOVE
        } else {
            RIDEV_INPUTSINK
        },
        hwndTarget: h,
    };
    RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) != 0
}
pub unsafe fn release(h: HWND, key: usize) {
    if dedicated(key) {
        exclusive::remove();
        if mouse(key) {
            raw_device(null_mut(), key);
        }
    } else if use_listener(key) {
        raw_device(null_mut(), key);
    } else {
        UnregisterHotKey(h, 1);
    }
}
pub unsafe fn event(l: isize, key: usize) -> Option<(usize, bool)> {
    let mut raw: RAWINPUT = zeroed();
    let mut size = size_of::<RAWINPUT>() as u32;
    let n = GetRawInputData(
        l as HRAWINPUT,
        RID_INPUT,
        &mut raw as *mut _ as _,
        &mut size,
        size_of::<RAWINPUTHEADER>() as u32,
    );
    if n == u32::MAX {
        return None;
    }
    if raw.header.dwType == RIM_TYPEMOUSE {
        return mouse_event(raw.data.mouse.Anonymous.Anonymous.usButtonFlags, key);
    }
    if raw.header.dwType != RIM_TYPEKEYBOARD || mouse(key) {
        return None;
    }
    let k = raw.data.keyboard;
    let vk = location(k.MakeCode as usize, k.Flags & 2 != 0).unwrap_or(k.VKey as usize);
    if vk != key & 255 {
        return None;
    }
    Some((vk, k.Flags & 1 == 0))
}
#[derive(Default)]
pub struct Press {
    held: bool,
}
impl Press {
    pub fn trigger(
        &mut self,
        key: usize,
        vk: usize,
        down: bool,
        mods: usize,
        recording: bool,
    ) -> bool {
        if key & 255 != vk {
            return false;
        }
        let first = down && !self.held;
        self.held = down;
        first && !recording && key & 0x700 == mods
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn standalone_policy() {
        for vk in 1..=255 {
            let nav = PAIRS.iter().any(|p| p.1 == vk);
            assert_eq!(
                dedicated(vk),
                mouse(vk) || nav || (VK_F1 as usize..=VK_F24 as usize).contains(&vk)
            );
            assert!(use_listener(vk));
            for mods in [256, 512, 1024, 1792] {
                assert!(!dedicated(vk | mods));
            }
        }
        assert!(!use_listener(512 | 0x57)); // Ctrl+W remains a registered combination.
    }
    #[test]
    fn side_buttons() {
        for (id, key, down, label) in [(1, MOUSE4, 0x40, "Mouse 4"), (2, MOUSE5, 0x100, "Mouse 5")]
        {
            assert_eq!(side_button(id << 16), Some(key));
            assert_eq!(unsafe { name(key) }, label);
            assert!(physical(key | 512));
            assert_eq!(mouse_event(0, key), None);
            assert_eq!(mouse_event(0x3f, key), None);
            assert_eq!(mouse_event(down, 11 - key), None);
            let mut press = Press::default();
            for (bits, expected) in [
                (down, true),
                (down, false),
                (down << 1, false),
                (down, true),
            ] {
                let (vk, held) = mouse_event(bits, key).unwrap();
                assert_eq!(press.trigger(key | 512, vk, held, 512, false), expected);
            }
        }
    }
    #[test]
    fn dedicated_and_keypad() {
        for (scan, key, num, title) in PAIRS {
            let bits = (scan << 16) as isize;
            assert_eq!(capture(key, bits | 1 << 24), key);
            assert_eq!(capture(key, bits), num);
            assert_eq!(capture(num, bits), num);
            assert_eq!(unsafe { name(key) }, title);
            assert_ne!(unsafe { name(num) }, title);
            let mut p = Press::default();
            assert!(!p.trigger(key, num, true, 0, false));
            assert!(p.trigger(key, key, true, 0, false));
            assert!(!p.trigger(key, key, true, 0, false));
            assert!(!p.trigger(key, key, false, 0, false));
            assert!(p.trigger(key, key, true, 0, false));
        }
    }
    #[test]
    fn modifier_and_capture() {
        let mut p = Press::default();
        assert!(!p.trigger(0x221, 0x21, true, 0, false));
        p.trigger(0x221, 0x21, false, 0, false);
        assert!(!p.trigger(0x221, 0x21, true, 512, true));
        p.trigger(0x221, 0x21, false, 512, false);
        assert!(p.trigger(0x221, 0x21, true, 512, false));
        assert_eq!(capture(0x4d, 0x320000), 0x4d);
    }
}

// Raw Input cannot cancel an event. Only standalone location-sensitive
// shortcuts need this filter. Callbacks run on the installing UI thread.
pub mod exclusive {
    use super::*;
    use std::cell::Cell;
    #[derive(Clone, Copy, Default, Debug, PartialEq)]
    enum Action {
        #[default]
        Pass,
        Consume,
        Toggle,
    }
    #[derive(Clone, Copy, Default)]
    struct Filter {
        key: usize,
        held: Option<bool>,
        recording: bool,
        last_hook: Option<u32>,
        mouse_down: Option<(u32, bool)>,
    }
    impl Filter {
        fn side_event(
            &mut self,
            vk: usize,
            down: bool,
            modified: bool,
            time: u32,
            hook: bool,
        ) -> Action {
            if vk != self.key {
                return Action::Pass;
            }
            // Hook callbacks may run before older WM_INPUT packets are dequeued.
            // Both timestamps use the Windows message clock, which wraps at 32 bits.
            if hook {
                self.last_hook = Some(time);
            } else if self.last_hook.is_some_and(|last| {
                let age = last.wrapping_sub(time);
                age < 10_000 && (age != 0 || down)
            }) {
                return Action::Pass;
            }
            // Side buttons have no keyboard-style repeat. A fresh edge from
            // the same stream recovers if focus changed before button-up.
            if down {
                if self.mouse_down.is_some_and(|(last, source)| {
                    let elapsed = time.wrapping_sub(last);
                    (source == hook && elapsed != 0) || (50..0x80000000).contains(&elapsed)
                }) {
                    self.held = None;
                }
                self.mouse_down = Some((time, hook));
            } else {
                self.mouse_down = None;
            }
            self.handle(vk, down, modified)
        }
        fn handle(&mut self, vk: usize, down: bool, modified: bool) -> Action {
            if self.key != vk {
                return Action::Pass;
            }
            if !down {
                return if self.held.take() == Some(true) {
                    Action::Consume
                } else {
                    Action::Pass
                };
            }
            // Keep the decision made on the first down even if Ctrl is released first.
            if let Some(taken) = self.held {
                return if taken { Action::Consume } else { Action::Pass };
            }
            let taken = !modified && !self.recording;
            self.held = Some(taken);
            if taken {
                Action::Toggle
            } else {
                Action::Pass
            }
        }
    }
    thread_local! {
    static FILTER:Cell<Filter>=Cell::new(Filter::default());
    static HOOK:Cell<HHOOK>=const{Cell::new(null_mut())};
    static TARGET:Cell<HWND>=const{Cell::new(null_mut())};
    }
    pub fn recording(value: bool) {
        let mut filter = FILTER.get();
        filter.recording = value;
        FILTER.set(filter);
    }
    pub fn raw_side(vk: usize, down: bool, modified: bool, time: u32) -> bool {
        let mut f = FILTER.get();
        let action = f.side_event(vk, down, modified, time, false);
        FILTER.set(f);
        action == Action::Toggle
    }
    pub unsafe fn install(h: HWND, key: usize) -> bool {
        debug_assert!(dedicated(key));
        FILTER.set(Filter {
            key: key & 255,
            ..Default::default()
        });
        TARGET.set(h);
        let kind = if mouse(key) {
            WH_MOUSE_LL
        } else {
            WH_KEYBOARD_LL
        };
        let hook = SetWindowsHookExW(kind, Some(callback), GetModuleHandleW(null()), 0);
        HOOK.set(hook);
        !hook.is_null()
    }
    pub unsafe fn remove() {
        let hook = HOOK.replace(null_mut());
        if !hook.is_null() {
            UnhookWindowsHookEx(hook);
        }
        FILTER.set(Filter::default());
        TARGET.set(null_mut());
    }
    unsafe extern "system" fn callback(code: i32, w: usize, l: isize) -> isize {
        if code == 0 {
            let msg = w as u32;
            let candidate = match msg {
                WM_XBUTTONDOWN | WM_XBUTTONUP => {
                    let event = &*(l as *const MSLLHOOKSTRUCT);
                    side_button(event.mouseData as usize).map(|vk| (vk, msg == WM_XBUTTONDOWN))
                }
                WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => {
                    let k = &*(l as *const KBDLLHOOKSTRUCT);
                    if (0x70..=0x87).contains(&k.vkCode) {
                        Some(k.vkCode as usize)
                    } else {
                        location(k.scanCode as usize, k.flags & LLKHF_EXTENDED != 0)
                    }
                    .map(|vk| (vk, matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN)))
                }
                _ => None,
            };
            if let Some((vk, down)) = candidate {
                let mut f = FILTER.get();
                if vk == f.key {
                    let modified = down
                        && f.held.is_none()
                        && [16, 17, 18, 91, 92]
                            .iter()
                            .any(|k| GetAsyncKeyState(*k) < 0);
                    let action = if mouse(vk) {
                        f.side_event(
                            vk,
                            down,
                            modified,
                            (*(l as *const MSLLHOOKSTRUCT)).time,
                            true,
                        )
                    } else {
                        f.handle(vk, down, modified)
                    };
                    FILTER.set(f);
                    match action {
                        Action::Toggle => {
                            PostMessageW(TARGET.get(), WM_APP + 1, 3, 0);
                            return 1;
                        }
                        Action::Consume => return 1,
                        Action::Pass => (),
                    }
                }
            }
        }
        CallNextHookEx(null_mut(), code, w, l)
    }
    #[test]
    fn captured_mouse_and_queued_duplicates_toggle_once() {
        use Action::*;
        for key in [MOUSE4, MOUSE5] {
            let mut f = Filter {
                key,
                ..Default::default()
            };
            assert_eq!(f.side_event(key, true, false, 10, true), Toggle);
            assert_eq!(f.side_event(key, false, false, 20, true), Consume);
            assert_eq!(f.side_event(key, true, false, 10, false), Pass);
            assert_eq!(f.side_event(key, false, false, 20, false), Pass);
            assert_eq!(f.side_event(key, true, false, 21, false), Toggle);
            assert_eq!(f.side_event(key, true, false, 22, true), Consume);
            assert_eq!(f.side_event(key, false, false, 23, false), Consume);
            assert_eq!(f.side_event(key, true, false, 24, false), Toggle);
            f.side_event(key, false, false, 25, false);
            f.recording = true;
            assert_eq!(f.side_event(key, true, false, 26, false), Pass);
        }
    }
    #[test]
    fn registered_background_mouse_survives_hook_loss() {
        unsafe {
            let window = || {
                CreateWindowExW(
                    0,
                    wide("STATIC").as_ptr(),
                    null(),
                    WS_POPUP,
                    0,
                    0,
                    10,
                    10,
                    null_mut(),
                    null_mut(),
                    GetModuleHandleW(null()),
                    null(),
                )
            };
            let sink = window();
            let game = window();
            assert!(!sink.is_null() && !game.is_null());
            SetCapture(game);
            assert_eq!(GetCapture(), game);
            assert!(listen(sink, MOUSE5));
            let mut devices: [RAWINPUTDEVICE; 8] = zeroed();
            let mut count = devices.len() as u32;
            assert_ne!(
                GetRegisteredRawInputDevices(
                    devices.as_mut_ptr(),
                    &mut count,
                    size_of::<RAWINPUTDEVICE>() as u32
                ),
                u32::MAX
            );
            assert!(devices.iter().any(|d| d.hwndTarget == sink
                && d.usUsage == 2
                && d.dwFlags & RIDEV_INPUTSINK != 0));
            assert_ne!(UnhookWindowsHookEx(HOOK.replace(null_mut())), 0);
            // Feed synthetic device flags without sending clicks to the user's foreground app.
            for (time, flags, expected) in [
                (1, 0x100, true),
                (2, 0x200, false),
                (3, 0x100, true),
                (4, 0x200, false),
            ] {
                let (vk, down) = mouse_event(flags, MOUSE5).unwrap();
                assert_eq!(raw_side(vk, down, false, time), expected);
            }
            release(sink, MOUSE5);
            ReleaseCapture();
            DestroyWindow(game);
            DestroyWindow(sink);
        }
    }
    #[test]
    fn lost_release_and_wrapping_clock_do_not_stick() {
        let mut f = Filter {
            key: MOUSE5,
            ..Default::default()
        };
        assert_eq!(
            f.side_event(MOUSE5, true, false, u32::MAX - 8, true),
            Action::Toggle
        );
        assert_eq!(
            f.side_event(MOUSE5, false, false, u32::MAX - 2, true),
            Action::Consume
        );
        assert_eq!(f.side_event(MOUSE5, true, false, 2, false), Action::Toggle);
        assert_eq!(
            f.side_event(MOUSE5, true, false, 120, false),
            Action::Toggle
        );
    }
    #[test]
    fn exclusive_side_button_only_consumes_its_own_press_and_release() {
        use Action::*;
        for (key, other) in [(MOUSE4, MOUSE5), (MOUSE5, MOUSE4)] {
            assert!(dedicated(key));
            assert!(!dedicated(key | 512));
            let mut f = Filter {
                key,
                ..Default::default()
            };
            assert_eq!(f.handle(key, true, false), Toggle);
            assert_eq!(f.handle(other, true, false), Pass);
            assert_eq!(f.handle(other, false, false), Pass);
            assert_eq!(f.handle(key, true, false), Consume);
            assert_eq!(f.handle(key, false, false), Consume);
            assert_eq!(f.handle(key, true, true), Pass);
            assert_eq!(f.handle(key, false, false), Pass);
        }
    }
    #[test]
    fn exclusive_button_lifecycle() {
        use Action::*;
        for key in [0x21, 0x22, 0x2d, 0x2e, 0x24, 0x23, 0x70, 0x7b, 0x87] {
            let mut f = Filter {
                key,
                ..Default::default()
            };
            assert_eq!(f.handle(0x69, true, false), Pass);
            assert_eq!(f.handle(key, true, false), Toggle);
            assert_eq!(f.handle(key, true, false), Consume);
            assert_eq!(f.handle(key, false, true), Consume);
            assert_eq!(f.handle(key, true, true), Pass);
            assert_eq!(f.handle(key, true, false), Pass);
            assert_eq!(f.handle(key, false, false), Pass);
            f.recording = true;
            assert_eq!(f.handle(key, true, false), Pass);
            assert_eq!(f.handle(key, false, false), Pass);
        }
    }
}
