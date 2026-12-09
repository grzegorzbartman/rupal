//! Port of `Drupal\Component\Utility\Crypt`.
//!
//! PHP replaces `+ / =` of standard base64 with `- _ ''`: that is the
//! URL-safe alphabet without padding.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

/// `Crypt::hashBase64()`: URL-safe base64 of the SHA-256 hash of `data`.
pub fn hash_base64(data: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(data))
}

/// PHP `hash('sha256', $data)`: the SHA-256 hash as lower-case hex.
pub fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `Crypt::hmacBase64()`: URL-safe base64 of HMAC-SHA-256 of `data` with `key`.
pub fn hmac_base64(data: &[u8], key: &[u8]) -> String {
    // HMAC accepts keys of any length; `new_from_slice` cannot fail for it.
    match Hmac::<Sha256>::new_from_slice(key) {
        Ok(mut mac) => {
            mac.update(data);
            URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
        }
        Err(_) => String::new(),
    }
}

/// `Crypt::randomBytesBase64()`: `count` random bytes as URL-safe base64.
pub fn random_bytes_base64(count: usize) -> String {
    let bytes: Vec<u8> = (0..count).map(|_| rand::random::<u8>()).collect();
    URL_SAFE_NO_PAD.encode(bytes)
}
