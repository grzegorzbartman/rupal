//! Argon2 as PHP computes it (`--with-password-argon2`, libargon2): the
//! encoded string is parsed like libargon2 `decode_string()`, the hash is
//! computed with the `argon2` crate.

use argon2::{Algorithm, Argon2, Params, Version};

/// PHP's default `memory_cost` (KiB), `time_cost`, `threads`
/// (`PASSWORD_ARGON2_DEFAULT_*`).
pub const DEFAULT_MEMORY_COST: u32 = 65_536;
/// `PASSWORD_ARGON2_DEFAULT_TIME_COST`.
pub const DEFAULT_TIME_COST: u32 = 4;
/// `PASSWORD_ARGON2_DEFAULT_THREADS`.
pub const DEFAULT_THREADS: u32 = 1;

/// The Argon2 variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    /// `argon2i`.
    Argon2i,
    /// `argon2id`.
    Argon2id,
}

impl Variant {
    /// The name in the encoded string.
    pub fn name(self) -> &'static str {
        match self {
            Self::Argon2i => "argon2i",
            Self::Argon2id => "argon2id",
        }
    }

    fn algorithm(self) -> Algorithm {
        match self {
            Self::Argon2i => Algorithm::Argon2i,
            Self::Argon2id => Algorithm::Argon2id,
        }
    }
}

/// The cost options (`memory_cost`, `time_cost`, `threads`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cost {
    /// Memory in KiB.
    pub memory_cost: u32,
    /// Iterations.
    pub time_cost: u32,
    /// Lanes (and threads).
    pub threads: u32,
}

impl Default for Cost {
    fn default() -> Self {
        Self {
            memory_cost: DEFAULT_MEMORY_COST,
            time_cost: DEFAULT_TIME_COST,
            threads: DEFAULT_THREADS,
        }
    }
}

/// A decoded hash.
struct Decoded {
    version: u32,
    m: u32,
    t: u32,
    p: u32,
    salt: Vec<u8>,
    out: Vec<u8>,
}

/// `decode_decimal()`: digits, minimal encoding, fits in `u32`
/// (`DECIMAL_U32`).
fn decimal(s: &[u8]) -> Option<(u32, &[u8])> {
    let n = s.iter().take_while(|c| c.is_ascii_digit()).count();
    if n == 0 || (n > 1 && s[0] == b'0') {
        return None;
    }
    let mut acc: u64 = 0;
    for &c in &s[..n] {
        acc = acc.checked_mul(10)?.checked_add(u64::from(c - b'0'))?;
    }
    Some((u32::try_from(acc).ok()?, &s[n..]))
}

fn b64_value(c: u8) -> Option<u32> {
    Some(match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => return None,
    } as u32)
}

/// `from_base64()`: standard alphabet, no padding, unused bits zero.
fn base64(s: &[u8]) -> Option<(Vec<u8>, &[u8])> {
    let mut out = Vec::new();
    let (mut acc, mut acc_len) = (0u32, 0u32);
    let mut i = 0;
    while let Some(d) = s.get(i).and_then(|&c| b64_value(c)) {
        i += 1;
        acc = (acc << 6) + d;
        acc_len += 6;
        if acc_len >= 8 {
            acc_len -= 8;
            out.push(((acc >> acc_len) & 0xff) as u8);
        }
        acc &= (1 << acc_len) - 1;
    }
    if acc_len > 4 || (acc & ((1 << acc_len) - 1)) != 0 {
        return None;
    }
    Some((out, &s[i..]))
}

fn tag<'a>(s: &'a [u8], prefix: &str) -> Option<&'a [u8]> {
    s.strip_prefix(prefix.as_bytes())
}

/// `decode_string()` + `validate_inputs()`.
fn decode(encoded: &str, variant: Variant) -> Option<Decoded> {
    let s = tag(encoded.as_bytes(), "$")?;
    let s = tag(s, variant.name())?;
    let (version, s) = match tag(s, "$v=") {
        Some(rest) => decimal(rest)?,
        None => (0x10, s),
    };
    let (m, s) = decimal(tag(s, "$m=")?)?;
    let (t, s) = decimal(tag(s, ",t=")?)?;
    let (p, s) = decimal(tag(s, ",p=")?)?;
    let (salt, s) = base64(tag(s, "$")?)?;
    let (out, s) = base64(tag(s, "$")?)?;
    if !s.is_empty()
        || out.len() < 4
        || salt.len() < 8
        || t < 1
        || !(1..=0x00ff_ffff).contains(&p)
        || u64::from(m) < 8 * u64::from(p)
        || (version != 0x10 && version != 0x13)
    {
        return None;
    }
    Some(Decoded {
        version,
        m,
        t,
        p,
        salt,
        out,
    })
}

