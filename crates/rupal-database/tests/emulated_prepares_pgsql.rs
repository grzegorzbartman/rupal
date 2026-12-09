//! PostgreSQL emulated prepares.
//!
//! Drupal's pgsql driver sets `PDO::ATTR_EMULATE_PREPARES` too: PDO puts
//! the quoted values into the SQL text (`pgsql_handle_quoter()`: strings
//! with `PQescapeStringConn()`, `PARAM_LOB` blob fields with
//! `PQescapeByteaConn()`) and the server types the untyped literals from
//! their context.
//!
//! - `interpolation_equals_pdo_sent_sql`: the PDO golden (`pdo_sent_pgsql.json`,
//!   made by `pdo_sent_pgsql.php` in the PHP 8.5 container of the PostgreSQL
//!   reference site);
//! - `values_stay_in_their_literal`: lexer proof without a server;
//! - live tests (`RUPAL_EMU_PGSQL_URL`, a scratch database, for example
//!   `postgres://db:db@127.0.0.1:<port>/fix_emu`): rows equal PHP's, random
//!   values round-trip with the server as the oracle, the settings that
//!   change string literals are refused.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::placeholder::interpolate_pgsql;
use rupal_database::{Args, Connection, ConnectionOptions, Value, args};

fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

type GoldenCase = (String, String, Args, Vec<u8>, Vec<Option<Vec<u8>>>);

fn golden_cases() -> Vec<GoldenCase> {
    let json: serde_json::Value = serde_json::from_str(include_str!(
        "fixtures/emulated_prepares/pdo_sent_pgsql.json"
    ))
    .unwrap();
    json.as_array()
        .unwrap()
        .iter()
        .map(|c| {
            let mut args = Args::new();
            for (k, t) in c["args"].as_object().unwrap() {
                let t = t.as_array().unwrap();
                let v = match t[0].as_str().unwrap() {
                    "int" => Value::Int(t[1].as_i64().unwrap()),
                    "float" => Value::Float(t[1].as_str().unwrap().parse().unwrap()),
                    "null" => Value::Null,
                    "str" => Value::Str(String::from_utf8(hex(t[1].as_str().unwrap())).unwrap()),
                    // Drupal's blob fields: rupal-database binds them as bytes.
                    "lob" => Value::Bytes(hex(t[1].as_str().unwrap())),
                    other => panic!("type {other}"),
                };
                args.add(k.clone(), v);
            }
            let row = c["row_hex"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().map(hex))
                .collect();
            (
                c["name"].as_str().unwrap().to_owned(),
                c["sql"].as_str().unwrap().to_owned(),
                args,
                hex(c["sent_hex"].as_str().unwrap()),
                row,
            )
        })
        .collect()
}

#[test]
fn interpolation_equals_pdo_sent_sql() {
    let cases = golden_cases();
    assert_eq!(cases.len(), 14);
    for (name, sql, args, sent, _) in cases {
        let got = interpolate_pgsql(&sql, &args).unwrap();
        assert_eq!(
            got.as_bytes(),
            sent.as_slice(),
            "{name}: {got} vs {}",
            String::from_utf8_lossy(&sent)
        );
    }
}

fn value_bytes(v: &Value) -> Option<Vec<u8>> {
    match v {
        Value::Bytes(b) => Some(b.clone()),
        other => other.to_php_string().map(String::into_bytes),
    }
}

#[tokio::test]
async fn pdo_rows_pgsql() {
    let Some(url) = rupal_test_support::env("RUPAL_EMU_PGSQL_URL") else {
        return;
    };
    let c = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    for (name, sql, args, _, row) in golden_cases() {
        let rows = c.fetch_all(&sql, &args).await.unwrap();
        let got: Vec<Option<Vec<u8>>> = rows[0]
            .columns()
            .iter()
            .map(|(_, v)| value_bytes(v))
            .collect();
        assert_eq!(got, row, "{name}");
    }
}

/// xorshift64*: a fixed seed checks the same inputs in every run;
/// `RUPAL_EMU_SEED` checks others.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % (n as u64)).unwrap()
    }
}

/// Text that matters for quoting and lexing: quotes, backslashes, comment
/// and dollar-quote starts, placeholders, multi-byte characters. PostgreSQL
/// text is valid UTF-8 without NUL.
fn random_text(rng: &mut Rng) -> String {
    const SPECIAL: &[&str] = &[
        "'", "\\", "\"", "\x1a", "\n", "\r", "\t", "%", "_", "?", ":", ";", "-", "--", "/*", "*/",
        "$", "$$", "$1", "E'", "e'", "''", "\\'", ":a", "::", " ",
    ];
    const CHARS: [&str; 5] = ["\u{e9}", "\u{65e5}", "\u{1f980}", "\u{bf}", "\u{feff}"];
    let len = rng.below(24);
    let mut out = String::new();
    for _ in 0..len {
        match rng.below(10) {
            0..=4 => out.push_str(SPECIAL[rng.below(SPECIAL.len())]),
            5 | 6 => out.push(char::from(b' ' + u8::try_from(rng.below(95)).unwrap())),
            7 => out.push_str(CHARS[rng.below(CHARS.len())]),
            _ => out
                .push(char::from_u32(u32::try_from(rng.below(0x2000)).unwrap() + 1).unwrap_or('x')),
        }
    }
    out
}

fn random_bytes(rng: &mut Rng) -> Vec<u8> {
    let len = rng.below(24);
    (0..len)
        .map(|_| match rng.below(4) {
            0 => b"\0'\\\"x$-"[rng.below(7)],
            _ => u8::try_from(rng.below(256)).unwrap(),
        })
        .collect()
}

