# BetterMute on Windows

## Administrator mode

This build requests administrator access by default so dedicated shortcuts can work with elevated games. Approve the Windows prompt using your own administrator account. Declining the initial prompt saves standard mode. Elevation gives the entire app administrator rights, including its global input handling. Use standard mode if your games run normally.

**Run as Administrator** is in the lower left. The checkbox saves independently from audio settings. Fully exit and reopen BetterMute to change the privilege level of the running process. Manual launches may prompt again. Signing in uses a per-user Task Scheduler logon task with the highest available privileges and a protected copy in `%ProgramFiles%\BetterMute-<user SID>`. The normal Startup shortcut remains as a fallback. Approve the new build when updating to refresh that copy.

To disable elevated startup, uncheck the box before uninstalling or disabling the normal Startup shortcut. This removes the scheduled task. To uninstall, exit BetterMute, remove Better Mute.lnk from shell:startup and shell:programs, and remove Better Mute.exe from %LOCALAPPDATA%\BetterMute. An administrator can then remove this user's protected copy and source.txt from the folder above. Keep settings.txt to retain audio preferences.

## Development

### Signed releases

1. Follow the [Microsoft Artifact Signing quickstart](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart). Review pricing and eligibility, create the account, complete public identity validation, and create a **Public Trust** profile for production.
2. In the source repository create the GitHub environment `signing` and restrict deployments to main. In Microsoft Entra create an app registration with a GitHub Actions federated credential for elitecdog/bettermute, entity type Environment, name `signing`. Check that its subject matches the repository's OIDC configuration. Assign the app [Artifact Signing Certificate Profile Signer](https://learn.microsoft.com/en-us/azure/artifact-signing/tutorial-assign-roles) on that profile only.
3. Add environment variables `AZURE_CLIENT_ID`, `AZURE_TENANT_ID`, `AZURE_SUBSCRIPTION_ID`, `SIGNING_ENDPOINT` (regional HTTPS endpoint from the account), `SIGNING_ACCOUNT` and `SIGNING_PROFILE`. No client secret or private key is required.
4. Bump the Cargo package and lockfile version before a new release. Run **Sign BetterMute for Windows x64** from Actions on main. Download the BetterMute-Windows-x64 artifact and extract it. Review the publisher and SHA-256 values in the verification log.
5. Upload the extracted BetterMuteInstaller.exe, BetterMute.exe and version.txt together to a draft vX.Y.Z release in elitecdog/bettermute-releases. Use the signed installer hash in the release notes. Publish as latest and verify with `cargo test --release --bin installer public_download -- --ignored`. Never rebuild or modify the files after signing.

### Build from source

On Windows x64, install stable Rust (MSVC) and the Visual Studio C++ build tools with a Windows SDK. Build using
`cargo build --release`. Run `cargo test --release` for selection tests.

1. Open the apps you want to manage. Better Mute refreshes when it gains focus. Click Refresh to rescan at any time.
2. Pick a global shortcut (default Ctrl+Shift+M). Choose Mute Selected to silence just the apps you select, or Don't Mute Selected to silence everything except the apps you select. Click names to toggle selection.
3. Save settings, then press the shortcut or click Toggle mute. Repeat to restore. Click X or minimize to hide the window. The saved shortcut stays active with your saved settings. Click the tray icon to reopen.
4. Choose Exit Better Mute at the bottom right and confirm Yes to restore audio and quit. If the process is killed, check Windows Volume Mixer for lingering mutes.

The app stores settings in %LOCALAPPDATA%\BetterMute\settings.txt. It targets executable names across active playback devices, including multiple instances. Protecting a browser protects all its tabs. Use the Discord desktop app for separate control.
Both modes list open application windows, including minimized taskbar windows. Background-only processes and saved rules do not create rows. Hidden choices remain saved and still apply to audio sessions. Both lists capitalize the first letter and hide all dotted suffixes, so WhatsApp.Root.exe appears as WhatsApp. Rules still use the full executable name.

