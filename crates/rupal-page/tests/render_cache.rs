//! The render cache in the page path: the
//! permissions hash of PHP and the `CachedStrategy`.

use std::collections::BTreeSet;
use std::sync::Arc;

use rupal_cache::{CacheBackend, CacheContextsManager, FixedCacheContext, MemoryBackend};
use rupal_kernel::ManualTime;
use rupal_page::PageContext;
use rupal_php_compat::{PhpArray, Value};
use rupal_render::placeholder::BigPipeRequest;
use rupal_render::{Element, RenderCache};

/// Golden: `drush php:eval '$p = ["access content", "search content",
/// "access comments"]; sort($p); echo hash("sha256", "pk" . "salt" .
/// serialize($p));'` on the reference site.
#[test]
fn permissions_hash_is_php() {
    let mut ctx = PageContext::default();
    ctx.config.private_key = "pk".into();
    ctx.config.hash_salt = "salt".into();
    ctx.account.permissions = ["access content", "search content", "access comments"]
        .into_iter()
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    assert_eq!(
        rupal_page::permissions_hash(&ctx),
        "543294eac4f59632f629a9934759760456c8726fde959e5588c7ea99882ca71a"
    );
    ctx.account.is_admin = true;
    assert_eq!(rupal_page::permissions_hash(&ctx), "is-admin");
}

fn cache() -> RenderCache {
    let time = Arc::new(ManualTime::new(1_000));
    let backend: Arc<dyn CacheBackend> = Arc::new(MemoryBackend::new(time.clone()));
    let mut contexts = CacheContextsManager::new();
    for id in ["languages", "theme", "user.permissions", "route"] {
        contexts.register(id, Arc::new(FixedCacheContext::new("x")));
    }
    RenderCache::new(backend, Arc::new(contexts), time)
}

fn lazy_block(id: &str) -> PhpArray {
    let mut keys = PhpArray::new();
    for k in ["entity_view", "block", id] {
        keys.push(Value::str(k));
    }
    let mut contexts = PhpArray::new();
    for c in ["languages:language_interface", "theme", "user.permissions"] {
        contexts.push(Value::str(c));
    }
    let mut cache = PhpArray::new();
    cache.insert("contexts", Value::Array(contexts));
    cache.insert("tags", Value::Array(PhpArray::new()));
    cache.insert("max-age", Value::Int(-1));
    cache.insert("keys", Value::Array(keys));
    let mut lb = PhpArray::new();
    lb.push(Value::str("Drupal\\block\\BlockViewBuilder::lazyBuilder"));
    let mut args = PhpArray::new();
    args.push(Value::str(id));
    lb.push(Value::Array(args));
    let mut el = PhpArray::new();
    el.insert("#cache", Value::Array(cache));
    el.insert("#lazy_builder", Value::Array(lb));
    el.insert("#create_placeholder", Value::Bool(true));
    el
}

/// A placeholder whose render array is in the render cache is replaced by
/// the cached array and not streamed; the others go to BigPipe (PHP: the
/// chain `CachedStrategy`, `BigPipeStrategy`).
#[tokio::test]
async fn cached_strategy_takes_render_cache_hits_before_big_pipe() {
    let cache = cache();
    // Store the rendered "help" block as the renderer does after a miss.
    let pre = Element::from_php(&lazy_block("help")).unwrap();
    let mut rendered = pre.clone();
    rendered.markup = Some(rupal_render::RenderString::markup("<div>help</div>"));
    cache
        .set(&mut rendered, &pre, &Default::default())
        .await
        .unwrap();

    let mut placeholders = PhpArray::new();
    placeholders.insert(
        "<drupal-render-placeholder help>",
        Value::Array(lazy_block("help")),
    );
    placeholders.insert(
        "<drupal-render-placeholder tabs>",
        Value::Array(lazy_block("tabs")),
    );
    let cached = rupal_page::big_pipe::cached_strategy(&cache, &mut placeholders)
        .await
        .unwrap();
    assert_eq!(cached.len(), 1);
    let help = placeholders
        .get("<drupal-render-placeholder help>")
        .and_then(Value::as_array)
        .unwrap();
    assert!(help.get("#lazy_builder").is_none());
    assert_eq!(
        rupal_render::markup::value_as_markup(help.get("#markup").unwrap()).unwrap_or_default(),
        "<div>help</div>"
    );

    let request = BigPipeRequest {
        has_session: true,
        method_cacheable: true,
        ..Default::default()
    };
    rupal_page::big_pipe::process_placeholders(&mut placeholders, &cached, request);
    let help = placeholders
        .get("<drupal-render-placeholder help>")
        .and_then(Value::as_array)
        .unwrap();
    assert!(help.get("#markup").is_some(), "a cache hit is not streamed");
    let tabs = placeholders
        .get("<drupal-render-placeholder tabs>")
        .and_then(Value::as_array)
        .unwrap();
    assert!(
        tabs.get("#lazy_builder").is_none(),
        "a miss goes to BigPipe"
    );
}
