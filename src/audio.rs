use std::{collections::BTreeSet, fs, io::Write, path::PathBuf};
use windows::{
    core::{Interface, Result},
    Win32::{Media::Audio::*, System::Com::*},
};
use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::*};

pub type Volume = ISimpleAudioVolume;
pub fn matches_target(name: &str, names: &[String], except: bool) -> bool {
    names.iter().any(|n| n.eq_ignore_ascii_case(name)) != except
}

fn should_mute(name: &str, names: &[String], except: bool, auto: bool, keep: &[String]) -> bool {
    if except {
        return matches_target(name, names, true);
    }
    !keep.iter().any(|k| k.eq_ignore_ascii_case(name))
        && (auto || matches_target(name, names, false))
}

pub(crate) unsafe fn executable(pid: u32) -> Option<String> {
    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if h.is_null() {
        return None;
    }
    let mut buf = [0u16; 32768];
    let mut n = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut n);
    CloseHandle(h);
    if ok == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..n as usize]))
}

// Only enumerate render endpoints. Inaccessible sessions are never guessed.
pub unsafe fn sessions(games: bool) -> Result<Vec<(String, Volume, bool)>> {
    let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let outputs = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
    let mut rows = vec![];
    let mut processes = std::collections::HashMap::new();
    for i in 0..outputs.GetCount()? {
        let Ok(manager) = outputs
            .Item(i)
            .and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None))
        else {
            continue;
        };
        let Ok(list) = manager.GetSessionEnumerator() else {
            continue;
        };
        for j in 0..list.GetCount()? {
            let Ok(s) = list
                .GetSession(j)
                .and_then(|c| c.cast::<IAudioSessionControl2>())
            else {
                continue;
            };
            let Ok(v) = s.cast::<Volume>() else { continue };
            if s.IsSystemSoundsSession().0 == 0 {
                rows.push(("System sounds".into(), v, false));
                continue;
            }
            let Ok(pid) = s.GetProcessId() else { continue };
            // One process may own several streams on several outputs. Scope
            // the cache to this toggle so reused process IDs cannot go stale.
            let entry = processes.entry(pid).or_insert_with(|| {
                let image = executable(pid)?;
                let path = std::path::Path::new(&image);
                Some((
                    path.file_name()?.to_string_lossy().into_owned(),
                    games && crate::games::detected(path),
                ))
            });
            if let Some((name, game)) = entry.as_ref() {
                rows.push((name.clone(), v, *game));
            }
        }
    }
    Ok(rows)
}

fn retry_restore(code: windows::core::HRESULT) -> bool {
    // An invalidated endpoint no longer accepts calls on the old interface.
    !matches!(
        code,
        AUDCLNT_E_DEVICE_INVALIDATED
            | AUDCLNT_E_RESOURCES_INVALIDATED
            | AUDCLNT_E_SERVICE_NOT_RUNNING
    )
}

// Unlike a PID or session instance ID, this identifies the persisted mixer
// session across restarts and distinguishes different output devices.
unsafe fn identifier(v: &Volume) -> Option<String> {
    let p = v
        .cast::<IAudioSessionControl2>()
        .ok()?
        .GetSessionIdentifier()
        .ok()?;
    let id = p.to_string().ok();
    CoTaskMemFree(Some(p.0.cast()));
    id.filter(|s| !s.is_empty() && !s.contains(['\r', '\n']))
}

struct Journal {
    path: PathBuf,
    pending: BTreeSet<String>,
}