Only identifiable sessions present at toggle time are affected. New sessions require a restore and another toggle. Protected or inaccessible sessions may be skipped. System sounds are included in exception mode. Already-muted sessions are left alone. Microphones are never targeted.

Click the shortcut to record a combination. Esc cancels recording. A speaker previews an app that stays audible, and a red X marks one to mute. These icons describe the saved or pending rule, not the live Windows mixer state. Click anywhere on a row to change it. On first use of Don't Mute Selected, BetterMute selects Discord if open. Save settings remembers both lists across restarts. Saving an empty exception list mutes all eligible sessions when toggled, including Discord.

## Windows sign-in

For development builds only, close the installed copy and run .\Install-Startup.ps1 from PowerShell to install or update app\Better Mute.exe and its per-user Startup shortcut. Keep that folder available at sign-in. Disable Better Mute in Windows Settings > Apps > Startup to opt out.

The shortcut uses --startup to start in the tray. Sign-in never opens the settings window. If Explorer is still starting, Better Mute retries adding its icon. Open the app manually to configure missing selections or resolve a shortcut conflict. Opening the installed executable again brings up the running window. Settings are saved on Save settings, including targets that currently have no playback session. Each sign-in starts with no mute applied until you press the shortcut.

## Games Mute

Under Mute selected, check Games Mute and save. Leave all manual targets clear for games only. Otherwise both detected games and manual targets mute. Games Mute stays checked across category changes. Don't Mute Selected protects all its chosen apps regardless of game detection. Save settings to carry the checkbox state across launches. Restore with the same shortcut.

Each mute checks current playback executables for common Steam, Xbox, Epic, GOG, EA and Ubisoft directory layouts, engine files (Unity, Godot, Unreal), and a short list of game executables. Common launchers and tools are filtered. No network queries or background scans. Refresh updates the Games Mute labels.

Detection is approximate. Software in game libraries can match, and unusual installs, protected processes, browser games and streamed games may be missed. Games that start while muted need a restore and another toggle. Turn Games Mute off to use only explicit selections.

### Steam and manual overrides

Games Mute includes Steam client audio, common Steam helpers and all identifiable playback executables under steamapps\common or steamapps\workshop\content, including non-game tools. This takes priority over the general launcher filters. Shortcuts to external programs and titles that run outside those folders may require manual selection.

Click a Games Mute row to change it to Keep on, then save. Refresh to show newly launched apps. Click again and save to remove the override. Exceptions are stored by executable name and apply to all instances while Games Mute is enabled. They survive restarts and do not change Don't Mute Selected mode.


Page Up, Page Down, Insert, Delete, Home and End work alone or with modifiers. Better Mute distinguishes these physical keys from the equivalent keypad positions even with Num Lock off. Only standalone Page Up, Page Down, Home, End, Insert, Delete and F1–F24 reserve their keys. Letters, numbers, symbols and keypad keys still type or perform their usual action while toggling mute. For example, Page Up alone toggles mute without scrolling. Ctrl+Page Up remains available. Bind a combination instead to preserve the plain key.

For Mouse 4 or Mouse 5, click Global Shortcut, keep the pointer over Better Mute, press a side button (optionally with Ctrl, Alt or Shift), then save. A standalone Mouse 4 or Mouse 5 binding blocks its normal Windows Back or Forward action while Better Mute runs. Modifier combinations leave normal mouse behavior intact. Games reading raw device input may still see the button. Extra gaming mouse buttons that use vendor-specific profiles can be mapped to a keyboard shortcut in the mouse software.

## Windows audio stress test

Run `cargo test --release --test soak -- --ignored --nocapture` on a Windows desktop with a default audio output. Set `$env:BM_ROUNDS=1000` in PowerShell for 1,000 mute/restore pairs. Run one copy at a time. It launches an isolated tray instance, plays silent PCM, and checks the test process's Windows mixer state after each simulated hotkey message. It reports private memory, working set, handle counts and CPU time. It does not simulate physical key presses.
