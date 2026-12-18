//! Local hints only. Never scan drives or inspect process memory.
use std::path::Path;

pub fn detected(path: &Path) -> bool {
    classify(path, |file| file.exists())
}

fn classify(path: &Path, exists: impl Fn(&Path) -> bool) -> bool {
    let Some(dir) = path.parent() else {
        return false;
    };
    let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    let name = stem.to_ascii_lowercase();
    let p = path
        .to_string_lossy()
        .replace('/', "\\")
        .to_ascii_lowercase();
    if !p.ends_with(".exe") || p.starts_with(r"\\") {
        return false;
    }
    // Steam software, including tools and launchers, takes priority over generic exclusions.
    if matches!(
        name.as_str(),
        "steam" | "steamwebhelper" | "steamservice" | "gameoverlayui"
    ) || p.contains(r"\steamapps\common\")
        || p.contains(r"\steamapps\workshop\content\")
    {
        return true;
    }
    if matches!(
        name.as_str(),
        "epicgameslauncher"
            | "discord"
            | "discordptb"
            | "discordcanary"
            | "obs64"
            | "chrome"
            | "msedge"
            | "firefox"
            | "spotify"
            | "blender"
            | "unity"
            | "unrealeditor"
            | "godot"
            | "java"
            | "javaw"
            | "vrmonitor"
            | "vrserver"
            | "gamebar"
            | "wallpaper32"
            | "wallpaper64"
            | "webwallpaper32"
            | "webwallpaper64"
    ) || [
        "launcher",
        "helper",
        "crashreport",
        "anticheat",
        "updater",
        "overlay",
        "installer",
        "editor",
        "dedicatedserver",
    ]
    .iter()
    .any(|part| name.contains(part))
        || [
            r"\wallpaper_engine\",
            r"\steamvr\",
            r"\steamworks shared\",
            r"\epic games\launcher\",
            r"\epic games\ue_",
            r"\_commonredist\",
        ]
        .iter()
        .any(|part| p.contains(part))
    {
        return false;
    }
    if matches!(
        name.as_str(),
        "minecraft.windows"
            | "robloxplayerbeta"
            | "league of legends"
            | "overwatch"
            | "wow"
            | "wowclassic"
            | "cs2"
            | "gta5"
            | "r5apex"
            | "ffxiv_dx11"
            | "dota2"
    ) {
        return true;
    }
    // Match complete library components, independent of drive and library root.
    if [
        r"\epic games\",
        r"\gog galaxy\games\",
        r"\gog games\",
        r"\ubisoft game launcher\games\",
        r"\ea games\",
        r"\origin games\",
        r"\xboxgames\",
    ]
    .iter()
    .any(|part| {
        p.split_once(part)
            .is_some_and(|(_, tail)| tail.contains('\\'))
    }) {
        return true;
    }
    if name.ends_with("-win64-shipping") || name.ends_with("-win32-shipping") {
        return true;
    }
    (exists(&dir.join("UnityPlayer.dll")) && exists(&dir.join(format!("{stem}_Data"))))
        || exists(&path.with_extension("pck"))
        || (p.contains(r"\binaries\win64\") && exists(&dir.join(r"..\..\Content\Paks")))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn libraries() {
        for p in [
            r"D:\Mortal Online 2\steamapps\common\New Game\game.exe",
            r"C:\SteamApps\Common\Wallpaper_engine\bin\thing.exe",
            r"D:\steamapps\common\Title\GameLauncher.exe",
            r"E:\Apps\Steam\steam.exe",
            r"E:\Apps\Steam\bin\steamwebhelper.exe",
            r"C:\EPIC GAMES\Title\run.exe",
            r"E:\XboxGames\New\Content\app.exe",
            r"C:\Custom\Title-Win64-Shipping.exe",
        ] {
            assert!(classify(Path::new(p), |_| false), "{p}")
        }
    }
    #[test]
    fn avoid_false_matches() {
        for p in [
            r"C:\Games\Discord.exe",
            r"C:\notsteamapps\common\Title\app.exe",
            r"C:\tools\game.exe",
            r"C:\Epic Games\Launcher\Portal\foo.exe",
        ] {
            assert!(!classify(Path::new(p), |_| false), "{p}")
        }
    }
    #[test]
    fn engine_pairs() {
        let p = Path::new(r"E:\Standalone\Puzzle.exe");
        assert!(classify(p, |f| f.ends_with("UnityPlayer.dll")
            || f.ends_with("Puzzle_Data")));
        assert!(!classify(p, |f| f.ends_with("UnityPlayer.dll")));
        assert!(classify(p, |f| f.ends_with("Puzzle.pck")));
    }
}
