//! Passwords (`Drupal\Core\Password`).
//!
//! - [`PhpPassword`]: the core `password` service: PHP `password_hash()`,
//!   `password_verify()`, `password_needs_rehash()` with
//!   `%password.algorithm%` (`argon2id` in `core.services.yml`) and
//!   `%password.options%` (`[]`).
//! - [`PhpassHashedPassword`]: the `phpass` module's decorator: Drupal 7
//!   `$S$`, phpass `$P$`/`$H$` and `U$`-prefixed (MD5-upgraded) hashes; other
//!   hashes go to the core service.
//! - [`password_verify`], [`password_needs_rehash`]: the PHP functions.
//!
//! Hashes are PHC strings, the same as PHP's: users keep
//! their passwords. Passwords are bytes (PHP strings). The code ports PHP's C
//! implementation where PHP has its own rules (the hash identifier, libargon2
//! `decode_string()`, crypt_blowfish), and uses the `argon2` and `blowfish`
//! crates for the primitives. Golden fixtures: `tests/fixtures/`.
//!
//! Not supported (PHP `password_verify()` accepts them through `crypt()`):
//! MD5-crypt `$1$`, SHA-crypt `$5$`/`$6$`, DES and extended DES. Drupal never
//! writes them; `password_verify()` returns `false` for them here.

mod argon;
mod bcrypt;
pub mod phpass;

pub use argon::{Cost as Argon2Cost, Variant as Argon2Variant};

/// `PasswordInterface::PASSWORD_MAX_LENGTH`: longer passwords are refused.
pub const PASSWORD_MAX_LENGTH: usize = 512;
/// `PASSWORD_BCRYPT_DEFAULT_COST` (PHP 8.4+).
pub const BCRYPT_DEFAULT_COST: u32 = 12;

/// A hash algorithm of `password_hash()` (`password_algos()` of PHP 8.5 with
/// libargon2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Algorithm {
    /// `2y` (`PASSWORD_BCRYPT`, `PASSWORD_DEFAULT`).
    Bcrypt,
    /// `argon2i`.
    Argon2i,
    /// `argon2id`.
    Argon2id,
}

impl Algorithm {
    /// The algorithm of a `password.algorithm` value (`password_algos()`).
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "2y" => Some(Self::Bcrypt),
            "argon2i" => Some(Self::Argon2i),
            "argon2id" => Some(Self::Argon2id),
            _ => None,
        }
    }

    /// The PHP identifier.
    pub fn id(self) -> &'static str {
        match self {
            Self::Bcrypt => "2y",
            Self::Argon2i => "argon2i",
            Self::Argon2id => "argon2id",
        }
    }
}

/// `%password.options%`: the options of `password_hash()`. `None` is the PHP
/// default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PasswordOptions {
    /// bcrypt `cost` (4..=31).
    pub cost: Option<u32>,
    /// Argon2 `memory_cost` in KiB.
    pub memory_cost: Option<u32>,
    /// Argon2 `time_cost`.
    pub time_cost: Option<u32>,
    /// Argon2 `threads`.
    pub threads: Option<u32>,
}

impl PasswordOptions {
    fn argon2(&self) -> Argon2Cost {
        let d = Argon2Cost::default();
        Argon2Cost {
            memory_cost: self.memory_cost.unwrap_or(d.memory_cost),
            time_cost: self.time_cost.unwrap_or(d.time_cost),
            threads: self.threads.unwrap_or(d.threads),
        }
    }
}

/// An error of `hash()`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PasswordError {
    /// The password is longer than [`PASSWORD_MAX_LENGTH`] (PHP: `hash()`
    /// returns `FALSE`).
    #[error("the password is longer than 512 bytes")]
    TooLong,
    /// PHP `ValueError`: "Bcrypt password must not contain null character".
    #[error("Bcrypt password must not contain null character")]
    NulInBcryptPassword,
    /// PHP `ValueError` for an option out of range.
    #[error("invalid password option: {0}")]
    InvalidOption(&'static str),
}

/// `Drupal\Core\Password\PasswordInterface`.
pub trait PasswordInterface: Send + Sync + std::fmt::Debug {
    /// `hash($password)`.
    fn hash(&self, password: &[u8]) -> Result<String, PasswordError>;
    /// `check($password, $hash)`: `false` for an empty hash.
    fn check(&self, password: &[u8], hash: &str) -> bool;
    /// `needsRehash($hash)`.
    fn needs_rehash(&self, hash: &str) -> bool;
}

/// The identifier of a hash: the text between the 1st and the next `$`
/// (`php_password_algo_extract_ident()`; the first byte is not checked).
fn extract_ident(hash: &str) -> Option<&str> {
    if hash.len() < 3 {
        return None;
    }
    let rest = hash.get(1..)?;
    rest.find('$').map(|end| &rest[..end])
}

