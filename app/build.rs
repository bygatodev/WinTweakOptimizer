fn main() {
    // Бібліотеки, з якими зібрано програму, беруться лише з System32: DLL, підкладена поруч у «Завантаження», не завантажиться
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    println!("cargo:rerun-if-changed=app.manifest");
    // asInvoker: прав просимо самі, бо завдання автоочищення для людини працює без них.
    // У самому маніфесті лише ASCII: rc псує кирилицю, і Windows не запускає програму
    let win = tauri_build::WindowsAttributes::new().app_manifest(include_str!("app.manifest"));
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(win)).expect("tauri-build");
}
