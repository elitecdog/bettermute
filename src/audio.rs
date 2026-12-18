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

#[derive(Default)]
pub struct Changes(Vec<Volume>);
impl Changes {
    pub fn count(&self) -> usize {
        self.0.len()
    }
    pub unsafe fn apply(
        &mut self,
        names: &[String],
        except: bool,
        games: bool,
        keep: &[String],
    ) -> Result<(usize, usize)> {
        let mut already_muted = 0;
        let mut failed = 0;
        for (name, v, game) in sessions(games && !except)? {
            if !should_mute(&name, names, except, game, if games { keep } else { &[] }) {
                continue;
            }
            match v.GetMute() {
                Ok(m) if m.as_bool() => already_muted += 1,
                Ok(_) if v.SetMute(true, std::ptr::null()).is_ok() => self.0.push(v),
                _ => failed += 1,
            }
        }
        Ok((failed, already_muted))
    }
    pub unsafe fn restore(&mut self) -> usize {
        let mut lost = 0;
        self.0.retain(|v| match v.SetMute(false, std::ptr::null()) {
            Ok(()) => false,
            Err(e) if retry_restore(e.code()) => true,
            Err(_) => {
                lost += 1;
                false
            }
        });
        lost
    }
}
impl Drop for Changes {
    fn drop(&mut self) {
        unsafe {
            self.restore();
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
