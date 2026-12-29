//! «Стати власником»: власний обхід теки. `icacls /t` заходить за посилання навіть із `/l`, тож посилання,
//! підкладене у звичайну теку, віддало б людині чужі файли, хоч би й самої Windows.
use crate::{Error, Result};
use std::fs::{File, OpenOptions};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LUID, LocalFree};
use windows::Win32::Security::Authorization::*;
use windows::Win32::Security::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR};

const FULL: u32 = 0x1F01FF;
/// Посилання, що веде в інше місце (а не, скажімо, файл OneDrive, який теж має позначку reparse)
const SURROGATE: u32 = 0x2000_0000;

struct Local(*mut core::ffi::c_void);
impl Drop for Local {
    fn drop(&mut self) {
        unsafe {
            let _ = LocalFree(Some(HLOCAL(self.0)));
        }
    }
}
/// Дозволяє адміністратору відкрити й те, куди його не пускають права
fn privileges() {
    unsafe {
        let mut t = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut t).is_err() {
            return;
        }
        for n in ["SeBackupPrivilege", "SeRestorePrivilege", "SeTakeOwnershipPrivilege"] {
            let mut id = LUID::default();
            if LookupPrivilegeValueW(PCWSTR::null(), &HSTRING::from(n), &mut id).is_ok() {
                let p = TOKEN_PRIVILEGES { PrivilegeCount: 1, Privileges: [LUID_AND_ATTRIBUTES { Luid: id, Attributes: SE_PRIVILEGE_ENABLED }] };
                let _ = AdjustTokenPrivileges(t, false, Some(&p), 0, None, None);
            }
        }
        let _ = CloseHandle(t);
    }
}
/// Відкриває сам обʼєкт, а не те, куди він веде. Теку, доки вона відкрита, не підмінити
fn open(p: &Path, dir: bool) -> std::io::Result<File> {
    const RIGHTS: u32 = 0x0002_0000 | 0x0004_0000 | 0x0008_0000 | 0x80; // READ_CONTROL, WRITE_DAC, WRITE_OWNER, атрибути
    const BACKUP_AND_REPARSE: u32 = 0x0220_0000;
    OpenOptions::new().access_mode(RIGHTS | dir as u32).share_mode(if dir { 3 } else { 7 }).custom_flags(BACKUP_AND_REPARSE).open(p)
}
/// Чи це справжня тека або файл. Посилання пропускаємо
fn real(f: &File) -> Option<bool> {
    let mut i = FILE_ATTRIBUTE_TAG_INFO::default();
    unsafe { GetFileInformationByHandleEx(HANDLE(f.as_raw_handle()), FileAttributeTagInfo, &mut i as *mut _ as _, size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32).ok()? };
    let link = i.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 && i.ReparseTag & SURROGATE != 0;
    (!link).then_some(i.FileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0)
}
/// Новий власник і повний доступ для нього. Решта прав лишається
fn give(f: &File, dir: bool, sid: PSID) -> windows::core::Result<()> {
    unsafe {
        let h = HANDLE(f.as_raw_handle());
        // GetSecurityInfo домислює успадкування й збивається на старих обʼєктах, тож беремо записане як є
        let mut need = 0;
        let _ = GetKernelObjectSecurity(h, DACL_SECURITY_INFORMATION.0, None, 0, &mut need);
        let mut buf = vec![0u64; need as usize / 8 + 1];
        let sd = PSECURITY_DESCRIPTOR(buf.as_mut_ptr() as _);
        GetKernelObjectSecurity(h, DACL_SECURITY_INFORMATION.0, Some(sd), need, &mut need)?;
        let (mut old, mut there, mut def) = (std::ptr::null_mut(), BOOL(0), BOOL(0));
        GetSecurityDescriptorDacl(sd, &mut there, &mut old, &mut def)?;
        let mut new = SECURITY_DESCRIPTOR::default();
        let new_sd = PSECURITY_DESCRIPTOR(&mut new as *mut _ as _);
        InitializeSecurityDescriptor(new_sd, 1)?;
        SetSecurityDescriptorOwner(new_sd, Some(sid), false)?;
        // Порожній вказівник означає «всім можна все»: додавати нема чого
        if old.is_null() {
            return SetKernelObjectSecurity(h, OWNER_SECURITY_INFORMATION, new_sd);
        }
        let who = TRUSTEE_W { TrusteeForm: TRUSTEE_IS_SID, ptstrName: PWSTR(sid.0 as _), ..Default::default() };
        let e = EXPLICIT_ACCESS_W { grfAccessPermissions: FULL, grfAccessMode: GRANT_ACCESS, grfInheritance: ACE_FLAGS(if dir { 3 } else { 0 }), Trustee: who };
        let mut acl = std::ptr::null_mut();
        SetEntriesInAclW(Some(&[e]), Some(old), &mut acl).ok()?;
        let _acl = Local(acl as _);
        SetSecurityDescriptorDacl(new_sd, true, Some(acl), false)?;
        // Чи успадковує обʼєкт права згори, лишаємо як було
        let (mut bits, mut rev) = (0u16, 0u32);
        GetSecurityDescriptorControl(sd, &mut bits, &mut rev)?;
        let keep = SE_DACL_PROTECTED.0 | SE_DACL_AUTO_INHERITED.0;
        let mut set = bits & keep;
        // Без цієї позначки Windows зробила б успадковані права власними
        if set & SE_DACL_PROTECTED.0 == 0 {
            set |= SE_DACL_AUTO_INHERITED.0;
        }
        if set & SE_DACL_AUTO_INHERITED.0 != 0 {
            set |= SE_DACL_AUTO_INHERIT_REQ.0;
        }
        SetSecurityDescriptorControl(new_sd, SECURITY_DESCRIPTOR_CONTROL(keep | SE_DACL_AUTO_INHERIT_REQ.0), SECURITY_DESCRIPTOR_CONTROL(set))?;
        SetKernelObjectSecurity(h, OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION, new_sd)
    }
}
/// Відповідь: скільки обʼєктів змінити не вдалося
pub fn take(path: &Path, sid: &str) -> Result<usize> {
    let mut s = PSID::default();
    unsafe { ConvertStringSidToSidW(&HSTRING::from(sid), &mut s) }.map_err(|e| Error::new(e.message()))?;
    let _sid = Local(s.0);
    privileges();
    let mut bad = 0;
    // Кожну теку тримаємо відкритою, доки обходимо те, що в ній
    fn walk(p: &Path, dir: bool, sid: PSID, bad: &mut usize) {
        let Ok(f) = open(p, dir) else {
            *bad += 1;
            return;
        };
        let Some(is_dir) = real(&f) else { return };
        if is_dir != dir || give(&f, dir, sid).is_err() {
            *bad += 1;
            return;
        }
        if !dir {
            return;
        }
        let Ok(d) = std::fs::read_dir(p) else {
            *bad += 1;
            return;
        };
        // Посилання на теку теж має ознаку теки: справжність перевірить уже відкритий обʼєкт
        let all: Vec<(PathBuf, bool)> = d.flatten().filter_map(|e| e.metadata().ok().map(|m| (e.path(), m.file_attributes() & FILE_ATTRIBUTE_DIRECTORY.0 != 0))).collect();
        for (p, dir) in all {
            walk(&p, dir, sid, bad);
        }
    }
    walk(path, path.is_dir(), s, &mut bad);
    Ok(bad)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn sddl(p: &Path) -> String {
        unsafe {
            let mut sd = PSECURITY_DESCRIPTOR::default();
            let what = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
            assert!(GetNamedSecurityInfoW(&HSTRING::from(p.as_os_str()), SE_FILE_OBJECT, what, None, None, None, None, &mut sd).0 == 0);
            let _sd = Local(sd.0);
            let mut t = PWSTR::null();
            ConvertSecurityDescriptorToStringSecurityDescriptorW(sd, SDDL_REVISION_1, what, &mut t, None).unwrap();
            let _t = Local(t.0 as _);
            t.to_string().unwrap()
        }
    }
    #[test]
    fn takes_all_but_never_behind_links() {
        if !crate::user::is_admin() {
            return;
        }
        let d = std::env::temp_dir().join(format!("wt-own-{}", crate::datadir::random_name()));
        let (a, keep) = (d.join("a"), d.join("keep"));
        fs::create_dir_all(a.join("sub")).unwrap();
        fs::create_dir_all(keep.join("in")).unwrap();
        for f in [a.join("sub/x"), a.join("y"), keep.join("f"), keep.join("in/g")] {
            fs::write(f, "1").unwrap();
        }
        // Справжнє успадкування: після цього в дітей є позначки «успадковано», і їх треба зберегти
        let ok = std::process::Command::new("icacls").arg(&a).args(["/grant", "*S-1-5-32-545:(OI)(CI)R", "/q"]).output().unwrap().status.success();
        assert!(ok);
        let ok = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(a.join("j")).arg(&keep).output().unwrap().status.success();
        assert!(ok);
        let was: Vec<String> = [&keep, &keep.join("f"), &keep.join("in"), &keep.join("in/g")].iter().map(|p| sddl(p)).collect();
        let before = sddl(&a.join("y"));
        assert!(before.contains(";ID;"), "{before}");
        // «Гості»: на цьому ПК такий запис ні на що не впливає
        assert_eq!(take(&a, "S-1-5-32-546").unwrap(), 0);
        for (p, ace) in [(a.clone(), "(A;OICI;FA;;;BG)"), (a.join("sub"), "(A;OICI;FA;;;BG)"), (a.join("sub/x"), "(A;;FA;;;BG)"), (a.join("y"), "(A;;FA;;;BG)")] {
            let s = sddl(&p);
            assert!(s.starts_with("O:BG") && s.contains(ace), "{}: {s}", p.display());
        }
        // Старі права лишилися
        let now = sddl(&a.join("y"));
        for ace in before[before.find('(').unwrap()..].split_inclusive(')') {
            assert!(now.contains(ace), "{ace} зник: {now}");
        }
        let now: Vec<String> = [&keep, &keep.join("f"), &keep.join("in"), &keep.join("in/g")].iter().map(|p| sddl(p)).collect();
        assert_eq!(was, now, "за посиланням нічого не змінилося");
        fs::remove_dir(a.join("j")).unwrap();
        fs::remove_dir_all(&d).unwrap();
    }
}
