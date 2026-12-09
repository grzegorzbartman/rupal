//! Robustness: decode must return `Ok` or `Err` for any input, never panic or overflow the stack.
// Test helpers outside #[test] functions.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use rupal_yaml::{decode, encode};

/// xorshift64: a small deterministic random generator.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % (n as u64)).unwrap()
    }
}

const PIECES: &[&str] = &[
    " ", "  ", "\n", "\t", ":", ": ", "#", " #", "-", "- ", "?", "!", "!!", "&a", "*a", "|", ">",
    "|-", "|+", "|2", ">-", "%", "@", "`", "'", "\"", "\\", ",", "[", "]", "{", "}", "0", "1", ".",
    "e", "x", "<<", "---", "...", "!foo", "!!binary", "!!str", "\r", "é", "\u{feff}",
];

fn mutate(rng: &mut Rng, input: &[u8]) -> Vec<u8> {
    let mut v = input.to_vec();
    for _ in 0..=rng.below(4) {
        let pos = if v.is_empty() {
            0
        } else {
            rng.below(v.len() + 1)
        };
        match rng.below(3) {
            0 if pos < v.len() => {
                v.remove(pos);
            }
            1 => v.truncate(pos),
            _ => {
                let piece = PIECES[rng.below(PIECES.len())].as_bytes();
                v.splice(pos..pos, piece.iter().copied());
            }
        }
    }
    v
}

#[test]
fn mutated_documents_do_not_panic() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let docs: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(fixtures.join("docs.json")).unwrap())
            .unwrap();
    let mut seeds: Vec<Vec<u8>> = docs
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["yaml"].as_str().unwrap().as_bytes().to_vec())
        .collect();
    for name in [
        "system.site.yml",
        "views.view.content.yml",
        "core.extension.yml",
    ] {
        seeds.push(std::fs::read(fixtures.join("cex-mysql").join(name)).unwrap());
    }
    let mut rng = Rng(0x2026_1202);
    let mut decoded = 0;
    for round in 0..20_000 {
        let seed = &seeds[round % seeds.len()];
        let input = mutate(&mut rng, seed);
        // Only valid UTF-8 reaches the parser; keep the mutations UTF-8.
        let input = String::from_utf8_lossy(&input).into_owned().into_bytes();
        if let Ok(v) = decode(&input) {
            decoded += 1;
            // Whatever decodes must encode (decoded values never hold PHP objects other than tags).
            encode(&v).unwrap();
        }
    }
    eprintln!("robustness: {decoded}/20000 mutated documents decoded");
}

#[test]
fn deep_nesting_is_an_error() {
    for (open, close) in [("[", "]"), ("{a: ", "}")] {
        let doc = format!("a: {}1{}", open.repeat(100_000), close.repeat(100_000));
        assert!(decode(doc.as_bytes()).is_err());
    }
    let mut doc = String::new();
    for depth in 0..2000 {
        doc.push_str(&" ".repeat(depth));
        doc.push_str("a:\n");
    }
    assert!(decode(doc.as_bytes()).is_err());
}

#[test]
fn invalid_utf8_is_an_error() {
    assert!(decode(b"a: \xff").is_err());
}
