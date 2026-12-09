//! MySQL/MariaDB emulated prepares.
//!
//! Drupal's MySQL driver sets `PDO::ATTR_EMULATE_PREPARES`: PDO puts the
//! quoted values into the SQL text and sends it with the text protocol, so
//! the server plans a statement with literals. A server-side prepared
//! statement can get another plan, and a query without a full `ORDER BY`
//! then returns its rows in another order.
//!
//! - `l269_row_order_*`: the JSON:API query on a copy of its five
//!   tables (fixture `l269_tables.sql`, created with the prefix `emu_l269_`
//!   and dropped at the end) gives the row order of the same SQL with
//!   literals (sent by sqlx's text protocol, like PDO), and on MySQL 8.0 the
//!   order of PHP (`relationship_query` golden: 1, 4, 5, 2).
//!
//! Live tests run when `RUPAL_EMU_MYSQL_URL` / `RUPAL_EMU_MARIADB_URL` are set
//! to a scratch database (never a reference site's database), for example
//! `mysql://root:root@127.0.0.1:<port>/emu_test`.

// Integration test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::placeholder::interpolate_mysql;
use rupal_database::{Args, Connection, ConnectionOptions, Value, args};

const TABLES: [&str; 5] = [
    "node",
    "node__field_tags",
    "taxonomy_term_data",
    "taxonomy_term_field_data",
    "node_field_data",
];

/// The join query (`relationship_query` golden `node/jsonapi_tags_name_not_anon`).
const L269_SQL: &str = "SELECT \"base_table\".\"vid\" AS \"vid\", \"base_table\".\"nid\" AS \"nid\"\nFROM\n{node} \"base_table\"\nINNER JOIN {node__field_tags} \"node__field_tags\" ON [node__field_tags].[entity_id] = [base_table].[nid]\nLEFT OUTER JOIN {taxonomy_term_data} \"taxonomy_term_data\" ON [taxonomy_term_data].[tid] = [node__field_tags].[field_tags_target_id]\nINNER JOIN {taxonomy_term_field_data} \"taxonomy_term_field_data\" ON [taxonomy_term_field_data].[tid] = [taxonomy_term_data].[tid]\nINNER JOIN {node__field_tags} \"node__field_tags_2\" ON [node__field_tags_2].[entity_id] = [base_table].[nid]\nLEFT OUTER JOIN {taxonomy_term_data} \"taxonomy_term_data_2\" ON [taxonomy_term_data_2].[tid] = [node__field_tags_2].[field_tags_target_id]\nINNER JOIN {taxonomy_term_field_data} \"taxonomy_term_field_data_2\" ON [taxonomy_term_field_data_2].[tid] = [taxonomy_term_data_2].[tid]\nINNER JOIN {node_field_data} \"node_field_data\" ON [node_field_data].[nid] = [base_table].[nid]\nWHERE (\"taxonomy_term_field_data\".\"name\" NOT LIKE :db_condition_placeholder_0 ESCAPE '\\\\') AND (\"taxonomy_term_field_data_2\".\"status\" = :db_condition_placeholder_1) AND (\"node_field_data\".\"status\" = :db_condition_placeholder_2) AND (\"node_field_data\".\"type\" = :db_condition_placeholder_3)\nGROUP BY \"base_table\".\"vid\", \"base_table\".\"nid\"\nLIMIT 51 OFFSET 0";

fn l269_args() -> Args {
    args![
        ":db_condition_placeholder_0" => "Rust",
        ":db_condition_placeholder_1" => "1",
        ":db_condition_placeholder_2" => "1",
        ":db_condition_placeholder_3" => "article",
    ]
}

