//! `PagerManager` + `preprocessPager()` items against PHP
//! (`tests/fixtures/pager.php`: 12 cases, read-only on the reference site).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_page::pager::{PagerManager, pager_items};
use rupal_php_compat::PhpArray;
use serde_json::Value as Json;

fn href(query: &PhpArray) -> String {
    format!("?{}", rupal_component::url_helper::build_query(query))
}

#[test]
fn pager_matches_php() {
    let raw = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pager.json"),
    )
    .unwrap();
    let cases: Vec<Json> = serde_json::from_str(&raw).unwrap();
    assert_eq!(cases.len(), 12);
    for c in &cases {
        let query: Vec<(String, String)> = c["query"]
            .as_str()
            .unwrap()
            .split('&')
            .filter(|p| !p.is_empty())
            .map(|p| {
                let (k, v) = p.split_once('=').unwrap();
                (k.to_owned(), v.to_owned())
            })
            .collect();
        let m = PagerManager::new(query);
        let total = c["total"].as_u64().unwrap();
        let limit = c["limit"].as_u64().unwrap();
        let element = usize::try_from(c["element"].as_u64().unwrap()).unwrap();
        if element == 1 {
            m.create_pager(total, limit, 0);
        }
        let pager = m.create_pager(total, limit, element);
        assert_eq!(
            pager.current_page,
            c["current_page"].as_u64().unwrap(),
            "{c}"
        );
        assert_eq!(pager.total_pages, c["total_pages"].as_u64().unwrap(), "{c}");
        let items = pager_items(
            &m,
            element,
            &PhpArray::new(),
            c["quantity"].as_u64().unwrap(),
        );
        let php = &c["items"];
        let Some(items) = items else {
            assert!(php.as_object().is_none_or(serde_json::Map::is_empty), "{c}");
            continue;
        };
        let mut got = serde_json::Map::new();
        if let Some((f, p)) = &items.first_previous {
            got.insert("first".into(), serde_json::json!({"href": href(f)}));
            got.insert("previous".into(), serde_json::json!({"href": href(p)}));
        }
        let mut pages = serde_json::Map::new();
        for (n, l) in &items.pages {
            let attrs = if l.current {
                " aria-current=\"page\""
            } else {
                ""
            };
            pages.insert(
                n.to_string(),
                serde_json::json!({"href": href(&l.query), "attributes": attrs}),
            );
        }
        got.insert("pages".into(), Json::Object(pages));
        if let Some((n, l)) = &items.next_last {
            got.insert("next".into(), serde_json::json!({"href": href(n)}));
            got.insert("last".into(), serde_json::json!({"href": href(l)}));
        }
        assert_eq!(&Json::Object(got), php, "{c}");
        assert_eq!(items.current, c["current"].as_u64(), "{c}");
        assert_eq!(
            items.ellipsis_next,
            c["ellipses"]["next"] == Json::Bool(true),
            "{c}"
        );
        assert_eq!(
            items.ellipsis_previous,
            c["ellipses"]["previous"] == Json::Bool(true),
            "{c}"
        );
    }
}
