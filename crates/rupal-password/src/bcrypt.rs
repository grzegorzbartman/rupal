//! bcrypt as PHP computes it: a port of `crypt_blowfish.c` (Solar Designer,
//! the code in `ext/standard/crypt_blowfish.c`) on the Blowfish primitives of
//! the `blowfish` crate.
//!
//! PHP behavior kept here:
//! - The password is a C string: bytes after the first NUL are ignored
//!   (`crypt()`; `password_hash()` refuses NUL before it gets here).
//! - The key is the password and its NUL, repeated, cut at 72 bytes.
//! - `$2a$` uses the "safety" key setup, `$2x$` the sign extension bug of old
//!   crypt_blowfish, `$2b$` and `$2y$` the correct setup.
//! - The last salt character is normalized in the output (only its top 2 bits
//!   are used), so a hash with a non-canonical salt never verifies.

use blowfish::Blowfish;

/// The bcrypt base64 alphabet (`BF_itoa64`).
const ITOA64: &[u8; 64] = b"./ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";

/// The initial P-array of Blowfish (digits of pi), used for the `$2a$`
/// safety check only (`BF_init_state.P`).
const ORPHEAN: [u32; 6] = [
    0x4f72_7068,
    0x6561_6e42,
    0x6568_6f6c,
    0x6465_7253,
    0x6372_7944,
    0x6f75_6274,
];

fn atoi64(c: u8) -> Option<u32> {
    ITOA64.iter().position(|&x| x == c).map(|p| p as u32)
}

/// `BF_decode()`: `size` bytes from bcrypt base64.
fn decode(src: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(size);
    let mut it = src.iter();
    let mut next = || it.next().and_then(|&c| atoi64(c));
    while out.len() < size {
        let c1 = next()?;
        let c2 = next()?;
        out.push(((c1 << 2) | ((c2 & 0x30) >> 4)) as u8);
        if out.len() >= size {
            break;
        }
        let c3 = next()?;
        out.push((((c2 & 0x0f) << 4) | ((c3 & 0x3c) >> 2)) as u8);
        if out.len() >= size {
            break;
        }
        let c4 = next()?;
        out.push((((c3 & 0x03) << 6) | c4) as u8);
    }
    Some(out)
}

/// `BF_encode()`.
pub(crate) fn encode(src: &[u8], out: &mut String) {
    let ch = |i: u8| char::from(ITOA64[usize::from(i & 0x3f)]);
    let mut i = 0;
    while i < src.len() {
        let c1 = src[i];
        i += 1;
        out.push(ch(c1 >> 2));
        let mut c = (c1 & 0x03) << 4;
        if i >= src.len() {
            out.push(ch(c));
            break;
        }
        let c2 = src[i];
        i += 1;
        c |= c2 >> 4;
        out.push(ch(c));
        c = (c2 & 0x0f) << 2;
        if i >= src.len() {
            out.push(ch(c));
            break;
        }
        let c2 = src[i];
        i += 1;
        c |= c2 >> 6;
        out.push(ch(c));
        out.push(ch(c2));
    }
}

/// `BF_set_key()`: the 18 key words for the first expansion (`initial`, before
/// the XOR with P) and for the cost loop (`expanded`).
fn set_key(key: &[u8], bug: bool, safety: bool) -> ([u32; 18], [u32; 18]) {
    // C string: up to the first NUL.
    let key = key.split(|&b| b == 0).next().unwrap_or_default();
    let mut expanded = [0u32; 18];
    let mut pos = 0usize;
    let mut sign = 0u32;
    let mut diff = 0u32;
    for word in &mut expanded {
        let mut correct = 0u32;
        let mut buggy = 0u32;
        for j in 0..4 {
            let c = key.get(pos).copied().unwrap_or(0);
            correct = (correct << 8) | u32::from(c);
            // `(BF_word_signed)(signed char)*ptr`: sign extension.
            buggy = (buggy << 8) | (i32::from(c as i8) as u32);
            if j > 0 {
                sign |= buggy & 0x80;
            }
            if pos >= key.len() {
                pos = 0;
            } else {
                pos += 1;
            }
        }
        diff |= correct ^ buggy;
        *word = if bug { buggy } else { correct };
    }
    let mut initial = expanded;
    diff |= diff >> 16;
    diff &= 0xffff;
    diff = diff.wrapping_add(0xffff);
    sign <<= 9;
    sign &= !diff & if safety { 0x10000 } else { 0 };
    initial[0] ^= sign;
    (initial, expanded)
}

