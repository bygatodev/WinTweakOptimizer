//! Шифрування, сумісне з 2.x, і захищена тека.
use wt_core::{datadir, vault};

/// Зашифровано кодом самої версії 2.2 (клас WT.Vault), пароль «пароль Ї 1»
#[test]
fn opens_what_2x_locked() {
    let b = include_bytes!("data/vault-2.2.bin");
    assert_eq!(vault::unlock(b, "пароль Ї 1").as_deref(), Some("[\"<WLANProfile>Кавʼярня</WLANProfile>\"]"));
    assert_eq!(vault::unlock(b, "пароль ї 1"), None);
}
#[test]
fn locks_and_rejects_changes() {
    let b = vault::lock("секрет", "п").unwrap();
    assert_eq!(vault::unlock(&b, "п").as_deref(), Some("секрет"));
    for i in [0, 20, 40, b.len() - 1] {
        let mut x = b.clone();
        x[i] ^= 1;
        assert_eq!(vault::unlock(&x, "п"), None, "байт {i}");
    }
    assert_eq!(vault::unlock(&b[..79.min(b.len() - 1)], "п"), None);
    assert_eq!(vault::unlock(&[], "п"), None);
}
/// Теку звичайного користувача своєю не вважаємо
#[test]
fn foreign_dir_is_not_safe() {
    let d = std::env::temp_dir().join(format!("wt-dir-{}", datadir::random_name()));
    assert!(!datadir::safe(&d));
    std::fs::create_dir(&d).unwrap();
    let own = datadir::owner(&d).unwrap();
    assert_eq!(datadir::safe(&d), own == "S-1-5-32-544");
    std::fs::write(d.join("f"), "").unwrap();
    assert!(!datadir::safe(&d.join("f")));
    std::fs::remove_dir_all(&d).unwrap();
}
