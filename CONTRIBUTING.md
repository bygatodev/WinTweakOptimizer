# Contributing

Bug reports are welcome in English and Ukrainian. Please add the Windows version from the bottom left corner of the program and the page where it happened.

Before sending code, run `cargo test --workspace` on Windows. Tests write only to temporary folders and to `HKCU\Software\WinTweaker-Test`, and clean up after themselves. A new setting is one line in `crates/core/data/tweaks.json`; the tests turn it on and off and compare the registry.

# Як випустити нову версію

1. Змінити версію в `Cargo.toml` і `app/tauri.conf.json`, оновити `CHANGELOG.md`. Якщо змінилися бібліотеки, запустити `python3 tools/licenses.py`.
2. `./build.ps1` на Windows. Файли з'являться в `out`.
3. Підписати `WinTweakOptimizer-setup-X.Y.Z.exe` ключем автора. Поруч з'явиться `WinTweakOptimizer.sig`. Ключа на GitHub немає.
4. Викласти у випуск інсталятор під назвою `WinTweakOptimizer-setup.exe`, портативний архів і `WinTweakOptimizer.sig`. Назва на підпис не впливає: звіряється вміст.
