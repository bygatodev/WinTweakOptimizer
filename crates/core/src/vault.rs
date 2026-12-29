//! Паролі Wi-Fi у файлі збереження: AES-256, ключ із пароля людини (PBKDF2), HMAC від підміни.
//! Вигляд той самий, що у 2.x: сіль 16, вектор 16, зашифроване, HMAC 32.
use crate::{Error, Result};
use aes::Aes256;
use aes::cipher::block_padding::Pkcs7;
use aes::cipher::{BlockModeDecrypt, BlockModeEncrypt, KeyIvInit};
use hmac::{Hmac, KeyInit, Mac};
use sha1::Sha1;
use sha2::Sha256;

const ROUNDS: u32 = 300_000;
fn key(pass: &str, salt: &[u8]) -> [u8; 64] {
    let mut k = [0u8; 64];
    pbkdf2::pbkdf2_hmac::<Sha1>(pass.as_bytes(), salt, ROUNDS, &mut k);
    k
}
pub fn lock(text: &str, pass: &str) -> Result<Vec<u8>> {
    let mut out = vec![0u8; 32];
    getrandom::fill(&mut out).map_err(|e| Error::new(e.to_string()))?;
    let k = key(pass, &out[..16]);
    let e = cbc::Encryptor::<Aes256>::new_from_slices(&k[..32], &out[16..32]).map_err(|e| Error::new(e.to_string()))?;
    out.extend(e.encrypt_padded_vec::<Pkcs7>(text.as_bytes()));
    let mut m = Hmac::<Sha256>::new_from_slice(&k[32..]).unwrap();
    m.update(&out);
    let tag = m.finalize().into_bytes();
    out.extend(tag);
    Ok(out)
}
/// None: пароль не той або файл змінено
pub fn unlock(b: &[u8], pass: &str) -> Option<String> {
    if b.len() < 80 {
        return None;
    }
    let (body, tag) = b.split_at(b.len() - 32);
    let k = key(pass, &body[..16]);
    let mut m = Hmac::<Sha256>::new_from_slice(&k[32..]).unwrap();
    m.update(body);
    m.verify_slice(tag).ok()?;
    let d = cbc::Decryptor::<Aes256>::new_from_slices(&k[..32], &body[16..32]).ok()?;
    String::from_utf8(d.decrypt_padded_vec::<Pkcs7>(&body[32..]).ok()?).ok()
}
