//! Discovery is separate from muting: a silent window can be selected
//! before it creates a playback session.
use crate::{audio, games};
use std::{collections::HashSet, path::Path};
use windows_sys::Win32::{
    Foundation::*, System::Threading::GetCurrentProcessId, UI::WindowsAndMessaging::*,
};

unsafe extern "system" fn collect_window(h: HWND, data: LPARAM) -> BOOL {
    if IsWindowVisible(h) == 0 || GetWindowTextLengthW(h) == 0 {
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
        if game {
            self.games.insert(name.to_ascii_lowercase());
        }
        self.names.push(name)
    }
    fn merge(&mut self, choices: &[&[String]]) {
        for group in choices {
            self.names.extend_from_slice(group);
        }
        self.names.sort_by_key(|s| s.to_ascii_lowercase());
        self.names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    }
    pub fn game(&self, name: &str) -> bool {
        self.games.contains(&name.to_ascii_lowercase())
    }
    pub unsafe fn scan(choices: &[&[String]]) -> (Self, bool) {
        let mut catalog = Self::default();
        let mut pids = HashSet::<u32>::new();
        let windows_ok = EnumWindows(Some(collect_window), &mut pids as *mut _ as LPARAM) != 0;
        for pid in pids {
            if let Some(path) = audio::executable(pid) {
                let path = Path::new(&path);
                if let Some(file) = path.file_name() {
                    catalog.add(file.to_string_lossy().into_owned(), games::detected(path));
                }
            }
        }
        let playback = audio::sessions(true);
        let complete = windows_ok && playback.is_ok();
        if let Ok(rows) = playback {
            for (name, _, game) in rows {
                catalog.add(name, game);
            }
        }
        catalog.merge(choices);
        (catalog, complete)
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
    fn casing_does_not_make_saved_choices_dirty() {
        assert!(same_names(&["Chrome.exe".into()], &["chrome.exe".into()]));
        assert!(!same_names(&["chrome.exe".into()], &["brave.exe".into()]));
        assert!(!same_names(&[], &["brave.exe".into()]));
    }
    #[test]
    fn silent_windows_playback_and_saved_rules_share_one_list() {
        let mut c = Catalog::default();
        c.add("brave.exe".into(), false);
        c.add("Chrome.exe".into(), false);
        c.add("steam.exe".into(), true);
        c.add("STEAM.EXE".into(), false);
        c.merge(&[
            &["chrome.exe".into()],
            &["Discord.exe".into()],
            &["offline.exe".into()],
        ]);
        assert_eq!(
            c.names,
            [
                "brave.exe",
                "Chrome.exe",
                "Discord.exe",
                "offline.exe",
                "steam.exe"
            ]
        );
        assert!(c.game("STEAM.exe"));
        assert!(!c.game("brave.exe"));
    }
}
