//! Discovery is separate from muting: a silent window can be selected
//! before it creates a playback session.
use crate::{audio, games};
use std::{collections::HashSet, path::Path};
use windows_sys::Win32::{
    Foundation::*, Graphics::Dwm::*, System::Threading::GetCurrentProcessId,
    UI::WindowsAndMessaging::*,
};

fn task_window(style: u32, owned: bool, cloaked: u32) -> bool {
    cloaked == 0
        && style & WS_EX_TOOLWINDOW == 0
        && (style & WS_EX_APPWINDOW != 0 || (!owned && style & WS_EX_NOACTIVATE == 0))
}
pub fn display_name(name: &str) -> String {
    // Only the label is shortened. Rules use the full executable name.
    let stem = name
        .split('.')
        .find(|part| !part.is_empty())
        .unwrap_or(name);
    if stem.eq_ignore_ascii_case("steamwebhelper") {
        return "Steam".into();
    }
    let mut chars = stem.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

// Taskbar windows can temporarily have no caption while minimized or loading.
fn has_app_identity(style: u32, title_len: i32, minimized: bool) -> bool {
    title_len > 0 || minimized || style & WS_EX_APPWINDOW != 0
}
unsafe extern "system" fn collect_window(h: HWND, data: LPARAM) -> BOOL {
    let style = GetWindowLongW(h, GWL_EXSTYLE) as u32;
    if IsWindowVisible(h) == 0
        || !has_app_identity(style, GetWindowTextLengthW(h), IsIconic(h) != 0)
    {
        return 1;
    }
    let mut cloaked = 0u32;
    DwmGetWindowAttribute(
        h,
        DWMWA_CLOAKED as u32,
        (&mut cloaked as *mut u32).cast(),
        4,
    );
    if !task_window(style, !GetWindow(h, GW_OWNER).is_null(), cloaked) || h == GetShellWindow() {
        return 1;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    if pid != 0 && pid != GetCurrentProcessId() {
        (*(data as *mut HashSet<u32>)).insert(pid);
    }
    1
}

#[derive(Default)]
pub struct Catalog {
    pub names: Vec<String>,
    games: HashSet<String>,
}
impl Catalog {
    fn add(&mut self, name: String, game: bool) {
        if name.eq_ignore_ascii_case("explorer.exe") {
            return;
        }
        if game {
            self.games.insert(name.to_ascii_lowercase());
        }
        self.names.push(name)
    }
    // Replace only visible choices. A newly selected sole exception
    // also replaces a previously saved exception whose window is closed.
    pub fn update(&self, prior: &mut Vec<String>, visible: Vec<String>, single: bool) {
        if single && !visible.is_empty() {
            prior.clear()
        } else {
            prior.retain(|old| !self.names.iter().any(|n| n.eq_ignore_ascii_case(old)));
        }
        prior.extend(visible);
        prior.sort_by_key(|n| n.to_ascii_lowercase());
    }
    pub fn default_exception(&self, picked: &[String]) -> Option<&str> {
        if !picked.is_empty() {
            return None;
        }
        ["Discord.exe", "DiscordPTB.exe", "DiscordCanary.exe"]
            .into_iter()
            .find_map(|client| {
                self.names
                    .iter()
                    .find(|name| name.eq_ignore_ascii_case(client))
            })
            .map(String::as_str)
    }

    pub fn game(&self, name: &str) -> bool {
        self.games.contains(&name.to_ascii_lowercase())
    }
    pub unsafe fn scan(check_games: bool) -> (Self, bool) {
        let mut catalog = Self::default();
        let mut pids = HashSet::<u32>::new();
        let windows_ok = EnumWindows(Some(collect_window), &mut pids as *mut _ as LPARAM) != 0;
        for pid in pids {
            if let Some(path) = audio::executable(pid) {
                let path = Path::new(&path);
                if let Some(file) = path.file_name() {
                    catalog.add(
                        file.to_string_lossy().into_owned(),
                        check_games && games::detected(path),
                    );
                }
            }
        }
        catalog.names.sort_by_key(|s| s.to_ascii_lowercase());
        catalog.names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        (catalog, windows_ok)
    }
}
// Catalog and saved lists are both sorted by lowercase executable name.
pub fn same_names(a: &[String], b: &[String]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.eq_ignore_ascii_case(y))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discord_default_requires_an_open_client_and_no_prior_choice() {
        let mut apps = Catalog::default();
        apps.add("DiscordHelper.exe".into(), false);
        assert_eq!(apps.default_exception(&[]), None);
        apps.add("DiscordCanary.exe".into(), false);
        assert_eq!(apps.default_exception(&[]), Some("DiscordCanary.exe"));
        apps.add("discord.EXE".into(), false);
        assert_eq!(apps.default_exception(&[]), Some("discord.EXE"));
        assert_eq!(apps.default_exception(&["Brave.exe".into()]), None);
    }
    #[test]
    fn casing_does_not_make_saved_choices_dirty() {
        assert!(same_names(&["Chrome.exe".into()], &["chrome.exe".into()]));
        assert!(!same_names(&["chrome.exe".into()], &["brave.exe".into()]));
        assert!(!same_names(&[], &["brave.exe".into()]));
    }
    #[test]
    fn taskbar_filter() {
        assert!(!task_window(0x200000, false, 2)); // Shell-cloaked AWCC
        assert!(!task_window(WS_EX_TOOLWINDOW, false, 0));
        assert!(!task_window(WS_EX_NOACTIVATE, false, 0));
        assert!(!task_window(0, true, 0));
        assert!(task_window(WS_EX_APPWINDOW, true, 0));
        assert!(task_window(0, false, 0));
    }
    #[test]
    fn temporary_blank_titles() {
        assert!(has_app_identity(WS_EX_APPWINDOW, 0, false));
        assert!(has_app_identity(0, 0, true));
        assert!(!has_app_identity(0, 0, false));
    }
    #[test]
    fn labels() {
        assert_eq!(display_name("WhatsApp.Root.EXE"), "WhatsApp");
        assert_eq!(display_name("WhatsApp.Root"), "WhatsApp");
        assert_eq!(display_name("Discord"), "Discord");
        assert_eq!(display_name("brave.exe"), "Brave");
        assert_eq!(display_name("test.exe.config"), "Test");
    }
    #[test]
    fn label_capitalization() {
        assert_eq!(display_name("chrome.exe"), "Chrome");
        assert_eq!(display_name("ChatGPT.exe"), "ChatGPT");
        assert_eq!(display_name("écran.helper.exe"), "Écran");
    }
    #[test]
    fn explorer_is_hidden_and_steam_keeps_its_process_identity() {
        let mut catalog = Catalog::default();
        catalog.add("Explorer.EXE".into(), false);
        catalog.add("SteamWebHelper.exe".into(), true);
        assert_eq!(catalog.names, ["SteamWebHelper.exe"]);
        assert_eq!(display_name(&catalog.names[0]), "Steam");
        assert!(catalog.game("steamwebhelper.exe"));
        assert_eq!(display_name("steamwebhelper.exe"), "Steam");
    }
    #[test]
    fn hidden_choices() {
        let mut c = Catalog::default();
        c.add("chrome.exe".into(), false);
        let mut names = vec!["Chrome.exe".into(), "hidden.exe".into()];
        c.update(&mut names, vec![], false);
        assert_eq!(names, ["hidden.exe"]);
        c.update(&mut names, vec!["chrome.exe".into()], true);
        assert_eq!(names, ["chrome.exe"]);
    }
}