/// `php_password_algo_identify_ex($hash, $default)`.
fn identify(hash: &str, default: Option<Algorithm>) -> Option<Algorithm> {
    let Some(ident) = extract_ident(hash) else {
        return default;
    };
    match Algorithm::from_id(ident) {
        Some(a) => Some(a),
        None if ident.len() <= 3 => default,
        None => None,
    }
}

/// PHP `password_verify($password, $hash)`.
pub fn password_verify(password: &[u8], hash: &str) -> bool {
    match identify(hash, Some(Algorithm::Bcrypt)) {
        Some(Algorithm::Argon2id) => argon::verify(password, hash, argon::Variant::Argon2id),
        Some(Algorithm::Argon2i) => argon::verify(password, hash, argon::Variant::Argon2i),
        // `php_password_bcrypt_verify()`: `crypt()` and a compare.
        Some(Algorithm::Bcrypt) => {
            let b = hash.as_bytes();
            let computed = if b.len() >= 4 && b[0] == b'$' && b[1] == b'2' && b[3] == b'$' {
                bcrypt::crypt(password, hash)
            } else {
                // MD5-crypt, SHA-crypt and DES are not supported.
                None
            };
            hash.len() >= 13
                && computed.is_some_and(|c| constant_time_eq(c.as_bytes(), hash.as_bytes()))
        }
        None => false,
    }
}

/// PHP `password_hash($password, $algo, $options)`.
pub fn password_hash(
    password: &[u8],
    algorithm: Algorithm,
    options: &PasswordOptions,
) -> Result<String, PasswordError> {
    let fail = PasswordError::InvalidOption;
    match algorithm {
        Algorithm::Bcrypt => {
            let cost = options.cost.unwrap_or(BCRYPT_DEFAULT_COST);
            if !(4..=31).contains(&cost) {
                return Err(fail("Invalid bcrypt cost parameter specified"));
            }
            if password.contains(&0) {
                return Err(PasswordError::NulInBcryptPassword);
            }
            bcrypt::hash(password, cost).ok_or(fail("bcrypt"))
        }
        Algorithm::Argon2i | Algorithm::Argon2id => {
            let cost = options.argon2();
            if cost.memory_cost < 8 * cost.threads.max(1) {
                return Err(fail("Memory cost is outside of allowed memory range"));
            }
            if cost.time_cost < 1 {
                return Err(fail("Time cost is outside of allowed time range"));
            }
            if cost.threads < 1 || cost.threads > 0x00ff_ffff {
                return Err(fail("Invalid number of threads"));
            }
            let variant = if algorithm == Algorithm::Argon2i {
                argon::Variant::Argon2i
            } else {
                argon::Variant::Argon2id
            };
            argon::hash(password, variant, cost).ok_or(fail("argon2"))
        }
    }
}

/// PHP `password_needs_rehash($hash, $algo, $options)`.
pub fn password_needs_rehash(hash: &str, algorithm: Algorithm, options: &PasswordOptions) -> bool {
    if identify(hash, None) != Some(algorithm) {
        return true;
    }
    match algorithm {
        Algorithm::Bcrypt => {
            let b = hash.as_bytes();
            if !(b.len() == 60 && b.starts_with(b"$2y")) {
                return true;
            }
            // sscanf($hash, "$2y$%ld$"): the default when it does not parse.
            let old = b
                .strip_prefix(b"$2y$")
                .and_then(argon::scanf_long)
                .map_or(i64::from(BCRYPT_DEFAULT_COST), |(v, _)| v);
            old != i64::from(options.cost.unwrap_or(BCRYPT_DEFAULT_COST))
        }
        Algorithm::Argon2i | Algorithm::Argon2id => argon::needs_rehash(hash, options.argon2()),
    }
}

/// `Drupal\Core\Password\PhpPassword` (the core `password` service).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhpPassword {
    algorithm: Algorithm,
    options: PasswordOptions,
}

impl Default for PhpPassword {
    /// `core.services.yml`: `password.algorithm: argon2id`, `password.options: []`.
    fn default() -> Self {
        Self::new("argon2id", PasswordOptions::default())
    }
}

impl PhpPassword {
    /// `new PhpPassword($algorithm, $options)`: an algorithm that is not in
    /// `password_algos()` gives PHP's default (bcrypt) without options.
    pub fn new(algorithm: &str, options: PasswordOptions) -> Self {
        match Algorithm::from_id(algorithm) {
            Some(algorithm) => Self { algorithm, options },
            None => Self {
                algorithm: Algorithm::Bcrypt,
                options: PasswordOptions::default(),
            },
        }
    }

    /// The algorithm of new hashes.
    pub fn algorithm(&self) -> Algorithm {
        self.algorithm
    }
}

impl PasswordInterface for PhpPassword {
    fn hash(&self, password: &[u8]) -> Result<String, PasswordError> {
        if password.len() > PASSWORD_MAX_LENGTH {
            return Err(PasswordError::TooLong);
        }
        password_hash(password, self.algorithm, &self.options)
    }