fn words_to_bytes(words: &[u32; 18]) -> [u8; 72] {
    let mut out = [0u8; 72];
    for (chunk, w) in out.chunks_exact_mut(4).zip(words) {
        chunk.copy_from_slice(&w.to_be_bytes());
    }
    out
}

/// `crypt($password, $setting)` for a `$2?$` setting: the full 60-character
/// hash, or `None` when the setting is not valid (PHP `crypt()` then gives
/// `*0`/`*1`, and `password_verify()` is `false`).
pub fn crypt(password: &[u8], setting: &str) -> Option<String> {
    let s = setting.as_bytes();
    if s.len() < 7 + 22 || s[0] != b'$' || s[1] != b'2' || s[3] != b'$' || s[6] != b'$' {
        return None;
    }
    // `flags_by_subtype`: a = safety, b/y = correct, x = bug.
    let (bug, safety) = match s[2] {
        b'a' => (false, true),
        b'b' | b'y' => (false, false),
        b'x' => (true, false),
        _ => return None,
    };
    if !(b'0'..=b'3').contains(&s[4]) || !s[5].is_ascii_digit() || (s[4] == b'3' && s[5] > b'1') {
        return None;
    }
    let cost = u32::from(s[4] - b'0') * 10 + u32::from(s[5] - b'0');
    if cost < 4 {
        return None;
    }
    let salt = decode(&s[7..7 + 22], 16)?;

    let (initial, expanded) = set_key(password, bug, safety);
    let mut state = Blowfish::bc_init_state();
    state.salted_expand_key(&salt, &words_to_bytes(&initial));
    let expanded = words_to_bytes(&expanded);
    for _ in 0..(1u64 << cost) {
        state.bc_expand_key(&expanded);
        state.bc_expand_key(&salt);
    }
    let mut ctext = ORPHEAN;
    for i in (0..6).step_by(2) {
        for _ in 0..64 {
            let [l, r] = state.bc_encrypt([ctext[i], ctext[i + 1]]);
            ctext[i] = l;
            ctext[i + 1] = r;
        }
    }
    let mut raw = [0u8; 24];
    for (chunk, w) in raw.chunks_exact_mut(4).zip(ctext) {
        chunk.copy_from_slice(&w.to_be_bytes());
    }

    let mut out = String::with_capacity(60);
    out.push_str(&setting[..7 + 21]);
    // Only the top 2 bits of the last salt character are used.
    let last = atoi64(s[7 + 21])?;
    out.push(char::from(ITOA64[(last & 0x30) as usize]));
    encode(&raw[..23], &mut out);
    Some(out)
}

