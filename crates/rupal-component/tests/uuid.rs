//! Golden fixture tests for `uuid` (`Uuid::isValid()`, `Uuid\Php::generate()`).

// Helpers outside #[test] functions unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::Report;
use rupal_component::uuid;

#[test]
fn is_valid_matches_php() {
    let fixture = common::load("uuid");
    let mut report = Report::new("Uuid::isValid");
    for case in common::cases(&fixture, "isValid") {
        let input = case[0].as_str().unwrap();
        report.check(input, uuid::is_valid(input), case[1].as_bool().unwrap());
    }
    report.finish();
}

#[test]
fn generate_matches_php_for_the_same_random_bytes() {
    let fixture = common::load("uuid");
    let mut report = Report::new("Uuid\\Php::generate");
    for case in common::cases(&fixture, "generate") {
        let hex = case[0].as_str().unwrap();
        let mut bytes = [0u8; 16];
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap();
        }
        let got = uuid::from_random_bytes(bytes);
        report.check(hex, got.as_str(), case[1].as_str().unwrap());
    }
    report.finish();
}
