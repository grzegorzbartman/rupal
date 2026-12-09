//! Golden fixtures from PHP 8.5 / Drupal 12.0.0-rc1 (`tests/fixtures/generate.sh`):
//! - `passwords.json`: hashes of 32 passwords in 13 formats and 31 malformed
//!   hashes, with PHP's `check()` (phpass decorating PhpPassword('argon2id')),
//!   `check()` of the wrong password, PhpPassword `check()`,
//!   `password_verify()`, `needsRehash()` for argon2id and bcrypt; the real
//!   `users_field_data.pass` of the MySQL site.
//! - `users-pgsql.json`, `users-mariadb.json`: the users of the other sites.
//! - `rupal-hashes-php.json`: hashes made by Rupal, checked by PHP.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use base64::Engine;
use rupal_password::{
    Algorithm, PasswordInterface, PasswordOptions, PhpPassword, PhpassHashedPassword,
    password_hash, password_verify,
};
use serde_json::{Value, json};

fn load(name: &str) -> Value {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

fn pw(case: &Value) -> Vec<u8> {
    base64::engine::general_purpose::STANDARD
        .decode(case["password_b64"].as_str().unwrap())
        .unwrap()
}

fn with_x(p: &[u8]) -> Vec<u8> {
    let mut p = p.to_vec();
    p.push(b'x');
    p
}

#[test]
fn php_hashes_verify_like_php() {
    let d = load("passwords.json");
    let phpass = PhpassHashedPassword::new(PhpPassword::default());
    let core = PhpPassword::default();
    let bcrypt = PhpPassword::new("2y", PasswordOptions::default());
    let mut total = 0;
    let mut failures = Vec::new();
    for case in d["cases"].as_array().unwrap() {
        let Some(hash) = case["hash"].as_str() else {
            continue;
        };
        total += 1;
        let p = pw(case);
        let got = json!({
            "check": phpass.check(&p, hash),
            "check_wrong": phpass.check(&with_x(&p), hash),
            "check_core": core.check(&p, hash),
            "password_verify": password_verify(&p, hash),
            "needs_rehash": core.needs_rehash(hash),
            "needs_rehash_bcrypt": bcrypt.needs_rehash(hash),
        });
        for (k, v) in got.as_object().unwrap() {
            if &case[k] != v {
                failures.push(format!(
                    "{} {:?} {hash}: {k} php={} rupal={v}",
                    case["label"], case["password_b64"], case[k]
                ));
            }
        }
    }
    eprintln!("{total} hashes, {} mismatches", failures.len());
    // Accepted differences (docs/guides/session-auth.md): crypt() formats that
    // PHP's password_verify() accepts and Drupal never writes: SHA-crypt
    // `$5$`/`$6$`, MD5-crypt `$1$`, DES. Three fields each (check,
    // check_core, password_verify).
    let unsupported = |f: &String| {
        ["$5$", "$6$", "$1$", "abOV.DfJmdnYw"]
            .iter()
            .any(|p| f.contains(&format!("\"YWRtaW4=\") {p}")))
    };
    let (accepted, failures): (Vec<_>, Vec<_>) = failures.into_iter().partition(unsupported);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_eq!(accepted.len(), 12, "{accepted:#?}");
    assert!(total >= 450);
}

/// `hash()` returns `FALSE` (PHP) where the fixture has no hash: passwords
/// longer than 512 bytes (argon2id through PhpPassword) and NUL in bcrypt.
#[test]
fn php_refusals_match() {
    let d = load("passwords.json");
    let core = PhpPassword::default();
    let cost4 = PasswordOptions {
        cost: Some(4),
        ..PasswordOptions::default()
    };
    for case in d["cases"].as_array().unwrap() {
        let p = pw(case);
        let label = case["label"].as_str().unwrap();
        let php_none = case["hash"].is_null();
        match label {
            "argon2id default" => {
                if php_none {
                    assert!(core.hash(&p).is_err(), "{label} {}", p.len());
                } else {
                    assert!(p.len() <= 512);
                }
            }
            // password_hash() directly: no 512-byte limit.
            "bcrypt cost 4" => assert_eq!(
                password_hash(&p, Algorithm::Bcrypt, &cost4).is_err(),
                php_none,
                "{label} {p:?}"
            ),
            _ => {}
        }
    }
}

#[test]
fn reference_site_users_verify() {
    let phpass = PhpassHashedPassword::new(PhpPassword::default());
    let mut n = 0;
    for file in ["passwords.json", "users-pgsql.json", "users-mariadb.json"] {
        for u in load(file)["users"].as_array().unwrap() {
            let Some(pass) = u["pass"].as_str() else {
                continue;
            };
            n += 1;
            assert_eq!(
                phpass.check(b"admin", pass),
                u["check_admin"].as_bool().unwrap(),
                "{file} {u}"
            );
            assert_eq!(
                phpass.needs_rehash(pass),
                u["needs_rehash"].as_bool().unwrap()
            );
        }
    }
    assert_eq!(n, 3);
}

/// Rupal hashes that PHP checked (`generate.sh verify`).
#[test]
fn rupal_hashes_verify_in_php() {
    let rows = load("rupal-hashes-php.json");
    let phpass = PhpassHashedPassword::new(PhpPassword::default());
    let mut n = 0;
    for r in rows.as_array().unwrap() {
        let hash = r["hash"].as_str().unwrap();
        let p = pw(r);
        assert_eq!(r["password_verify"], json!(true), "PHP rejected {hash}");
        assert_eq!(r["check"], json!(true));
        // bcrypt ignores bytes after 72: then the wrong password passes too.
        assert_eq!(
            r["check_wrong"],
            json!(phpass.check(&with_x(&p), hash)),
            "{hash}"
        );
        assert_eq!(
            r["needs_rehash"],
            json!(phpass.needs_rehash(hash)),
            "{hash}"
        );
        assert!(phpass.check(&p, hash));
        n += 1;
    }
    assert!(n >= 30);
}

/// Writes Rupal hashes for `generate.sh verify` to `$RUPAL_WRITE_HASHES`.
#[test]
#[ignore = "fixture generator"]
fn write_rupal_hashes() {
    let out = std::env::var("RUPAL_WRITE_HASHES").unwrap();
    let d = load("passwords.json");
    let mut passwords: Vec<Vec<u8>> = Vec::new();
    for case in d["cases"].as_array().unwrap() {
        let p = pw(case);
        if !passwords.contains(&p) {
            passwords.push(p);
        }
    }
    let services: Vec<(&str, PhpPassword)> = vec![
        ("argon2id", PhpPassword::default()),
        (
            "argon2id",
            PhpPassword::new(
                "argon2id",
                PasswordOptions {
                    memory_cost: Some(2048),
                    time_cost: Some(2),
                    threads: Some(2),
                    cost: None,
                },
            ),
        ),
        (
            "argon2i",
            PhpPassword::new(
                "argon2i",
                PasswordOptions {
                    memory_cost: Some(1024),
                    time_cost: Some(2),
                    ..PasswordOptions::default()
                },
            ),
        ),
        (
            "2y",
            PhpPassword::new(
                "2y",
                PasswordOptions {
                    cost: Some(5),
                    ..PasswordOptions::default()
                },
            ),
        ),
    ];
    let b64 = base64::engine::general_purpose::STANDARD;
    let mut rows = Vec::new();
    for p in &passwords {
        for (_, s) in &services {
            if let Ok(h) = s.hash(p) {
                rows.push(json!({"password_b64": b64.encode(p), "hash": h}));
            }
        }
    }
    std::fs::write(out, serde_json::to_string_pretty(&rows).unwrap()).unwrap();
}
