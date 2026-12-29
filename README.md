<p align="center"><img src="assets/logo.svg" width="128" alt=""></p>
<h1 align="center">WinTweakOptimizer</h1>
<p align="center">Privacy, speed and order in Windows 10 and 11. Every setting can be put back the way it was.<br><a href="README.uk.md">Українською</a></p>
<p align="center"><a href="https://github.com/bygatodev/WinTweakOptimizer/releases/latest/download/WinTweakOptimizer-setup.exe"><img src="docs/download.png" width="380" alt="Download WinTweakOptimizer for Windows"></a> <a href="https://github.com/bygatodev/WinTweakOptimizer/releases/latest/download/WinTweakOptimizer-portable.zip"><img src="docs/get-portable.png" width="380" alt="Download the portable version"></a></p>
<p align="center"><a href="#install">How to install</a> · <a href="https://github.com/bygatodev/WinTweakOptimizer/releases">What's new and all versions</a></p>

![WinTweakOptimizer, overview](docs/main.png)

| **Each setting says what it does and what it costs** | **Removes a program with everything it leaves behind** |
| --- | --- |
| ![](docs/privacy.png) | ![](docs/leftovers.png) |
| **Checks, optimizes and repairs disks** | **Shows what starts with Windows and who made it** |
| ![](docs/disks.png) | ![](docs/startup.png) |

The interface is in Ukrainian only for now. The pictures show sample data.

## What it does

- 242 settings for privacy, speed, network, look, system, protection and services, with search and plain descriptions
- Ready-made sets: you see the list first and can untick anything
- Remembers the previous value before every change and puts back exactly that value
- Uninstalls programs together with leftover folders, registry entries, shortcuts, services and tasks. Files go to the Recycle Bin, registry entries are copied first
- Finds, installs and updates programs through winget, removes preinstalled apps
- Manages startup programs, including Store apps, and items of the right-click menu
- Cleans temporary files, on a schedule if you like
- Checks disks, runs TRIM on SSDs and defragmentation on hard drives, shows S.M.A.R.T., runs SFC and DISM
- Pauses Windows updates for up to 90 days, has a "Game" profile
- Saves your settings, look, list of programs, Wi-Fi networks and drivers to one file and restores them on a new Windows

Version 3.0 is new. The code is covered by automatic tests and the program runs on a real PC with Windows 11 25H2. Windows 10 and the Home edition have not been tested on real PCs yet: if something is wrong, please [open an issue](https://github.com/bygatodev/WinTweakOptimizer/issues).

## Install

All files are in the [latest release](https://github.com/bygatodev/WinTweakOptimizer/releases/latest). Windows 10 and 11, 64-bit.

| Version | File | How |
| --- | --- | --- |
| Installer | [WinTweakOptimizer-setup.exe](https://github.com/bygatodev/WinTweakOptimizer/releases/latest/download/WinTweakOptimizer-setup.exe) | Run it. Administrator rights are needed: without them Windows does not let system settings be changed |
| Portable | [WinTweakOptimizer-portable.zip](https://github.com/bygatodev/WinTweakOptimizer/releases/latest/download/WinTweakOptimizer-portable.zip) | Unpack and run `WinTweakOptimizer.exe`. Records and the log stay in the same folder |

The window needs Microsoft Edge WebView2. Windows 11 always has it, Windows 10 gets it with updates.

The program is not signed with a paid certificate, so SmartScreen may show a warning. Some antiviruses distrust programs that change system settings, especially ones that can turn off Defender, as this one can if you ask it to. If you would rather not trust a ready-made file, compare its checksum with `SHA256SUMS.txt` or build it from source as described below.

## Where to start

1. Open **Огляд** (Overview) and pick a set. **Спокійний** (Calm) suits almost everyone.
2. Look through the list and untick what you do not want.
3. Restart the PC when the program asks.

Settings that lower protection are in a separate group, are never part of the calm set, and ask again before they are turned on.

To undo: flip the switch back, or open **Мої зміни** (My changes), where everything can be put back at once.

## Updates and network

The program does not look for new versions and collects nothing. It goes online only when you ask it to: to find or install programs through winget, to compare DNS servers or to check the connection.

To update, download the new installer and `WinTweakOptimizer.sig` from the release into one folder, then choose **Відомості → Оновити з файла** (Information → Update from file). The installer runs only if it is signed with the author's key, which is not kept on GitHub. You can also simply run the new installer.

## Security

- The window has no access to the network and can only ask for actions from a fixed list
- Data and the copy used by scheduled tasks are in a folder that only administrators can write to
- Files with saved settings are checked value by value; Wi-Fi passwords in them are encrypted with your password

Found a hole? See [SECURITY.md](SECURITY.md).

## Build

On Windows you need Rust (rustup.rs) and Visual Studio Build Tools:

    ./build.ps1

The result is in `out`. The window is already built in `ui/dist`; to rebuild it, install Node, run `npm ci` in `ui`, then `./build.ps1 -Ui`.

Tests write only to temporary folders and to one test key in the registry:

    cargo test --workspace

## Code

| Folder | What is inside |
| --- | --- |
| `app` | The program: window, commands, start options (Tauri 2) |
| `crates/core` | All the work with Windows |
| `crates/core/data/tweaks.json` | Every setting: what it changes, its price, when to recommend it |
| `ui` | The window: TypeScript without frameworks |
| `tools` | Tests, third-party licences, window pictures |

Steps for a new version are in [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

Copyright 2026 gato. Licensed under the [Apache License 2.0](LICENSE). If you redistribute WinTweakOptimizer or a modified version, keep the attribution in [NOTICE](NOTICE). Third-party licences are in [LICENSES.txt](LICENSES.txt).

Not affiliated with Microsoft. Windows is a trademark of Microsoft Corporation.
