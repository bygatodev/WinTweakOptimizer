<p align="center"><img src="assets/logo.svg" width="128" alt=""></p>
<h1 align="center">WinTweakOptimizer</h1>
<p align="center">Privacy, speed and order in Windows 10 and 11. Every setting can be put back the way it was.<br><a href="README.uk.md">Українською</a></p>
<p align="center"><a href="https://github.com/bygatodev/WinTweakOptimizer/releases/latest/download/WinTweakOptimizer-setup.exe"><img src="docs/download.png" width="380" alt="Download WinTweakOptimizer for Windows"></a> <a href="https://github.com/bygatodev/WinTweakOptimizer/releases/latest/download/WinTweakOptimizer-portable.zip"><img src="docs/get-portable.png" width="380" alt="Download the portable version"></a></p>
<p align="center"><a href="#install">How to install</a> · <a href="https://github.com/bygatodev/WinTweakOptimizer/releases">What's new and all versions</a></p>

![WinTweakOptimizer, overview](docs/main.png)

| **Each setting says what it does and what it costs** | **Removes a program with everything it leaves behind** |
| --- | --- |
| ![](docs/privacy.png) | ![](docs/leftovers.png) |
| **Tells whether a drive is about to fail** | **Checks the surface sector by sector** |
| ![](docs/health.png) | ![](docs/surface.png) |
| **Shows everything the hardware knows about itself** | **Explains what each installed program is** |
| ![](docs/hardware.png) | ![](docs/apps.png) |

The interface is in English and Ukrainian. The pictures show sample data.

## What it does

- 242 settings for privacy, speed, network, look, system, protection and services, with search and plain descriptions
- Ready-made sets: you see the list first and can untick anything
- Remembers the previous value before every change and puts back exactly that value
- Uninstalls programs together with leftover folders, registry entries, shortcuts, services and tasks. Files go to the Recycle Bin, registry entries are copied first
- Finds, installs and updates programs through winget, removes preinstalled apps
- Says in a few words what each of about 200 common programs is
- Manages startup programs, including Store apps, and items of the right-click menu, with plain names and explanations
- Cleans temporary files, on a schedule if you like
- Shows drive health in percent, what is wrong and what to do about it, including drives in USB enclosures, and keeps a history
- Checks the drive surface with a map, says which files are damaged, repairs unreadable sectors, wipes a whole drive. The Windows drive cannot be wiped, any other needs its name typed in
- For each drive: speed test, what takes up space, safe removal, TRIM for SSDs, defragmentation for hard drives, repair
- Full hardware information: battery wear and power draw, display panel, every memory module, processor, graphics card
- Live graphs of processor, memory, network and drives; runs SFC and DISM
- Pauses Windows updates for up to 90 days, has a "Game" profile
- Saves your settings, look, list of programs, Wi-Fi networks and drivers to one file and restores them on a new Windows

The code is covered by automatic tests and the program runs on a real PC with Windows 11 25H2. Sector repair and wiping have been tested on a virtual disk only. Windows 10 and the Home edition have not been tested on real PCs yet: if something is wrong, please [open an issue](https://github.com/bygatodev/WinTweakOptimizer/issues).

## Install

All files are in the [latest release](https://github.com/bygatodev/WinTweakOptimizer/releases/latest). Windows 10 and 11, 64-bit.

| Version | File | How |
| --- | --- | --- |
| Installer | [WinTweakOptimizer-setup.exe](https://github.com/bygatodev/WinTweakOptimizer/releases/latest/download/WinTweakOptimizer-setup.exe) | Run it. Administrator rights are needed: without them Windows does not let system settings be changed |
| Portable | [WinTweakOptimizer-portable.zip](https://github.com/bygatodev/WinTweakOptimizer/releases/latest/download/WinTweakOptimizer-portable.zip) | Unpack and run `WinTweakOptimizer.exe`. Records and the log stay in the same folder |

The window needs Microsoft Edge WebView2. Windows 11 always has it, Windows 10 gets it with updates.

The program is not signed with a paid certificate, so SmartScreen may show a warning. Some antiviruses distrust programs that change system settings, especially ones that can turn off Defender, as this one can if you ask it to. If you would rather not trust a ready-made file, compare its checksum with `SHA256SUMS.txt` or build it from source as described below.

## Where to start

1. Open **Overview** and pick a set. **Calm** suits almost everyone.
2. Look through the list and untick what you do not want.
3. Restart the PC when the program asks.

Settings that lower protection are in a separate group, are never part of the calm set, and ask again before they are turned on.

To undo: flip the switch back, or open **My changes**, where everything can be put back at once.

## Updates and network

Once a day the program asks GitHub whether there is a new version. This is the only time it goes online by itself, it sends nothing about you, and you can turn it off in **System info**. Everything else happens only when you ask: finding or installing programs through winget, comparing DNS servers, checking the connection.

If there is a new version, **Overview** says what is new and updates with one button. The installer runs only if it is signed with the author's key, which is not kept on GitHub. On a PC without internet, put the installer and `WinTweakOptimizer.sig` in one folder and choose **System info → Update from a file**. Versions 3.0 and 3.1 do not look for updates by themselves: update them this way or simply run the new installer.

## Language

Ukrainian if Windows is in Ukrainian or Russian, English otherwise. You can choose it yourself in **System info → App language**.

## Security

- The window itself has no access to the network and can only ask for actions from a fixed list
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
