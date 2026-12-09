//! Security review 2026-12 (follow-up), finding S-12: a "billion laughs"
//! document (each anchor referenced several times by the next one) must not
//! expand into an exponential tree. The single configuration import
//! (`ConfigSingleImportForm`) and "Import all" decode YAML that a user
//! pasted or uploaded; one `rupal serve` process serves every request, so
//! an exponential decode is a denial of service for the whole server.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

fn bomb(levels: usize, fan_out: usize) -> String {
    let mut y = String::from("a0: &a0 [lol]\n");
    for i in 1..=levels {
        let refs: Vec<String> = (0..fan_out).map(|_| format!("*a{}", i - 1)).collect();
        y.push_str(&format!("a{i}: &a{i} [{}]\n", refs.join(", ")));
    }
    y
}

fn block_bomb(levels: usize, fan_out: usize) -> String {
    let mut y = String::from("a0: &a0\n  - lol\n");
    for i in 1..=levels {
        y.push_str(&format!("a{i}: &a{i}\n"));
        for _ in 0..fan_out {
            y.push_str(&format!("  - *a{}\n", i - 1));
        }
    }
    y
}

#[test]
fn flow_alias_bomb_is_refused() {
    let started = std::time::Instant::now();
    let r = rupal_yaml::decode(bomb(12, 10).as_bytes());
    assert!(r.is_err(), "a 10^12 node alias expansion was decoded");
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
}

#[test]
fn block_alias_bomb_is_refused() {
    let started = std::time::Instant::now();
    let r = rupal_yaml::decode(block_bomb(12, 10).as_bytes());
    assert!(r.is_err(), "a 10^12 node alias expansion was decoded");
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
}

/// Each anchor one level deeper than the last: the nesting limit of the
/// document (128) does not see it, and a recursive consumer (encode, the
/// schema cast) overflows the stack, which aborts the process.
#[test]
fn alias_chain_deeper_than_the_nesting_limit_is_refused() {
    let mut y = String::from("a0: &a0 [x]\n");
    for i in 1..=300 {
        y.push_str(&format!("a{i}: &a{i} [*a{}]\n", i - 1));
    }
    let r = rupal_yaml::decode(y.as_bytes());
    assert!(r.is_err(), "a 300 levels deep value was decoded");
}

#[test]
fn merge_key_bomb_is_refused() {
    let mut y = String::from("a0: &a0 {k0: [lol, lol, lol, lol, lol, lol, lol, lol]}\n");
    for i in 1..=12 {
        y.push_str(&format!("a{i}: &a{i}\n"));
        for j in 0..10 {
            y.push_str(&format!("  k{j}: *a{}\n", i - 1));
        }
    }
    y.push_str("b:\n  <<: *a12\n");
    assert!(rupal_yaml::decode(y.as_bytes()).is_err());
}

#[test]
fn ordinary_aliases_still_work() {
    let v = rupal_yaml::decode(b"base: &b {x: 1}\nother: *b\nlist: [*b, *b]\n").unwrap();
    let a = v.as_array().unwrap();
    assert_eq!(a.get("other"), a.get("base"));
    // A small fan-out stays far below the limit.
    rupal_yaml::decode(bomb(4, 10).as_bytes()).unwrap();
}