/// A new `$2y$` hash (`password_hash($password, PASSWORD_BCRYPT, ['cost' => $cost])`).
pub fn hash(password: &[u8], cost: u32) -> Option<String> {
    if !(4..=31).contains(&cost) {
        return None;
    }
    let salt: [u8; 16] = rand::random();
    let mut setting = format!("$2y${cost:02}$");
    encode(&salt, &mut setting);
    crypt(password, &setting)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openwall_test_vectors() {
        // From crypt_blowfish.c (wrapper.c tests).
        let cases: &[(&str, &[u8])] = &[
            (
                "$2a$05$CCCCCCCCCCCCCCCCCCCCC.E5YPO9kmyuRGyh0XouQYb4YMJKvyOeW",
                b"U*U",
            ),
            (
                "$2a$05$CCCCCCCCCCCCCCCCCCCCC.VGOzA784oUp/Z0DY336zx7pLYAy0lwK",
                b"U*U*",
            ),
            (
                "$2a$05$XXXXXXXXXXXXXXXXXXXXXOAcXxm9kjPGEMsLznoKqmqw7tc8WCx4a",
                b"U*U*U",
            ),
            (
                "$2a$05$abcdefghijklmnopqrstuu5s2v8.iXieOjg/.AySBTTZIIVFJeBui",
                b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789chars after 72 are ignored",
            ),
            (
                "$2x$05$/OK.fbVrR/bpIqNJ5ianF.CE5elHaaO4EbggVDjb8P19RukzXSM3e",
                b"\xa3",
            ),
            (
                "$2y$05$/OK.fbVrR/bpIqNJ5ianF.Sa7shbm4.OzKpvFnX1pQLmQW96oUlCq",
                b"\xa3",
            ),
            (
                "$2a$05$/OK.fbVrR/bpIqNJ5ianF.Sa7shbm4.OzKpvFnX1pQLmQW96oUlCq",
                b"\xa3",
            ),
            (
                "$2x$05$/OK.fbVrR/bpIqNJ5ianF.o./n25XVfn6oAPaUvHe.Csk4zRfsYPi",
                b"1\xa3345",
            ),
            (
                "$2a$05$/OK.fbVrR/bpIqNJ5ianF.nqd1wy.pTMdcvrRWxyiGL2eMz.2a85.",
                b"\xff\xff\xa3",
            ),
            (
                "$2a$05$/OK.fbVrR/bpIqNJ5ianF.nRht2l/HRhr6zmCp9vYUvvsqynflf9e",
                b"\xff\xa3345",
            ),
            (
                "$2y$05$/OK.fbVrR/bpIqNJ5ianF.nRht2l/HRhr6zmCp9vYUvvsqynflf9e",
                b"\xff\xa3345",
            ),
            (
                "$2a$05$/OK.fbVrR/bpIqNJ5ianF.6IflQkJytoRVc1yuaNtHfiuq.FRlSIS",
                b"\xa3ab",
            ),
            (
                "$2x$05$/OK.fbVrR/bpIqNJ5ianF.6IflQkJytoRVc1yuaNtHfiuq.FRlSIS",
                b"\xa3ab",
            ),
            (
                "$2y$05$/OK.fbVrR/bpIqNJ5ianF.6IflQkJytoRVc1yuaNtHfiuq.FRlSIS",
                b"\xa3ab",
            ),
            (
                "$2b$05$/OK.fbVrR/bpIqNJ5ianF.CE5elHaaO4EbggVDjb8P19RukzXSM3e",
                b"\xff\xff\xa3",
            ),
            (
                "$2y$05$/OK.fbVrR/bpIqNJ5ianF.CE5elHaaO4EbggVDjb8P19RukzXSM3e",
                b"\xff\xff\xa3",
            ),
            (
                "$2a$05$CCCCCCCCCCCCCCCCCCCCC.7uG0VCzI2bS7j6ymqJi9CdcdxiRTWNy",
                b"",
            ),
        ];
        for (hash, pw) in cases {
            assert_eq!(crypt(pw, hash).as_deref(), Some(*hash), "{pw:?}");
        }
    }

    #[test]
    fn invalid_settings() {
        let h = "$2a$05$CCCCCCCCCCCCCCCCCCCCC.E5YPO9kmyuRGyh0XouQYb4YMJKvyOeW";
        assert!(crypt(b"U*U", &h.replace("$05$", "$03$")).is_none());
        assert!(crypt(b"U*U", &h.replace("$05$", "$32$")).is_none());
        assert!(crypt(b"U*U", &h.replace("$2a$", "$2c$")).is_none());
        assert!(crypt(b"U*U", "$2a$05$short").is_none());
        assert!(crypt(b"U*U", &h.replace("CCCCC.", "CCCC!.")).is_none());
        let fresh = hash(b"secret", 4).unwrap();
        assert_eq!(fresh.len(), 60);
        assert_eq!(crypt(b"secret", &fresh).as_deref(), Some(fresh.as_str()));
    }
}