/// The oracle: the same SQL with the literals that PDO writes, sent by
/// sqlx's text protocol on its own connection (no Rupal code in between).
async fn literal_order(url: &str, prefix: &str) -> Vec<i64> {
    use sqlx::{AssertSqlSafe, Connection as _, Row as _};
    let sql = L269_SQL
        .replace(":db_condition_placeholder_0", "'Rust'")
        .replace(":db_condition_placeholder_1", "'1'")
        .replace(":db_condition_placeholder_2", "'1'")
        .replace(":db_condition_placeholder_3", "'article'")
        .replace(['[', ']'], "\"");
    let mut sql = sql;
    for t in TABLES {
        sql = sql.replace(&format!("{{{t}}}"), &format!("\"{prefix}{t}\""));
    }
    let url = url.replacen("mariadb:", "mysql:", 1);
    let mut c = sqlx::MySqlConnection::connect(&url).await.unwrap();
    sqlx::raw_sql("SET sql_mode = 'ANSI,TRADITIONAL'")
        .execute(&mut c)
        .await
        .unwrap();
    let rows = sqlx::raw_sql(AssertSqlSafe(sql))
        .fetch_all(&mut c)
        .await
        .unwrap();
    rows.iter()
        .map(|r| {
            let s: String = r.try_get_unchecked::<String, _>("nid").unwrap();
            s.parse().unwrap()
        })
        .collect()
}

async fn setup_l269(c: &Connection) {
    for t in TABLES {
        if c.table_exists(t).await.unwrap() {
            c.drop_table(t).await.unwrap();
        }
    }
    let sql = include_str!("fixtures/emulated_prepares/l269_tables.sql");
    for stmt in sql.split(";\n") {
        let stmt = stmt.trim();
        if !stmt.is_empty() {
            c.query(stmt, &Args::new()).await.unwrap();
        }
    }
}

async fn drop_l269(c: &Connection) {
    for t in TABLES {
        c.drop_table(t).await.unwrap();
    }
}

async fn l269(url: &str, php_order: Option<&[i64]>) {
    let prefix = "emu_l269_";
    let c = Connection::connect(
        url,
        ConnectionOptions {
            prefix: prefix.into(),
            ..ConnectionOptions::default()
        },
    )
    .await
    .unwrap();
    setup_l269(&c).await;
    let rows = c.fetch_all(L269_SQL, &l269_args()).await.unwrap();
    let got: Vec<i64> = rows.iter().map(|r| r.get_i64("nid").unwrap()).collect();
    let literal = literal_order(url, prefix).await;
    drop_l269(&c).await;
    assert_eq!(got, literal, "Rupal order vs the literal SQL's order");
    if let Some(php) = php_order {
        assert_eq!(got, php, "Rupal order vs PHP's order");
    }
}

#[tokio::test]
async fn l269_row_order_mysql() {
    let Some(url) = rupal_test_support::env("RUPAL_EMU_MYSQL_URL") else {
        return;
    };
    l269(&url, Some(&[1, 4, 5, 2])).await;
}

#[tokio::test]
async fn l269_row_order_mariadb() {
    let Some(url) = rupal_test_support::env("RUPAL_EMU_MARIADB_URL") else {
        return;
    };
    l269(&url, None).await;
}

// ---------------------------------------------------------------------
// PDO golden: the SQL text that PDO sends (fixture `pdo_sent.json`, made by
// `pdo_sent.php` with Drupal's PDO options in PHP 8.5).
// ---------------------------------------------------------------------

fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

type GoldenCase = (String, String, Args, Vec<u8>, Vec<Option<Vec<u8>>>);

