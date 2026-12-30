//! Поверхня на справжньому віртуальному диску Windows. Звичайний `cargo test` його не чіпає: потрібні права адміністратора.
//! cargo test -p wt-core --test vhd -- --ignored
//! Створює файл VHD на 64 МБ у тимчасовій теці, підʼєднує, пише лише на нього й прибирає за собою.
#![cfg(windows)]
use std::io::Write;
use std::sync::Mutex;
use wt_core::surface::{self, Disk, Map, Real};
use wt_core::{Step, drive};

fn diskpart(dir: &std::path::Path, script: &str) {
    let f = dir.join("s.txt");
    std::fs::write(&f, script.replace('\n', "\r\n")).unwrap();
    let o = std::process::Command::new(r"C:\Windows\System32\diskpart.exe").arg("/s").arg(&f).output().unwrap();
    assert!(o.status.success(), "diskpart: {}", String::from_utf8_lossy(&o.stdout));
}
struct Vhd(std::path::PathBuf);
impl Drop for Vhd {
    fn drop(&mut self) {
        let f = self.0.join("s.txt");
        let _ = std::fs::write(&f, format!("select vdisk file=\"{}\"\r\ndetach vdisk\r\n", self.0.join("t.vhd").display()));
        let _ = std::process::Command::new(r"C:\Windows\System32\diskpart.exe").arg("/s").arg(&f).output();
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
#[ignore = "потрібні права адміністратора"]
fn scan_heal_erase() {
    let dir = std::env::temp_dir().join(format!("wt-vhd-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let was: Vec<String> = drive::all().into_iter().map(|d| d.key).collect();
    let v = Vhd(dir.clone());
    diskpart(
        &dir,
        &format!(
            "create vdisk file=\"{0}\" maximum=64 type=fixed\nselect vdisk file=\"{0}\"\nattach vdisk\ncreate partition primary\nformat fs=ntfs quick label=WTTEST\n",
            dir.join("t.vhd").display()
        ),
    );
    std::thread::sleep(std::time::Duration::from_secs(2));
    let new: Vec<drive::Id> = drive::all().into_iter().filter(|d| !was.contains(&d.key)).collect();
    // Три незалежні ознаки, що це саме наш файл, а не чийсь диск
    let [d] = &new[..] else { panic!("новий диск мав бути один: {new:?}") };
    assert!(d.bus == "віртуальний" && d.model.contains("Virtual Disk") && d.size == 64 << 20, "{d:?}");
    assert!(surface::same(d.n, &d.key).is_ok() && surface::same(d.n, "чужий").is_err());
    let mine: Vec<_> = surface::vols().into_iter().filter(|v| v.disks == [d.n]).collect();
    assert!(mine.len() == 1 && mine[0].from > 0, "том знайдено");

    let map = Mutex::new(Map::default());
    let s = Step::silent();
    for quick in [true, false] {
        surface::scan(&Real::open(d, false).unwrap(), &d.key, quick, &map, &s).unwrap();
        let m = map.lock().unwrap();
        assert!(m.done && m.bad == 0 && m.cells.iter().all(|c| *c != 4), "справний диск без поганих місць");
    }
    // Файл займає том: лікувати й стирати тоді не можна
    let root = std::path::PathBuf::from(format!("{}\\", mine[0].name)).join("зайнято.txt");
    let mut open = std::fs::File::create(&root).unwrap();
    open.write_all(&[9; 200_000]).unwrap();
    open.sync_all().unwrap();
    assert!(surface::hold(d).is_err_and(|e| e.0.contains("зайнято")), "диск із відкритим файлом не віддається");
    drop(open);
    let spot = mine[0].from + (32 << 20);
    {
        let _h = surface::hold(d).unwrap();
        let r = surface::heal(&Real::open(d, true).unwrap(), &[spot], &s).unwrap();
        assert_eq!((r.saved, r.fixed, r.dead), (1, 0, 0), "здоровий сектор лишається зі своїми даними");
    }
    assert_eq!(std::fs::read(&root).unwrap(), [9; 200_000], "файл цілий після лікування");
    {
        let _h = surface::hold(d).unwrap();
        let r = surface::erase(&Real::open(d, true).unwrap(), &d.key, false, &map, &s).unwrap();
        assert!(r.failed == 0 && r.clean, "{r:?}");
        surface::forget(d);
    }
    let real = Real::open(d, false).unwrap();
    let mut b = drive::Aligned::new(1 << 20);
    for at in [0, 1 << 20, 63 << 20] {
        assert!(real.read(at, b.get()) && b.get().iter().all(|x| *x == 0), "нулі на {at}");
    }
    drop(real);
    assert!(surface::vols().iter().all(|v| !v.disks.contains(&d.n)), "Windows забула старі розділи");
    drop(v);
}
