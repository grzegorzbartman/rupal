//! Golden fixture tests for `gettext` (`PoHeader`, `PoItem`,
//! `PoStreamReader`, `PoStreamWriter`, `PoMemoryWriter`).

// Helpers outside #[test] functions unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{Report, bytes, cases, load};
use rupal_component::gettext::{
    PluralFormulaError, PoHeader, PoItem, PoItemValues, PoStreamReader, PoValue, memory_data,
    parse_plural_forms, write_po,
};
use rupal_php_compat::ArrayKey;
use serde_json::{Value as J, json};

fn key(v: &J) -> ArrayKey {
    match v {
        J::Number(n) => ArrayKey::Int(n.as_i64().unwrap()),
        J::String(s) => ArrayKey::str(s),
        other => panic!("bad key {other}"),
    }
}

/// A PHP string from the fixture, lossy UTF-8 (as the Rust port stores it).
fn lossy(v: &J) -> String {
    String::from_utf8_lossy(&bytes(v)).into_owned()
}

fn po_value(v: &J) -> Option<PoValue> {
    match v {
        J::Null => None,
        J::Object(o) if o.contains_key("__a") => Some(PoValue::List(
            o["__a"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| (key(&p[0]), lossy(&p[1])))
                .collect(),
        )),
        other => Some(PoValue::Text(lossy(other))),
    }
}

fn po_item(v: &J) -> PoItem {
    PoItem {
        langcode: None,
        context: if v["context"].is_null() {
            String::new()
        } else {
            lossy(&v["context"])
        },
        source: po_value(&v["source"]),
        translation: po_value(&v["translation"]),
        plural: v["plural"].as_bool().unwrap_or(false),
        comment: if v["comment"].is_null() {
            None
        } else {
            Some(lossy(&v["comment"]))
        },
    }
}

#[test]
fn parse_plural_forms_matches_php() {
    let fixture = load("gettext");
    let mut report = Report::new("PoHeader::parsePluralForms");
    for case in cases(&fixture, "parsePluralForms") {
        let formula = case[0].as_str().unwrap();
        let want = &case[1];
        let got = match parse_plural_forms(formula) {
            Ok(None) => json!({"false": true}),
            Ok(Some(p)) => {
                let mut pairs: Vec<J> = p.plurals.iter().map(|(k, v)| json!([k, v])).collect();
                pairs.push(json!(["default", p.default]));
                json!({"ok": [p.nplurals, pairs]})
            }
            Err(PluralFormulaError::Unparsable) => json!({"error": "Exception"}),
            Err(PluralFormulaError::DivisionByZero) => json!({"error": "DivisionByZeroError"}),
            Err(PluralFormulaError::Type) => json!({"error": "TypeError"}),
            Err(PluralFormulaError::Endless) => json!({"hang": true}),
        };
        report.check(formula, got, want.clone());
    }
    report.finish();
}

#[test]
fn header_matches_php() {
    let fixture = load("gettext");
    let mut report = Report::new("PoHeader::setFromString/__toString");
    for case in cases(&fixture, "header") {
        let mut header = PoHeader::new(Some("fr".into()), "2026-12-02 04:00+0000");
        header.set_from_string(case[0].as_str().unwrap());
        header.language_name = case[1].as_str().map(str::to_owned);
        header.project_name = case[2].as_str().map(str::to_owned);
        header.authors = case[3]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap().to_owned())
            .collect();
        report.check(
            &case[0],
            (header.plural_forms.clone(), header.to_string()),
            (
                case[4].as_str().unwrap().to_owned(),
                case[5].as_str().unwrap().to_owned(),
            ),
        );
    }
    report.finish();
}

#[test]
fn item_format_matches_php() {
    let fixture = load("gettext");
    let mut report = Report::new("PoItem::__toString (provider)");
    for case in cases(&fixture, "item") {
        let item = po_item(&case[0]);
        report.check(
            &case[0],
            item.format().unwrap(),
            case[1].as_str().unwrap().to_owned(),
        );
    }
    report.finish();
}

#[test]
fn item_set_from_array_matches_php() {
    let fixture = load("gettext");
    let mut report = Report::new("PoItem::setFromArray + __toString");
    for case in cases(&fixture, "setFromArray") {
        let v = &case[0];
        let get = |k: &str| v.get(k).map(lossy);
        let mut item = PoItem::default();
        item.set_from_array(PoItemValues {
            context: get("context"),
            source: get("source"),
            translation: get("translation"),
            comment: get("comment"),
        });
        let want_item = po_item(&case[1]);
        let got_out = item.format().map_err(|_| ());
        let want_out = match case[2].get("__error") {
            Some(_) => Err(()),
            None => Ok(lossy(&case[2])),
        };
        report.check(v, (item, got_out), (want_item, want_out));
    }
    report.finish();
}