impl Journal {
    fn load(path: PathBuf) -> std::io::Result<Self> {
        let pending = match fs::read_to_string(&path) {
            Ok(text) => text.lines().map(String::from).collect(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => BTreeSet::new(),
            Err(e) => return Err(e),
        };
        Ok(Self { path, pending })
    }
    fn save(&self) -> std::io::Result<()> {
        if self.pending.is_empty() {
            return match fs::remove_file(&self.path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                result => result,
            };
        }
        let temp = self.path.with_extension("tmp");
        // A crash can leave a partial temp file. Never truncate an existing link.
        let _ = fs::remove_file(&temp);
        let mut file = fs::File::create_new(&temp)?;
        for id in &self.pending {
            writeln!(file, "{id}")?;
        }
        file.sync_all()?;
        drop(file);
        fs::rename(temp, &self.path)
    }
}

pub struct Changes {
    active: Vec<(String, Volume)>,
    journal: Journal,
}
impl Changes {
    pub fn new(folder: &std::path::Path) -> std::io::Result<Self> {
        Ok(Self {
            active: vec![],
            journal: Journal::load(folder.join("audio-recovery.txt"))?,
        })
    }
    pub fn count(&self) -> usize {
        self.active.len()
    }
    pub fn needs_recovery(&self) -> bool {
        self.active.is_empty() && !self.journal.pending.is_empty()
    }
    pub unsafe fn recover(&mut self) {
        if !self.needs_recovery() {
            return;
        }
        let Ok(rows) = sessions(false) else { return };
        let before = self.journal.pending.len();
        let mut restored = BTreeSet::new();
        let mut failed = BTreeSet::new();
        for (_, v, _) in rows {
            let Some(id) = identifier(&v) else { continue };
            if !self.journal.pending.contains(&id) {
                continue;
            }
            match v.GetMute() {
                Ok(m) if !m.as_bool() => {
                    restored.insert(id);
                }
                Ok(_) if v.SetMute(false, std::ptr::null()).is_ok() => {
                    restored.insert(id);
                }
                _ => {
                    failed.insert(id);
                }
            }
        }
        for id in restored.difference(&failed) {
            self.journal.pending.remove(id);
        }
        if before != self.journal.pending.len() {
            let _ = self.journal.save();
        }
    }
    pub unsafe fn apply(
        &mut self,
        names: &[String],
        except: bool,
        games: bool,
        keep: &[String],
    ) -> Result<(usize, usize)> {
        self.recover();
        let mut already_muted = 0;
        let mut failed = 0;
        let mut candidates = vec![];
        for (name, v, game) in sessions(games && !except)? {
            if !should_mute(&name, names, except, game, if games { keep } else { &[] }) {
                continue;
            }
            match v.GetMute() {
                Ok(m) if m.as_bool() => already_muted += 1,
                Ok(_) => {
                    if let Some(id) = identifier(&v) {
                        candidates.push((id, v))
                    } else {
                        failed += 1
                    }
                }
                Err(_) => failed += 1,
            }
        }
        if candidates.is_empty() {
            return Ok((failed, already_muted));
        }
        // Commit the recovery set before the first mixer change.
        let previous = self.journal.pending.clone();
        self.journal
            .pending
            .extend(candidates.iter().map(|(id, _)| id.clone()));
        if let Err(e) = self.journal.save() {
            self.journal.pending = previous;
            return Err(e.into());
        }
        self.journal.pending = previous;
        for (id, v) in candidates {
            if v.SetMute(true, std::ptr::null()).is_ok() {
                self.journal.pending.insert(id.clone());
                self.active.push((id, v));
            } else {
                failed += 1
            }
        }
        if failed > 0 {
            let _ = self.journal.save();
        }
        Ok((failed, already_muted))
    }
    pub unsafe fn restore(&mut self) -> usize {
        let mut lost = 0;
        let mut unresolved = BTreeSet::new();
        self.active
            .retain(|(id, v)| match v.SetMute(false, std::ptr::null()) {
                Ok(()) => {
                    self.journal.pending.remove(id);
                    false
                }
                Err(e) => {
                    unresolved.insert(id.clone());
                    if retry_restore(e.code()) {
                        true
                    } else {
                        lost += 1;
                        false
                    }
                }
            });
        self.journal.pending.extend(unresolved);
        let _ = self.journal.save();
        lost
    }
}
impl Drop for Changes {
    fn drop(&mut self) {
        if !self.active.is_empty() {
            unsafe {
                self.restore();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manual_keep_beats_steam_and_saved_targets() {
        let keep = ["Steam.exe".into()];
        assert!(!should_mute("steam.exe", &keep, false, true, &keep));
        assert!(should_mute("new.exe", &[], false, true, &keep));
        assert!(!should_mute("Discord.exe", &[], false, false, &keep));
        assert!(should_mute("steam.exe", &[], false, true, &[]));
    }
    #[test]
    fn dead_endpoints_do_not_block_future_toggles() {
        assert!(!retry_restore(AUDCLNT_E_DEVICE_INVALIDATED));
        assert!(!retry_restore(AUDCLNT_E_RESOURCES_INVALIDATED));
        assert!(retry_restore(windows::core::HRESULT(0x80004005u32 as i32)));
    }
    #[test]
    fn include() {
        let names = ["game.exe".into(), "music.exe".into()];
        assert!(matches_target("GAME.exe", &names, false));
        assert!(!matches_target("Discord.exe", &names, false))
    }
    #[test]
    fn exclude() {
        let names = ["Discord.exe".into()];
        assert!(!matches_target("discord.exe", &names, true));
        assert!(matches_target("game.exe", &names, true))
    }
    #[test]
    fn multiple_exceptions_and_empty_modes() {
        let apps = ["Discord.exe".into(), "music.exe".into()];
        assert!(!should_mute("discord.exe", &apps, true, true, &[]));
        assert!(!should_mute("Music.exe", &apps, true, false, &[]));
        assert!(should_mute(
            "game.exe",
            &apps,
            true,
            false,
            &["game.exe".into()]
        ));
        assert!(matches_target("game.exe", &[], true));
        assert!(!matches_target("game.exe", &[], false));
    }
}
