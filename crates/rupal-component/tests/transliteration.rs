//! Golden fixture tests for `transliteration` (`PhpTransliteration`).

// Helpers outside #[test] functions unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Report, bytes, cases, load};
use rupal_component::transliteration::{remove_diacritics, transliterate, transliterate_bytes};

#[test]
fn transliterate_matches_php() {
    let fixture = load("transliteration");
    let mut report = Report::new("PhpTransliteration::transliterate");
    for case in cases(&fixture, "transliterate") {
        let input = bytes(&case[0]);
        let lang = case[1].as_str().unwrap();
        let unknown = case[2].as_str().unwrap();
        let max = case[3].as_u64().map(|m| m as usize);
        let got = transliterate_bytes(&input, lang, unknown, max);
        report.check(
            (&case[0], lang, unknown, max),
            got.as_str(),
            case[4].as_str().unwrap(),
        );
    }
    report.finish();
}

#[test]
fn transliterate_every_code_point_matches_php() {
    let fixture = load("transliteration");
    let mut report = Report::new("PhpTransliteration::transliterate (code point sweep)");
    for case in cases(&fixture, "sweep") {
        let lang = case[0].as_str().unwrap();
        let start = case[1].as_u64().unwrap() as u32;
        let want = case[2].as_array().unwrap();
        let chars = (start..).filter_map(char::from_u32).take(want.len());
        for (c, w) in chars.zip(want) {
            let got = transliterate(&c.to_string(), lang, "?", None);
            report.check(
                (lang, format!("U+{:04X}", u32::from(c))),
                got.as_str(),
                w.as_str().unwrap(),
            );
        }
    }
    report.finish();
}

#[test]
fn remove_diacritics_matches_php() {
    let fixture = load("transliteration");
    let mut report = Report::new("PhpTransliteration::removeDiacritics");
    for case in cases(&fixture, "removeDiacritics") {
        let input = case[0].as_str().unwrap();
        report.check(
            input,
            remove_diacritics(input).as_str(),
            case[1].as_str().unwrap(),
        );
    }
    report.finish();
}