#[test]
fn stream_reader_matches_php() {
    let fixture = load("gettext");
    let mut report = Report::new("PoStreamReader");
    for case in cases(&fixture, "reader") {
        let name = case[0].as_str().unwrap();
        let content = bytes(&case[1]);
        let want = &case[2];
        let got = match PoStreamReader::open(content, Some("xx".into())) {
            Err(_) => json!({"exception": "TypeError"}),
            Ok(mut reader) => {
                let mut items = Vec::new();
                let mut seeks = Vec::new();
                let mut failed = false;
                loop {
                    match reader.read_item() {
                        Ok(Some(item)) => {
                            items.push(item);
                            seeks.push(reader.seek());
                        }
                        Ok(None) => break,
                        Err(_) => {
                            failed = true;
                            break;
                        }
                    }
                }
                if failed {
                    json!({"exception": "TypeError"})
                } else {
                    json!({
                        "header_plural_forms": reader.header().map(|h| h.plural_forms.clone()),
                        "items": items.iter().map(|i| format!("{i:?}")).collect::<Vec<_>>(),
                        "seeks": seeks,
                        "errors": reader.errors().iter().map(|e| e.message("URI")).collect::<Vec<_>>(),
                        "exception": null,
                    })
                }
            }
        };
        let want = if want["exception"].is_null() {
            let items: Vec<String> = want["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| {
                    let mut item = po_item(i);
                    item.langcode = Some("xx".into());
                    format!("{item:?}")
                })
                .collect();
            json!({
                "header_plural_forms": want["header_plural_forms"],
                "items": items,
                "seeks": want["seeks"],
                "errors": want["errors"],
                "exception": null,
            })
        } else {
            json!({"exception": want["exception"]})
        };
        if got == want {
            report.check(name, true, true);
            continue;
        }
        // Show the first part that differs.
        let mut detail = format!(
            "{name}: exception {} / {}",
            got["exception"], want["exception"]
        );
        for field in ["header_plural_forms", "seeks", "errors", "items"] {
            if got[field] != want[field] {
                let (g, w) = (got[field].as_array(), want[field].as_array());
                if let (Some(g), Some(w)) = (g, w) {
                    let i = (0..g.len().max(w.len()))
                        .find(|&i| g.get(i) != w.get(i))
                        .unwrap_or(0);
                    detail = format!(
                        "{name}: {field}[{i}] (len {} / {})\n      got  {:?}\n      want {:?}",
                        g.len(),
                        w.len(),
                        g.get(i),
                        w.get(i)
                    );
                } else {
                    detail = format!("{name}: {field} {} / {}", got[field], want[field]);
                }
                break;
            }
        }
        report.check(detail, false, true);
    }
    report.finish();
}

#[test]
fn stream_and_memory_writer_match_php() {
    let fixture = load("gettext");
    let mut report = Report::new("PoStreamWriter/PoMemoryWriter");
    for case in cases(&fixture, "writer") {
        let name = case[0].as_str().unwrap();
        let content = fixture["reader"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r[0] == case[0])
            .map(|r| bytes(&r[1]))
            .unwrap();
        let mut reader = PoStreamReader::open(content, None).unwrap();
        let mut header = reader
            .header()
            .cloned()
            .unwrap_or_else(|| PoHeader::new(None, ""));
        header.po_date = "2026-12-02 04:00+0000".into();
        header.language_name = Some("Testish".into());
        header.project_name = Some("Drupal".into());
        let mut items = Vec::new();
        while let Some(item) = reader.read_item().unwrap() {
            items.push(item);
        }
        let out = write_po(&header, &items).unwrap();
        let data: Vec<J> = memory_data(&items)
            .into_iter()
            .map(|(ctx, strings)| {
                let pairs: Vec<J> = strings
                    .into_iter()
                    .map(|(s, t)| {
                        let t = match t {
                            PoValue::Text(t) => t,
                            PoValue::List(_) => "Array".into(),
                        };
                        json!([s, t])
                    })
                    .collect();
                json!([ctx, pairs])
            })
            .collect();
        let want_data: Vec<J> = case[2]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                let pairs: Vec<J> = c[1]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| json!([lossy(&p[0]), lossy(&p[1])]))
                    .collect();
                json!([lossy(&c[0]), pairs])
            })
            .collect();
        report.check(name, (out, data), (lossy(&case[1]), want_data));
    }
    report.finish();
}
