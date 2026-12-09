//! Render cache golden fixtures (`fixtures/render_cache.json`): the same
//! cache IDs as PHP (keys + context keys, redirects for bubbled contexts),
//! the same stored data and tags, and a cache hit on the second render.
// Test helpers use unwrap.
#![allow(clippy::unwrap_used)]

mod common;

use common::{callbacks, contexts, fixture};
use rupal_cache::{CacheBackend, MemoryBackend, VariationCache};
use rupal_kernel::ManualTime;
use rupal_render::php_json::{array_from_json, array_to_json};
use rupal_render::{Element, RenderCache, Renderer};
use serde_json::{Value as Json, json};
use std::sync::Arc;

const NOW: i64 = 1_767_225_600;

fn item_json(item: Option<rupal_cache::CacheItem>, now: i64) -> Json {
    let Some(item) = item else { return Json::Null };
    if let Some(r) = item.data.get("__cache_redirect") {
        return json!({"redirect": r["contexts"]});
    }
    // PHP's expire is based on the server REQUEST_TIME of the fixture run:
    // compare the max-age part only.
    let expire = if item.expire == -1 {
        "-1".to_owned()
    } else {
        format!("+{}", item.expire - now)
    };
    json!({"data": item.data, "tags": item.tags, "expire": expire})
}

fn php_item(v: &Json, max_age: Option<i64>) -> Json {
    if v.is_null() || v.get("redirect").is_some() {
        return v.clone();
    }
    let expire = match max_age {
        Some(m) if v["expire"] != "-1" => format!("+{m}"),
        _ => "-1".to_owned(),
    };
    json!({"data": v["data"], "tags": v["tags"], "expire": expire})
}

#[tokio::test]
async fn render_cache_matches_php() {
    let fx = fixture("render_cache.json");
    let time = Arc::new(ManualTime::new(NOW));
    let backend: Arc<dyn CacheBackend> = Arc::new(MemoryBackend::new(time.clone()));
    let ctx = Arc::new(contexts());
    let vc = VariationCache::new(backend.clone(), ctx.clone(), time.clone());
    let renderer = Renderer::builder()
        .callbacks(callbacks())
        .contexts(ctx.clone())
        .theme(Arc::new(common::TestTheme))
        .render_cache(RenderCache::new(backend.clone(), ctx.clone(), time.clone()))
        .build();
    for case in fx["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let build = array_from_json(&case["input"]).unwrap();
        let mut first = Element::from_php(&build).unwrap();
        let out1 = renderer.render_in_isolation(&mut first).await.unwrap();
        assert_eq!(out1, case["output_first"].as_str().unwrap(), "{name}");

        let keyed = |e: &Element| -> Element {
            if e.cache_keys().is_some() {
                e.clone()
            } else {
                e.child("outer").unwrap().clone()
            }
        };
        let original = keyed(&Element::from_php(&build).unwrap());
        let keys = original.cache_keys().unwrap().to_vec();
        let mut initial_contexts = original
            .cache
            .as_ref()
            .and_then(|c| c.contexts.clone())
            .unwrap_or_default();
        for c in renderer.config().required_cache_contexts.clone() {
            if !initial_contexts.contains(&c) {
                initial_contexts.push(c);
            }
        }
        let initial_cid = vc.cache_id(&keys, &initial_contexts).unwrap();
        assert_eq!(initial_cid, case["initial_cid"].as_str().unwrap(), "{name}");
        let rendered = keyed(&first);
        let final_contexts = rendered.cache.as_ref().unwrap().contexts.clone().unwrap();
        let final_cid = vc.cache_id(&keys, &final_contexts).unwrap();
        assert_eq!(final_cid, case["final_cid"].as_str().unwrap(), "{name}");

        let max_age = original
            .cache
            .as_ref()
            .and_then(|c| c.max_age)
            .map(|m| m.to_php());
        for (cid, key) in [(&initial_cid, "initial_item"), (&final_cid, "final_item")] {
            let got = item_json(backend.get(cid, false).await.unwrap(), NOW);
            assert_eq!(got, php_item(&case[key], max_age), "{name}: {key}");
        }

        // Second render: other markup, same keys. A hit returns the first.
        let mut second = Element::from_php(&build).unwrap();
        let text = rupal_php_compat::Value::str("second");
        if second.cache_keys().is_some() {
            if second.markup.is_some() {
                second.set_prop("#markup", &text).unwrap();
            }
            if let Some(a) = second.child_mut("a") {
                a.set_prop("#markup", &text).unwrap();
            }
        } else if let Some(o) = second.child_mut("outer")
            && o.markup.is_some()
        {
            o.set_prop("#markup", &text).unwrap();
        }
        let out2 = renderer.render_in_isolation(&mut second).await.unwrap();
        assert_eq!(out2, case["output_second"].as_str().unwrap(), "{name}");
        assert_eq!(
            array_to_json(&second.cache.as_ref().unwrap().to_php()),
            case["cache_second"],
            "{name}: #cache of the second render"
        );
    }
}