    fn check(&self, password: &[u8], hash: &str) -> bool {
        if password.len() > PASSWORD_MAX_LENGTH || hash.is_empty() {
            return false;
        }
        password_verify(password, hash)
    }

    fn needs_rehash(&self, hash: &str) -> bool {
        password_needs_rehash(hash, self.algorithm, &self.options)
    }
}

/// `Drupal\phpass\Password\PhpassHashedPassword`: decorates the core
/// password service and checks Drupal 7 / phpass hashes.
#[derive(Debug, Clone, Default)]
pub struct PhpassHashedPassword<P = PhpPassword> {
    core: P,
}

impl<P: PasswordInterface> PhpassHashedPassword<P> {
    /// The decorator of `core`.
    pub fn new(core: P) -> Self {
        Self { core }
    }
}

impl<P: PasswordInterface> PasswordInterface for PhpassHashedPassword<P> {
    fn hash(&self, password: &[u8]) -> Result<String, PasswordError> {
        self.core.hash(password)
    }

    fn check(&self, password: &[u8], hash: &str) -> bool {
        if hash.is_empty() {
            return false;
        }
        // `U$`: a Drupal 6 MD5 hash that user_update_7000() rehashed; the
        // password gets an extra md5().
        let (stored, md5_password);
        let password = match hash.strip_prefix('U') {
            Some(rest) if rest.starts_with('$') => {
                stored = rest;
                md5_password = phpass::md5_hex(password);
                md5_password.as_bytes()
            }
            _ => {
                stored = hash;
                password
            }
        };
        let computed = match stored.get(..3) {
            Some("$S$") => phpass::crypt(phpass::Digest64::Sha512, password, stored),
            Some("$H$" | "$P$") => phpass::crypt(phpass::Digest64::Md5, password, stored),
            _ => return self.core.check(password, stored),
        };
        computed.is_some_and(|c| constant_time_eq(stored.as_bytes(), c.as_bytes()))
    }

    fn needs_rehash(&self, hash: &str) -> bool {
        self.core.needs_rehash(hash)
    }
}

/// The characters of `DefaultPasswordGenerator` (no `l`, `1`, `I`, `O`, `0`).
pub const PASSWORD_GENERATOR_CHARS: &str =
    "abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/// `password_generator` (`DefaultPasswordGenerator::generate($length)`):
/// `length` characters of [`PASSWORD_GENERATOR_CHARS`], each chosen with a
/// uniform random index (PHP `random_int()`).
#[must_use]
pub fn generate_password(length: usize) -> String {
    use rand::Rng;
    let chars = PASSWORD_GENERATOR_CHARS.as_bytes();
    let mut rng = rand::thread_rng();
    (0..length)
        .map(|_| char::from(chars[rng.gen_range(0..chars.len())]))
        .collect()
}

/// `hash_equals()`: compares without an early exit on the content.
pub(crate) fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_passwords_use_the_allowed_characters() {
        let a = generate_password(10);
        assert_eq!(a.len(), 10);
        assert!(a.chars().all(|c| PASSWORD_GENERATOR_CHARS.contains(c)));
        assert_ne!(generate_password(32), generate_password(32));
    }

    #[test]
    fn identifier_rules() {
        assert_eq!(extract_ident("$2y$10$x"), Some("2y"));
        assert_eq!(extract_ident("U$S$D"), Some(""));
        assert_eq!(extract_ident("ab"), None);
        assert_eq!(extract_ident("abOV.DfJmdnYw"), None);
        assert_eq!(identify("$argon2d$v=19", Some(Algorithm::Bcrypt)), None);
        assert_eq!(identify("$S$D", None), None);
        assert_eq!(
            identify("$S$D", Some(Algorithm::Bcrypt)),
            Some(Algorithm::Bcrypt)
        );
    }

    #[test]
    fn core_service_round_trip() {
        let p = PhpPassword::new(
            "argon2id",
            PasswordOptions {
                memory_cost: Some(1024),
                time_cost: Some(1),
                ..PasswordOptions::default()
            },
        );
        let h = p.hash(b"secret").unwrap();
        assert!(p.check(b"secret", &h));
        assert!(!p.check(b"Secret", &h));
        assert!(!p.needs_rehash(&h));
        assert!(PhpPassword::default().needs_rehash(&h));
        assert_eq!(p.hash(&[b'a'; 513]), Err(PasswordError::TooLong));
        assert!(!p.check(b"", ""));
        let b = PhpPassword::new(
            "2y",
            PasswordOptions {
                cost: Some(4),
                ..Default::default()
            },
        );
        assert_eq!(b.hash(b"a\0b"), Err(PasswordError::NulInBcryptPassword));
        assert_eq!(
            PhpPassword::new("md5", PasswordOptions::default()).algorithm(),
            Algorithm::Bcrypt
        );
    }
}