fn compute(
    variant: Variant,
    version: u32,
    cost: Cost,
    password: &[u8],
    salt: &[u8],
    len: usize,
) -> Option<Vec<u8>> {
    let version = if version == 0x10 {
        Version::V0x10
    } else {
        Version::V0x13
    };
    let params = Params::new(cost.memory_cost, cost.time_cost, cost.threads, Some(len)).ok()?;
    let mut out = vec![0u8; len];
    Argon2::new(variant.algorithm(), version, params)
        .hash_password_into(password, salt, &mut out)
        .ok()?;
    Some(out)
}

/// `argon2_verify()`.
pub fn verify(password: &[u8], encoded: &str, variant: Variant) -> bool {
    let Some(d) = decode(encoded, variant) else {
        return false;
    };
    let cost = Cost {
        memory_cost: d.m,
        time_cost: d.t,
        threads: d.p,
    };
    compute(variant, d.version, cost, password, &d.salt, d.out.len())
        .is_some_and(|out| crate::constant_time_eq(&out, &d.out))
}

fn encode_b64(bytes: &[u8], out: &mut String) {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for k in 0..=chunk.len() {
            out.push(char::from(ALPHABET[((n >> (18 - 6 * k)) & 0x3f) as usize]));
        }
    }
}

/// A new hash (`password_hash()`): 16 random salt bytes, 32 output bytes,
/// version 19, `$argon2id$v=19$m=65536,t=4,p=1$<salt>$<hash>`.
pub fn hash(password: &[u8], variant: Variant, cost: Cost) -> Option<String> {
    let salt: [u8; 16] = rand::random();
    let out = compute(variant, 0x13, cost, password, &salt, 32)?;
    let mut s = format!(
        "${}$v=19$m={},t={},p={}$",
        variant.name(),
        cost.memory_cost,
        cost.time_cost,
        cost.threads
    );
    encode_b64(&salt, &mut s);
    s.push('$');
    encode_b64(&out, &mut s);
    Some(s)
}

/// `php_password_argon2_needs_rehash()`: `sscanf($hash,
/// "$%*[argon2id]$v=%ld$m=%ld,t=%ld,p=%ld")`; fields that do not parse are 0.
pub fn needs_rehash(encoded: &str, cost: Cost) -> bool {
    let mut vals = [0i64; 4];
    let s = encoded.as_bytes();
    let mut parse = || -> Option<()> {
        let s = s.strip_prefix(b"$")?;
        let n = s.iter().take_while(|c| b"argon2id".contains(c)).count();
        if n == 0 {
            return None;
        }
        let mut s = &s[n..];
        for (i, lit) in ["$v=", "$m=", ",t=", ",p="].iter().enumerate() {
            s = s.strip_prefix(lit.as_bytes())?;
            let (v, rest) = scanf_long(s)?;
            vals[i] = v;
            s = rest;
        }
        Some(())
    };
    let _ = parse();
    vals[0] != 0x13
        || vals[1] != i64::from(cost.memory_cost)
        || vals[2] != i64::from(cost.time_cost)
        || vals[3] != i64::from(cost.threads)
}

/// `%ld` of `sscanf()`: optional white space and sign, then digits.
pub(crate) fn scanf_long(s: &[u8]) -> Option<(i64, &[u8])> {
    let s = s.trim_ascii_start();
    let (neg, s) = match s.first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let n = s.iter().take_while(|c| c.is_ascii_digit()).count();
    if n == 0 {
        return None;
    }
    let mut v: i64 = 0;
    for &c in &s[..n] {
        v = v.saturating_mul(10).saturating_add(i64::from(c - b'0'));
    }
    Some((if neg { -v } else { v }, &s[n..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_and_verify() {
        let cost = Cost {
            memory_cost: 1024,
            time_cost: 1,
            threads: 1,
        };
        let h = hash(b"admin", Variant::Argon2id, cost).unwrap();
        assert!(h.starts_with("$argon2id$v=19$m=1024,t=1,p=1$"));
        assert!(verify(b"admin", &h, Variant::Argon2id));
        assert!(!verify(b"admin", &h, Variant::Argon2i));
        assert!(!verify(b"admim", &h, Variant::Argon2id));
        assert!(!needs_rehash(&h, cost));
        assert!(needs_rehash(&h, Cost::default()));
    }

    #[test]
    fn php_hash_of_admin() {
        // password_hash('admin', PASSWORD_ARGON2ID) in PHP 8.5 (DDEV).
        let h = "$argon2id$v=19$m=65536,t=4,p=1$RTl4TEM4TjJjeWl1a25DaA$bS8fsMpF23dYPgQ9+qUfhIWlrom7k0ny6heMF4DLP2s";
        assert!(verify(b"admin", h, Variant::Argon2id));
        assert!(!needs_rehash(h, Cost::default()));
    }

    #[test]
    fn decoder_is_strict() {
        assert!(decimal(b"019").is_none());
        assert_eq!(decimal(b"0,").map(|x| x.0), Some(0));
        assert!(decimal(b"4294967296").is_none());
        assert!(base64(b"QQ").is_some());
        assert!(base64(b"QR").is_none()); // unused bits set
        assert!(base64(b"Q").is_none()); // 6 bits left
    }
}