fn lower_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[tokio::test]
async fn quoting_round_trip_pgsql() {
    let Some(url) = rupal_test_support::env("RUPAL_EMU_PGSQL_URL") else {
        return;
    };
    let seed = std::env::var("RUPAL_EMU_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0x05ee_dd55_u64);
    let mut rng = Rng(seed);
    let c = Connection::connect(
        &url,
        ConnectionOptions {
            prefix: "emu_quote_".into(),
            ..ConnectionOptions::default()
        },
    )
    .await
    .unwrap();
    c.query("DROP TABLE IF EXISTS {t}", &Args::new())
        .await
        .unwrap();
    c.query(
        "CREATE TABLE {t} (id INT NOT NULL PRIMARY KEY, s VARCHAR(255) NULL, b BYTEA NULL)",
        &Args::new(),
    )
    .await
    .unwrap();
    let n = 2000;
    for id in 0..n {
        let a = random_text(&mut rng);
        let s2 = random_text(&mut rng);
        let b = random_bytes(&mut rng);
        let args = args![":a" => a.clone(), ":s" => s2.clone(), ":b" => Value::Bytes(b.clone())];
        let rows = c
            .fetch_all(
                "SELECT :a AS a, encode(convert_to(:a, 'UTF8'), 'hex') AS h, :s AS s, encode(:b, 'hex') AS hb",
                &args,
            )
            .await
            .unwrap_or_else(|e| panic!("{a:?} {s2:?} {b:?}: {e}"));
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!(row.columns().len(), 4, "{a:?} {s2:?}");
        assert_eq!(row.get_str("a"), Some(a.as_str()), "{a:?}");
        assert_eq!(row.get_str("s"), Some(s2.as_str()), "{s2:?}");
        assert_eq!(row.get_str("h"), Some(lower_hex(a.as_bytes()).as_str()));
        assert_eq!(row.get_str("hb"), Some(lower_hex(&b).as_str()), "{b:?}");
        // Stored through the insert builder (blob field: bytes), found again
        // by both values.
        let mut ins = c.insert("t");
        ins.set([
            ("id", Value::from(id)),
            ("s", Value::from(a.clone())),
            ("b", Value::Bytes(b.clone())),
        ]);
        c.execute_insert(&ins).await.unwrap();
        let back = c
            .fetch_all(
                "SELECT [s], encode([b], 'hex') AS b FROM {t} WHERE [id] = :id AND [b] = :b AND [s] = :s",
                &args![":id" => id, ":b" => Value::Bytes(b.clone()), ":s" => a.clone()],
            )
            .await
            .unwrap();
        assert_eq!(back.len(), 1, "{a:?} {b:?}");
        assert_eq!(back[0].get_str("s"), Some(a.as_str()));
        assert_eq!(back[0].get_str("b"), Some(lower_hex(&b).as_str()));
    }
    c.query("DROP TABLE {t}", &Args::new()).await.unwrap();
    eprintln!("pgsql emulated prepares: {n} random value sets round-tripped (seed {seed})");
}

/// Without a database: after interpolation, the text outside the string
/// literals is the template's text without its placeholders, by
/// PostgreSQL's rules for `'...'` with `standard_conforming_strings` on.
#[test]
fn values_stay_in_their_literal() {
    let mut rng = Rng(0x00c0_ffee);
    for _ in 0..20_000 {
        let a = random_text(&mut rng);
        let b = random_bytes(&mut rng);
        let s = random_text(&mut rng);
        let a = a.replace('\0', "");
        let args = args![":a" => a, ":b" => Value::Bytes(b), ":s" => s.replace('\0', "")];
        let sql = interpolate_pgsql("SELECT :a, x(:b) AND :s = :a -- c\n", &args).unwrap();
        assert_eq!(
            outside_literals(&sql),
            "SELECT , x() AND  =  -- c\n",
            "{sql}"
        );
    }
}

/// PostgreSQL's lexer for `'...'` (`standard_conforming_strings` on): a
/// doubled quote is a quote, a backslash is a plain byte.
fn outside_literals(sql: &str) -> String {
    let b = sql.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\'' {
            i += 1;
            loop {
                assert!(i < b.len(), "unterminated literal: {sql}");
                match b[i] {
                    b'\'' if b.get(i + 1) == Some(&b'\'') => i += 2,
                    b'\'' => {
                        i += 1;
                        break;
                    }
                    _ => i += 1,
                }
            }
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap()
}

/// The settings that change how the server reads string literals cannot be
/// set through a Rupal connection; values that name them are data.
#[tokio::test]
async fn quoting_settings_are_refused() {
    let Some(url) = rupal_test_support::env("RUPAL_EMU_PGSQL_URL") else {
        return;
    };
    let c = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    assert!(
        c.query("SET standard_conforming_strings = off", &Args::new())
            .await
            .is_err()
    );
    assert!(
        c.query("SET client_encoding = 'SQL_ASCII'", &Args::new())
            .await
            .is_err()
    );
    let rows = c
        .fetch_all(
            // The setting's name is a value here: statements may not name it.
            "SELECT :a AS a, (SELECT setting FROM pg_settings WHERE name = :n) AS scs",
            &args![
                ":a" => "standard_conforming_strings client_encoding",
                ":n" => "standard_conforming_strings",
            ],
        )
        .await
        .unwrap();
    assert_eq!(
        rows[0].get_str("a"),
        Some("standard_conforming_strings client_encoding")
    );
    assert_eq!(rows[0].get_str("scs"), Some("on"));
    // A NUL byte in text is an error, as before (the server refuses it).
    assert!(
        c.fetch_all("SELECT :a", &args![":a" => "a\0b"])
            .await
            .is_err()
    );
}
