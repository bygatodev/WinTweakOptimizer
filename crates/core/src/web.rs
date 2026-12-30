//! Єдине власне звернення програми до інтернету: файли випуску на GitHub. Засобами самої Windows: вони знають про проксі й сертифікати.
use windows::Win32::Networking::WinHttp::*;
use windows::core::{HSTRING, PCWSTR, w};

struct H(*mut core::ffi::c_void);
impl Drop for H {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}
fn open(h: *mut core::ffi::c_void) -> Result<H, u32> {
    if h.is_null() { Err(0) } else { Ok(H(h)) }
}
/// Лише https. Помилка: код відповіді або 0. `step` отримує кількість байтів і може зупинити завантаження
pub fn get(host: &str, path: &str, max: u64, step: &mut dyn FnMut(u64) -> bool) -> Result<Vec<u8>, u32> {
    let mut out = vec![];
    unsafe {
        let name = HSTRING::from(format!("WinTweakOptimizer/{}", crate::setup::VERSION));
        let s = open(WinHttpOpen(&name, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        let _ = WinHttpSetTimeouts(s.0, 10_000, 10_000, 15_000, 30_000);
        let c = open(WinHttpConnect(s.0, &HSTRING::from(host), 443, 0))?;
        let r = open(WinHttpOpenRequest(c.0, w!("GET"), &HSTRING::from(path), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSendRequest(r.0, None, None, 0, 0, 0).map_err(|_| 0u32)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(|_| 0u32)?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut code as *mut _ as _), &mut n, std::ptr::null_mut()).map_err(|_| 0u32)?;
        if code != 200 {
            return Err(code);
        }
        let mut b = vec![0u8; 128 << 10];
        loop {
            let mut n = 0;
            WinHttpReadData(r.0, b.as_mut_ptr() as _, b.len() as u32, &mut n).map_err(|_| 0u32)?;
            if n == 0 {
                return Ok(out);
            }
            out.extend_from_slice(&b[..n as usize]);
            // Більше, ніж обіцяно, не беремо
            if out.len() as u64 > max || !step(out.len() as u64) {
                return Err(0);
            }
        }
    }
}
