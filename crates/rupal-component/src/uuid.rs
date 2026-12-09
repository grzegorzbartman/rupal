//! Port of `Drupal\Component\Uuid`: version 4 UUID generation
//! (`Uuid\Php::generate()`) and `Uuid::isValid()`.
//!
//! Drupal picks the `Pecl` or `Com` generator when the extension exists; all
//! three give a random lowercase v4 UUID. Rupal uses the `Php` algorithm.

/// `Uuid::VALID_PATTERN` (without the anchors).
pub const VALID_PATTERN: &str = "[0-9a-f]{8}-([0-9a-f]{4}-){3}[0-9a-f]{12}";

/// `Uuid::isValid()`: 36 characters, lowercase hex in groups 8-4-4-4-12.
///
/// Like PHP's `preg_match('/^...$/')`, one trailing `"\n"` is allowed:
/// `$` also matches before a final newline.
pub fn is_valid(uuid: &str) -> bool {
    let s = uuid.strip_suffix('\n').unwrap_or(uuid).as_bytes();
    s.len() == 36
        && s.iter().enumerate().all(|(i, &b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_digit() || (b'a'..=b'f').contains(&b),
        })
}

/// `Uuid\Php::generate()`: a random version 4 UUID, for example
/// `"0e0c9b5f-3c1e-4c8a-9b0b-1f2e3d4c5b6a"`.
pub fn generate() -> String {
    from_random_bytes(rand::random())
}

/// The UUID that `Uuid\Php::generate()` makes when `random_bytes(16)`
/// returns `bytes`.
///
/// PHP takes `bin2hex(random_bytes(16))`, replaces hex digit 12 with the
/// version `4` and sets the two high bits of byte 8 to `10` (RFC 4122
/// variant). The other bits are kept.
pub fn from_random_bytes(bytes: [u8; 16]) -> String {
    let mut b = bytes;
    b[6] = 0x40 | (b[6] & 0x0f);
    b[8] = 0x80 | (b[8] & 0x3f);
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_uuids_are_valid_and_unique() {
        let a = generate();
        let b = generate();
        assert!(is_valid(&a), "{a}");
        assert_ne!(a, b);
        assert_eq!(&a[14..15], "4");
        assert!(matches!(&a[19..20], "8" | "9" | "a" | "b"));
    }
}
