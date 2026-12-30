# Contributing

Bug reports are welcome in English and Ukrainian. Please add the Windows version from the bottom left corner of the program and the page where it happened.

Before sending code, run `cargo test --workspace` on Windows. Tests write only to temporary folders and to `HKCU\Software\WinTweaker-Test`, and clean up after themselves. A new setting is one line in `crates/core/data/tweaks.json`; the tests turn it on and off and compare the registry. Text is written in Ukrainian; the English version goes to `crates/core/data/en.json`, and `python ui/test/words.py` shows what is missing.

# Як випустити нову версію

1. Змінити версію в `Cargo.toml`, `app/tauri.conf.json` і `app/app.manifest`, оновити `CHANGELOG.md`. Якщо змінилися бібліотеки, запустити `python3 tools/licenses.py`.
2. `./build.ps1` на Windows. Файли з'являться в `out`.
3. Підписати `WinTweakOptimizer-setup-X.Y.Z.exe` ключем автора. Поруч з'явиться `WinTweakOptimizer.sig`. Ключа на GitHub немає.
4. Створити випуск із міткою `vX.Y.Z` (три числа) і викласти в нього інсталятор під назвою `WinTweakOptimizer-setup.exe`, портативний архів `WinTweakOptimizer-portable.zip` і `WinTweakOptimizer.sig`. За цими сталими назвами програма й шукає оновлення. Назва на підпис не впливає: звіряється вміст.
