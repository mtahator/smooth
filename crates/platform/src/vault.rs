//! The locked folder on disk: everything in it is encrypted (AES-256-GCM) with a key stretched
//! from the master password (PBKDF2, SHA-256), both done by Windows. Neither the password nor the
//! key is ever written down; without the password the file cannot be read by anyone.
use windows::Win32::Security::Cryptography::*;

const MAGIC: &[u8] = b"SMV1";
const ROUNDS: u32 = 600_000;
const HEAD: usize = 4 + 4 + 16 + 12 + 16;

/// What opens the folder while it is open. Wiped when dropped.
pub struct Key {
    key: [u8; 32],
    salt: [u8; 16],
    rounds: u32,
}

impl Drop for Key {
    fn drop(&mut self) {
        for b in &mut self.key {
            unsafe { std::ptr::write_volatile(b, 0) }
        }
    }
}

fn random(out: &mut [u8]) -> Option<()> {
    unsafe { BCryptGenRandom(None, out, BCRYPT_USE_SYSTEM_PREFERRED_RNG).ok().ok() }
}

fn stretch(password: &str, salt: [u8; 16], rounds: u32) -> Option<Key> {
    let mut key = [0u8; 32];
    unsafe { BCryptDeriveKeyPBKDF2(BCRYPT_HMAC_SHA256_ALG_HANDLE, Some(password.as_bytes()), Some(&salt), rounds as u64, &mut key, 0).ok().ok()? };
    Some(Key { key, salt, rounds })
}

/// The key of a new folder.
pub fn create(password: &str) -> Option<Key> {
    let mut salt = [0; 16];
    random(&mut salt)?;
    stretch(password, salt, ROUNDS)
}

/// Encrypt, or decrypt and check that nothing was changed.
fn cipher(key: &Key, nonce: &mut [u8; 12], tag: &mut [u8; 16], input: &[u8], seal: bool) -> Option<Vec<u8>> {
    unsafe {
        let mut h = BCRYPT_KEY_HANDLE::default();
        BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut h, None, &key.key, 0).ok().ok()?;
        let info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
            cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
            dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
            pbNonce: nonce.as_mut_ptr(),
            cbNonce: 12,
            pbTag: tag.as_mut_ptr(),
            cbTag: 16,
            ..Default::default()
        };
        let info = Some(&info as *const _ as *const core::ffi::c_void);
        let mut out = vec![0; input.len()];
        let mut n = 0;
        let done = if seal {
            BCryptEncrypt(h, Some(input), info, None, Some(&mut out), &mut n, BCRYPT_FLAGS(0))
        } else {
            BCryptDecrypt(h, Some(input), info, None, Some(&mut out), &mut n, BCRYPT_FLAGS(0))
        };
        let _ = BCryptDestroyKey(h);
        done.ok().ok()?;
        out.truncate(n as usize);
        Some(out)
    }
}

/// The file for these contents, under a new nonce each time.
pub fn seal(key: &Key, plain: &[u8]) -> Option<Vec<u8>> {
    let (mut nonce, mut tag) = ([0; 12], [0; 16]);
    random(&mut nonce)?;
    let sealed = cipher(key, &mut nonce, &mut tag, plain, true)?;
    Some([MAGIC, &key.rounds.to_le_bytes(), &key.salt, &nonce, &tag, &sealed].concat())
}

/// The contents, if the password is the one and the file is whole.
pub fn open(password: &str, file: &[u8]) -> Option<(Key, Vec<u8>)> {
    if file.len() < HEAD || &file[..4] != MAGIC {
        return None;
    }
    let rounds = u32::from_le_bytes(file[4..8].try_into().ok()?);
    // A made-up number of rounds would hang the bar.
    if !(1..=5_000_000).contains(&rounds) {
        return None;
    }
    let key = stretch(password, file[8..24].try_into().ok()?, rounds)?;
    let mut nonce = file[24..36].try_into().ok()?;
    let mut tag = file[36..HEAD].try_into().ok()?;
    let plain = cipher(&key, &mut nonce, &mut tag, &file[HEAD..], false)?;
    Some((key, plain))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opens_only_with_the_password_and_only_whole() {
        let key = create("correct horse").unwrap();
        let file = seal(&key, b"sk-secret").unwrap();
        assert!(!file.windows(9).any(|w| w == b"sk-secret"));
        assert_ne!(seal(&key, b"sk-secret").unwrap(), file);
        assert_eq!(open("correct horse", &file).unwrap().1, b"sk-secret");
        assert!(open("wrong horse", &file).is_none());
        let mut bent = file.clone();
        *bent.last_mut().unwrap() ^= 1;
        assert!(open("correct horse", &bent).is_none());
    }
}
