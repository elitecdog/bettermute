# BetterMute

**Mute the game. Keep the conversation.**

BetterMute is a lightweight Windows application that gives you instant control over which applications you hear. With a single customizable shortcut, silence your game, browser, or other applications without interrupting Discord, voice calls, or the audio you want to keep.

Whether you're in a loading screen, watching an unskippable cinematic, or simply trying to hear your friends over the action, BetterMute puts you one keystroke away from a quieter desktop.

## Features

- **Mute Selected** — Choose exactly which applications to silence.
- **Don't Mute Selected** — Keep any number of selected apps audible and mute everything else.
- **Games Mute** — Automatically detect and mute games with a press of a button, without manually adding each one.
- **Custom Keybinds** — Assign keyboard shortcuts or gaming mouse side buttons.
- **Smart Audio Restoration** — Restore your previous mute states with a single press.
- **Always Ready** — Launch silently with Windows and remember your preferences.
- **Lightweight by Design** — Built in Rust for minimal memory consumption and background resource usage.

No complicated audio routing. No virtual audio devices. No unnecessary distractions.

**Your audio, on your terms.**

## Download

**[Download BetterMute for Windows x64 (BetterMuteInstaller.exe)](https://github.com/elitecdog/bettermute-releases/releases/latest/download/BetterMuteInstaller.exe)**

Run the installer with an internet connection. Run it again to check for updates. BetterMute keeps your settings and starts in the system tray when you sign in.

[Release notes and checksums](https://github.com/elitecdog/bettermute-releases/releases/latest) · [Code signing policy](#code-signing-policy)

![BetterMute running on Windows with Don't Mute Selected keeping only Discord audible](https://raw.githubusercontent.com/elitecdog/bettermute/main/assets/BetterMute-Discord.png)

## Getting started

1. Open the apps you want to control.
2. Choose your mute mode and shortcut, then click **Save settings**.
3. Press your shortcut to mute. Press it again to restore audio.

The first time you choose **Don't Mute Selected**, BetterMute selects Discord if it's open. Save your settings to remember both lists. Leaving this list empty mutes all eligible apps when you press the shortcut.

Closing the window keeps the shortcut active. Choose **Exit Better Mute** to quit completely.

## Code signing policy

BetterMute is applying to the [SignPath Foundation](https://signpath.org/) for code signing. **Version 1.1.0 is unsigned.**

**Planned arrangement upon approval** — Free code signing provided by [SignPath.io](https://signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

**Proposed roles** — [@elitecdog](https://github.com/elitecdog) maintains the code, reviews outside contributions, and will manually approve each signing request.

**Privacy policy** — BetterMute stores settings locally. The desktop app does not send your keystrokes, app list, or audio to a server. When you run the installer, it contacts GitHub to check the latest version and download the app if needed. [GitHub’s privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement) applies to those requests.

## Open source

BetterMute is available under the [MIT License](https://github.com/elitecdog/bettermute/blob/main/LICENSE).

[Source code](https://github.com/elitecdog/bettermute) · [Build instructions](https://github.com/elitecdog/bettermute/blob/main/DEVELOPMENT.md) · [Report an issue](https://github.com/elitecdog/bettermute/issues)
