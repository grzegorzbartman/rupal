//! `Drupal\Core\Password\PhpassHashedPasswordBase` (the `phpass` module's
//! `PhpassHashedPassword`): Drupal 7 and phpass hashes.

use md5::Md5;
use sha2::{Digest, Sha512};

/// `PhpassHashedPasswordBase::$ITOA64`.
pub const ITOA64: &[u8; 64] = b"./0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
/// `MIN_HASH_COUNT`.
pub const MIN_HASH_COUNT: u32 = 7;
/// `MAX_HASH_COUNT`.
pub const MAX_HASH_COUNT: u32 = 30;
/// `HASH_LENGTH`.
pub const HASH_LENGTH: usize = 55;

/// The digest of a phpass hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Digest64 {
    /// `$S$`: SHA-512 (Drupal 7).
    Sha512,
    /// `$P$`, `$H$`: MD5 (phpass, phpBB3).
    Md5,
}

/// `base64Encode($input, $count)`.
fn base64_encode(input: &[u8]) -> String {
    let count = input.len();
    let mut out = String::new();
    let ch = |v: u32| char::from(ITOA64[(v & 0x3f) as usize]);
    let mut i = 0;
    loop {
        let mut value = u32::from(input[i]);
        i += 1;
        out.push(ch(value));
        if i < count {
            value |= u32::from(input[i]) << 8;
        }
        out.push(ch(value >> 6));
        if i >= count {
            break;
        }
        i += 1;
        if i < count {
            value |= u32::from(input[i]) << 16;
        }
        out.push(ch(value >> 12));
        if i >= count {
            break;
        }
        i += 1;
        out.push(ch(value >> 18));
        if i >= count {
            break;
        }
    }
    out
}

/// `getCountLog2($setting)`: the position of the 4th character in
/// [`ITOA64`] (PHP: `strpos()`, `false` when missing).
pub fn count_log2(setting: &[u8]) -> Option<u32> {
    let c = setting.get(3)?;
    ITOA64.iter().position(|x| x == c).map(|p| p as u32)
}

/// `crypt($algo, $password, $setting)`: the hash (at most 55 characters),
/// or `None` (PHP `FALSE`).
pub fn crypt(algo: Digest64, password: &[u8], setting: &str) -> Option<String> {
    if password.len() > crate::PASSWORD_MAX_LENGTH {
        return None;
    }
    let setting = setting.as_bytes();
    let setting = &setting[..setting.len().min(12)];
    if setting.first() != Some(&b'$') || setting.get(2) != Some(&b'$') {
        return None;
    }
    // A missing 4th character is PHP `''`, and `strpos($itoa, '')` is 0.
    let count_log2 = if setting.len() > 3 {
        count_log2(setting)?
    } else {
        0
    };
    if !(MIN_HASH_COUNT..=MAX_HASH_COUNT).contains(&count_log2) {
        return None;
    }
    let salt = setting.get(4..12)?;
    let mut count = 1u64 << count_log2;
    let hash = match algo {
        Digest64::Sha512 => {
            let mut h = Sha512::new()
                .chain_update(salt)
                .chain_update(password)
                .finalize();
            loop {
                h = Sha512::new()
                    .chain_update(h)
                    .chain_update(password)
                    .finalize();
                count -= 1;
                if count == 0 {
                    break;
                }
            }
            h.to_vec()
        }
        Digest64::Md5 => {
            let mut h = Md5::new()
                .chain_update(salt)
                .chain_update(password)
                .finalize();
            loop {
                h = Md5::new().chain_update(h).chain_update(password).finalize();
                count -= 1;
                if count == 0 {
                    break;
                }
            }
            h.to_vec()
        }
    };
    // The setting is ASCII here: its first 12 bytes passed the checks above
    // only if they are `$`, ITOA64 characters or salt bytes; a non-ASCII salt
    // makes the output differ from any stored hash, like in PHP.
    let mut out = String::from_utf8_lossy(setting).into_owned();
    out.push_str(&base64_encode(&hash));
    let expected = 12 + (8 * hash.len()).div_ceil(6);
    if out.len() != expected {
        return None;
    }
    out.truncate(HASH_LENGTH.min(out.len()));
    Some(out)
}

/// The lower-case hex MD5 of `data` (PHP `md5()`).
pub fn md5_hex(data: &[u8]) -> String {
    Md5::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drupal7_hash() {
        // Drupal 7 hash of "admin" with salt "abcdefgh" and 2^15 rounds
        // (PHP fixture passwords.json, case "malformed" base).
        let h = crypt(Digest64::Sha512, b"admin", "$S$Dabcdefgh").unwrap();
        assert_eq!(h.len(), 55);
        assert_eq!(
            crypt(Digest64::Sha512, b"admin", &h).as_deref(),
            Some(h.as_str())
        );
        assert!(crypt(Digest64::Sha512, b"admin", "$S$4abcdefgh").is_none());
        assert!(crypt(Digest64::Sha512, b"admin", "$S$Dabc").is_none());
        assert_eq!(
            crypt(Digest64::Md5, b"admin", "$P$Babcdefgh")
                .unwrap()
                .len(),
            34
        );
    }
}