fn golden_cases() -> Vec<GoldenCase> {
    let json: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/emulated_prepares/pdo_sent.json")).unwrap();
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
    assert_eq!(cases.len(), 10);
    for (name, sql, args, sent, _) in cases {
        let got = interpolate_mysql(&sql, &args).unwrap();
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

async fn golden_rows(url: &str) {
    let c = Connection::connect(url, ConnectionOptions::default())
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

#[tokio::test]
async fn pdo_rows_mysql() {
    let Some(url) = rupal_test_support::env("RUPAL_EMU_MYSQL_URL") else {
        return;
    };
    golden_rows(&url).await;
}

#[tokio::test]
async fn pdo_rows_mariadb() {
    let Some(url) = rupal_test_support::env("RUPAL_EMU_MARIADB_URL") else {
        return;
    };
    golden_rows(&url).await;
}

// ---------------------------------------------------------------------
// Security proof: for random byte strings, the interpolated statement
// returns exactly the bound values (the server's own parser is the
// oracle), also next to each other and stored in text and blob columns.
// ---------------------------------------------------------------------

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

/// Bytes that matter for quoting and lexing, multi-byte characters, broken
/// sequences and random bytes.
fn random_bytes(rng: &mut Rng) -> Vec<u8> {
    const SPECIAL: &[u8] = b"\0'\\\"\x1a\n\r\t%_?:;-#/*`$ ";
    const CHARS: [&str; 6] = [
        "\u{e9}",
        "\u{65e5}",
        "\u{1f980}",
        "\u{bf}",
        "\u{5c}",
        "\u{feff}",
    ];
    const BROKEN: [u8; 6] = [0xc3, 0xe6, 0xf0, 0xbf, 0x80, 0x5c];
    let len = rng.below(24);
    let mut out = Vec::new();
    for _ in 0..len {
        match rng.below(10) {
            0..=3 => out.push(SPECIAL[rng.below(SPECIAL.len())]),
            4 | 5 => out.push(b' ' + u8::try_from(rng.below(95)).unwrap()),
            6 => out.extend_from_slice(CHARS[rng.below(CHARS.len())].as_bytes()),
            // A lead byte without its continuation, a lone continuation.
            7 => out.push(BROKEN[rng.below(BROKEN.len())]),
            _ => out.push(u8::try_from(rng.below(256)).unwrap()),
        }
    }
    out
}

fn as_value(bytes: &[u8], rng: &mut Rng) -> Value {
    match std::str::from_utf8(bytes) {
        Ok(s) if rng.below(2) == 0 => Value::Str(s.to_owned()),
        _ => Value::Bytes(bytes.to_vec()),
    }
}

fn upper_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect()
}

async fn round_trip(url: &str, n: i64) {
    let seed = std::env::var("RUPAL_EMU_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0x05ee_dd55_u64);
    let mut rng = Rng(seed);
    let c = Connection::connect(
        url,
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
        "CREATE TABLE {t} (id INT NOT NULL PRIMARY KEY, s VARCHAR(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NULL, b LONGBLOB NULL)",
        &Args::new(),
    )
    .await
    .unwrap();
    for id in 0..n {
        let a = random_bytes(&mut rng);
        let b = random_bytes(&mut rng);
        let va = as_value(&a, &mut rng);
        let vb = as_value(&b, &mut rng);
        let args = args![":a" => va.clone(), ":b" => vb.clone()];
        let rows = c
            .fetch_all(
                "SELECT :a AS a, HEX(:a) AS h, :b AS b, HEX(:b) AS hb",
                &args,
            )
            .await
            .unwrap_or_else(|e| panic!("{a:?} {b:?}: {e}"));
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!(row.columns().len(), 4, "{a:?} {b:?}");
        assert_eq!(row.get_str("h"), Some(upper_hex(&a).as_str()), "{a:?}");
        assert_eq!(row.get_str("hb"), Some(upper_hex(&b).as_str()), "{b:?}");
        assert_eq!(value_bytes(row.get("a").unwrap()), Some(a.clone()), "{a:?}");
        assert_eq!(value_bytes(row.get("b").unwrap()), Some(b.clone()), "{b:?}");
        // Stored: text (valid UTF-8 only) and blob, found again by value.
        let s = std::str::from_utf8(&a).ok().map(str::to_owned);
        let mut ins = c.insert("t");
        ins.set([
            ("id", Value::from(id)),
            ("s", Value::from(s.clone())),
            ("b", vb.clone()),
        ]);
        c.execute_insert(&ins).await.unwrap();
        let back = c
            .fetch_all(
                "SELECT HEX([s]) AS s, HEX([b]) AS b FROM {t} WHERE [id] = :id AND [b] = :b",
                &args![":id" => id, ":b" => vb],
            )
            .await
            .unwrap();
        assert_eq!(back.len(), 1, "{b:?}");
        assert_eq!(
            back[0].get_str("s").map(str::to_owned),
            s.map(|s| upper_hex(s.as_bytes()))
        );
        assert_eq!(back[0].get_str("b"), Some(upper_hex(&b).as_str()));
    }
    c.query("DROP TABLE {t}", &Args::new()).await.unwrap();
    eprintln!("emulated prepares: {n} random value pairs round-tripped (seed {seed})");
}

#[tokio::test]
async fn quoting_round_trip_mysql() {
    let Some(url) = rupal_test_support::env("RUPAL_EMU_MYSQL_URL") else {
        return;
    };
    round_trip(&url, 2000).await;
}

#[tokio::test]
async fn quoting_round_trip_mariadb() {
    let Some(url) = rupal_test_support::env("RUPAL_EMU_MARIADB_URL") else {
        return;
    };
    round_trip(&url, 2000).await;
}

/// Without a database: after interpolation, the text outside the string
/// literals is the template's text without its placeholders (no value
/// leaves its literal), by MySQL's lexing rules for literals.
#[test]
fn values_stay_in_their_literal() {
    let mut rng = Rng(0x00c0_ffee);
    for _ in 0..20_000 {
        let a = random_bytes(&mut rng);
        let b = random_bytes(&mut rng);
        let mut args = args![":a" => as_value(&a, &mut rng), ":b" => as_value(&b, &mut rng)];
        args.add("0", Value::Int(7));
        let sql = interpolate_mysql("SELECT :a, x(:b) AND ? = :a", &args).unwrap();
        assert_eq!(outside_literals(&sql), "SELECT , x() AND  = ", "{sql}");
    }
}

/// MySQL's lexer for `'...'` and `X'...'` in the default `sql_mode`: a
/// backslash escapes the next byte, a doubled quote is a quote.
fn outside_literals(sql: &str) -> String {
    let b = sql.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'X' && b.get(i + 1) == Some(&b'\'') {
            i += 1;
            continue;
        }
        if b[i] == b'\'' {
            i += 1;
            loop {
                assert!(i < b.len(), "unterminated literal: {sql}");
                match b[i] {
                    b'\\' => i += 2,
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
        if b[i..].starts_with(b"NULL") {
            i += 4;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap()
}

/// `NO_BACKSLASH_ESCAPES` would make the backslash escapes unsafe.
#[tokio::test]
async fn no_backslash_escapes_is_refused() {
    let Some(url) = rupal_test_support::env("RUPAL_EMU_MYSQL_URL") else {
        return;
    };
    let c = Connection::connect(&url, ConnectionOptions::default())
        .await
        .unwrap();
    assert!(
        c.query("SET sql_mode = 'ANSI,NO_BACKSLASH_ESCAPES'", &Args::new())
            .await
            .is_err()
    );
    assert!(
        c.query("SET sql_mode = :m", &args![":m" => "ANSI"])
            .await
            .is_err()
    );
    // Values that contain the words are data.
    let rows = c
        .fetch_all(
            "SELECT :a AS a",
            &args![":a" => "NO_BACKSLASH_ESCAPES sql_mode"],
        )
        .await
        .unwrap();
    assert_eq!(rows[0].get_str("a"), Some("NO_BACKSLASH_ESCAPES sql_mode"));
}

// ---------------------------------------------------------------------
// Latency: `cargo test --release -p rupal-database
// --test emulated_prepares bench_latency -- --ignored --nocapture` with
// `RUPAL_EMU_MYSQL_URL` (a scratch database with copies of `config` and the
// join tables). The baseline is sqlx's server-side prepared statement
// (cached per connection: `PREPARE` once, then `EXECUTE`), the path.
// ---------------------------------------------------------------------

fn percentile(sorted: &[u128], p: usize) -> u128 {
    sorted[(sorted.len() * p / 100).min(sorted.len() - 1)]
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "benchmark: run by hand"]
async fn bench_latency() {
    use sqlx::{AssertSqlSafe, Executor as _};
    use std::time::Instant;
    let Some(url) = rupal_test_support::env("RUPAL_EMU_MYSQL_URL") else {
        return;
    };
    let prefix = "emu_l269_";
    let c = Connection::connect(
        &url,
        ConnectionOptions {
            prefix: prefix.into(),
            max_connections: Some(1),
        },
    )
    .await
    .unwrap();
    setup_l269(&c).await;
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(1)
        .after_connect(|conn, _| {
            Box::pin(async move {
                conn.execute("SET sql_mode = 'ANSI,TRADITIONAL'").await?;
                Ok(())
            })
        })
        .connect(&url.replacen("mariadb:", "mysql:", 1))
        .await
        .unwrap();
    let config_sql =
        "SELECT [name], [data] FROM {config} WHERE [collection] = :c AND [name] IN (:n0, :n1, :n2)";
    let config_args = args![":c" => "", ":n0" => "system.site", ":n1" => "system.theme", ":n2" => "node.settings"];
    let key_sql = "SELECT [nid] FROM {node_field_data} WHERE [nid] = :id";
    let key_args = args![":id" => 3];
    let cases: [(&str, &str, Args, bool); 3] = [
        ("pk lookup", key_sql, key_args, false),
        ("config IN (3)", config_sql, config_args, true),
        ("join", L269_SQL, l269_args(), false),
    ];
    let n = 3000;
    for (name, sql, args, unprefixed) in cases {
        // The config copy has no prefix: its own connection.
        let (conn, sql_text) = if !unprefixed {
            (None, sql.to_owned())
        } else {
            (
                Some(
                    Connection::connect(
                        &url,
                        ConnectionOptions {
                            max_connections: Some(1),
                            ..ConnectionOptions::default()
                        },
                    )
                    .await
                    .unwrap(),
                ),
                sql.to_owned(),
            )
        };
        let rc = conn.as_ref().unwrap_or(&c);
        let pre = rc.preprocess(&sql_text).unwrap();
        let p = rupal_database::placeholder::to_positional(rc.driver(), &pre, &args).unwrap();
        let text = interpolate_mysql(&pre, &args).unwrap();
        let mut emu = Vec::with_capacity(n);
        let mut prep = Vec::with_capacity(n);
        let mut raw = Vec::with_capacity(n);
        for round in 0..(n + 300) {
            // sqlx's text protocol alone (no Rupal layer).
            let t = Instant::now();
            let rows = sqlx::raw_sql(AssertSqlSafe(text.clone()))
                .fetch_all(&pool)
                .await
                .unwrap();
            let r = t.elapsed().as_micros();
            assert!(!rows.is_empty());
            let t = Instant::now();
            let rows = rc.fetch_all(&sql_text, &args).await.unwrap();
            let e = t.elapsed().as_micros();
            assert!(!rows.is_empty());
            if round >= 300 {
                raw.push(r);
            }
            let t = Instant::now();
            let mut q = sqlx::query(AssertSqlSafe(p.sql.clone()));
            for v in &p.values {
                q = match v {
                    Value::Int(i) => q.bind(*i),
                    Value::Str(s) => q.bind(s.clone()),
                    other => panic!("{other:?}"),
                };
            }
            let rows = q.fetch_all(&pool).await.unwrap();
            let s = t.elapsed().as_micros();
            assert!(!rows.is_empty());
            if round >= 300 {
                emu.push(e);
                prep.push(s);
            }
        }
        emu.sort_unstable();
        prep.sort_unstable();
        raw.sort_unstable();
        let mean = |v: &[u128]| v.iter().sum::<u128>() / v.len() as u128;
        eprintln!(
            "{name}: Connection (emulated) mean {} us p50 {} p99 {} | sqlx text protocol mean {} us p50 {} p99 {} | sqlx prepared mean {} us p50 {} p99 {}",
            mean(&emu),
            percentile(&emu, 50),
            percentile(&emu, 99),
            mean(&raw),
            percentile(&raw, 50),
            percentile(&raw, 99),
            mean(&prep),
            percentile(&prep, 50),
            percentile(&prep, 99)
        );
    }
    drop_l269(&c).await;
}
