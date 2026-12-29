# BetterMute

**Mute the game. Keep the conversation.**

BetterMute is a lightweight Windows application that gives you instant control over which applications you hear. With a single customizable shortcut, silence your game, browser, or other applications without interrupting Discord, voice calls, or the audio you want to keep.

Whether you're in a loading screen, watching an unskippable cinematic, or simply trying to hear your friends over the action, BetterMute puts you one keystroke away from a quieter desktop.

[Version 1.2.1](https://github.com/elitecdog/bettermute-releases/releases/tag/v1.2.1) fixes audio staying muted after restarting Windows. If an older version left apps muted, unmute them once in Windows Volume Mixer.

## Features

- **Mute Selected** — Choose exactly which applications to silence.
- **Don't Mute Selected** — Keep any number of selected apps audible and mute everything else.
- **Games Mute** — Automatically detect and mute games with a press of a button, without manually adding each one.
- **Custom Keybinds** — Assign keyboard shortcuts or gaming mouse side buttons.
- **Smart Audio Restoration** — Restore audio with one press. BetterMute also restores audio at shutdown and recovers interrupted mutes when playback sessions return after a crash.
- **Run as Administrator** — Match the privileges of elevated games so they can receive focus without interrupting your shortcut.
- **Always Ready** — Launch silently with Windows and remember your preferences.
- **Lightweight by Design** — Built in Rust for minimal memory consumption and background resource usage.

No complicated audio routing. No virtual audio devices. No unnecessary distractions.

**Your audio, on your terms.**

## Download

**[Download BetterMute for Windows x64 (BetterMuteInstaller.exe)](https://github.com/elitecdog/bettermute-releases/releases/latest/download/BetterMuteInstaller.exe)**

Run the installer with an internet connection. Run it again to check for updates. BetterMute keeps your settings and starts in the system tray when you sign in.

[Release notes and checksums](https://github.com/elitecdog/bettermute-releases/releases/latest)

![BetterMute 1.2.0 with Run as Administrator checked and only Discord kept audible](https://raw.githubusercontent.com/elitecdog/bettermute/main/assets/BetterMute-1.2.0.png)

## Getting started

1. Open the apps you want to control.
2. Choose your mute mode and shortcut, then click **Save settings**.
3. Press your shortcut to mute. Press it again to restore audio.

The first time you choose **Don't Mute Selected**, BetterMute selects Discord if it's open. Save your settings to remember both lists. Leaving this list empty mutes all eligible apps when you press the shortcut.

**Administrator access is optional.** BetterMute requests it by default to support games running as administrator. Approve the Windows prompt with your own administrator account to enable elevated tray startup. Choose **No** on first launch to use standard mode. To switch later, toggle **Run as Administrator** at the bottom left, fully exit, and reopen BetterMute. The checkbox saves immediately.

Closing the window keeps the shortcut active. Choose **Exit Better Mute** to quit completely.

## Open source

BetterMute is available under the [MIT License](https://github.com/elitecdog/bettermute/blob/main/LICENSE).

[Source code](https://github.com/elitecdog/bettermute) · [Build instructions](https://github.com/elitecdog/bettermute/blob/main/DEVELOPMENT.md) · [Report an issue](https://github.com/elitecdog/bettermute/issues)
