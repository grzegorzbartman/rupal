//! The template bridge under load: many
//! concurrent renders of a deeply nested page use at most one template
//! thread per concurrent top-level render (or the configured limit), never
//! one per nesting level, and never deadlock.
//!
//! This file is its own test binary: the template thread counters are
//! process-wide.
// The legacy Drupal-theme path: Twig templates of the Drupal source.
#![cfg(feature = "drupal-themes")]
// Test helpers outside #[test] functions are not covered by clippy.toml allow-*-in-tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use rupal_php_compat::{PhpArray, Value};
use rupal_render::{CallbackRegistry, Element, ElementInfoManager, Renderer};
use rupal_theme::{
    ActiveTheme, TwigThemeManager, reset_template_thread_max, set_template_thread_limit,
    template_thread_stats,
};

/// Template nesting depth of the page: each level is an `item_list` whose
/// template prints the next level (a render array) through the bridge.
const DEPTH: usize = 10;
/// Concurrent top-level renders.
const CONCURRENT: usize = 64;

fn renderer() -> Renderer {
    let data = common::load("registry.json");
    let mut extension_paths = HashMap::new();
    for m in data["modules"].as_array().unwrap() {
        extension_paths.insert(
            m["module"].as_str().unwrap().to_owned(),
            m["path"].as_str().unwrap().to_owned(),
        );
    }
    for (name, t) in data["themes"].as_object().unwrap() {
        extension_paths.insert(name.clone(), t["path"].as_str().unwrap().to_owned());
    }
    let module_list: Vec<String> = data["module_list"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m.as_str().unwrap().to_owned())
        .collect();
    let theme = TwigThemeManager::new(
        ActiveTheme {
            name: "stark".to_owned(),
            path: data["themes"]["stark"]["path"].as_str().unwrap().to_owned(),
            regions: Vec::new(),
        },
        common::build_registry("stark"),
        extension_paths,
        module_list,
    )
    .with_drupal_templates(common::fixtures().join("drupal"));
    let mut callbacks = CallbackRegistry::with_core();
    // A lazy builder that never finishes in time: its render is dropped
    // while the template thread waits inside nested templates.
    callbacks.lazy_builder(SLOW, |_| {
        Box::pin(async {
            tokio::time::sleep(Duration::from_secs(3600)).await;
            Ok(Element::markup("late".to_owned()))
        })
    });
    Renderer::builder()
        .element_info(ElementInfoManager::with_core())
        .callbacks(callbacks)
        .theme(Arc::new(theme))
        .build()
}

const SLOW: &str = "tbridge_test_slow";

/// `item_list` inside `item_list` ... `depth` times, two items per level.
fn nested(depth: usize) -> PhpArray {
    nested_with_leaf(depth, false)
}

fn nested_with_leaf(depth: usize, slow: bool) -> PhpArray {
    let mut a = PhpArray::new();
    if depth == 0 {
        if slow {
            let mut builder = PhpArray::new();
            builder.push(Value::str(SLOW));
            builder.push(Value::Array(PhpArray::new()));
            a.insert("#lazy_builder", Value::Array(builder));
            a.insert("#create_placeholder", Value::Bool(false));
        } else {
            a.insert("#markup", Value::str("leaf"));
        }
        return a;
    }
    let mut sibling = PhpArray::new();
    sibling.insert("#markup", Value::str(&format!("level {depth}")));
    let mut items = PhpArray::new();
    items.push(Value::Array(nested_with_leaf(depth - 1, slow)));
    items.push(Value::Array(sibling));
    a.insert("#theme", Value::str("item_list"));
    a.insert("#items", Value::Array(items));
    a
}

async fn render(renderer: &Renderer) -> String {
    let mut el = Element::from_php(&nested(DEPTH)).unwrap();
    renderer.render_in_isolation(&mut el).await.unwrap()
}

/// Threads of this process (`/proc/self/task`), sampled until `stop`.
fn sample_threads(stop: Arc<AtomicBool>, max: Arc<AtomicUsize>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            if let Ok(dir) = std::fs::read_dir("/proc/self/task") {
                max.fetch_max(dir.count(), Ordering::Relaxed);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    })
}

fn threads_now() -> usize {
    std::fs::read_dir("/proc/self/task")
        .map(|d| d.count())
        .unwrap_or(0)
}

/// Renders the page `CONCURRENT` times at once; returns the outputs and the
/// highest number of process threads seen.
async fn run_concurrent(renderer: Arc<Renderer>) -> (Vec<String>, usize) {
    let stop = Arc::new(AtomicBool::new(false));
    let max = Arc::new(AtomicUsize::new(0));
    let sampler = sample_threads(stop.clone(), max.clone());
    let tasks: Vec<_> = (0..CONCURRENT)
        .map(|_| {
            let r = renderer.clone();
            tokio::spawn(async move { render(&r).await })
        })
        .collect();
    let all = async {
        let mut out = Vec::new();
        for t in tasks {
            out.push(t.await.unwrap());
        }
        out
    };
    let outputs = tokio::time::timeout(Duration::from_secs(120), all)
        .await
        .expect("deadlock: the concurrent renders did not finish");
    stop.store(true, Ordering::Relaxed);
    sampler.join().unwrap();
    (outputs, max.load(Ordering::Relaxed))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nested_concurrent_renders_use_one_thread_per_render() {
    let renderer = Arc::new(renderer());
    // One render alone: the reference output.
    let expected = render(&renderer).await;
    assert_eq!(expected.matches("<ul>").count(), DEPTH, "{expected}");
    assert!(expected.contains("leaf"));

    // With a limit of 4 threads: 64 renders queue for 4 threads, and the
    // nested templates of each render need no other thread (no deadlock).
    set_template_thread_limit(Some(4));
    reset_template_thread_max();
    let (outputs, _) = run_concurrent(renderer.clone()).await;
    assert!(outputs.iter().all(|o| *o == expected));
    let stats = template_thread_stats();
    assert!(stats.max_live <= 4, "{stats:?}");

    // Without a limit: at most one template thread per concurrent top-level
    // render, not one per nesting level (that would be CONCURRENT * DEPTH).
    set_template_thread_limit(None);
    reset_template_thread_max();
    let baseline = threads_now();
    let (outputs, max_threads) = run_concurrent(renderer.clone()).await;
    assert!(outputs.iter().all(|o| *o == expected));
    let stats = template_thread_stats();
    assert!(stats.max_live <= CONCURRENT, "{stats:?}");
    assert!(
        max_threads <= baseline + CONCURRENT,
        "process threads: {max_threads} (baseline {baseline}, {CONCURRENT} renders of depth {DEPTH})"
    );
    println!("limit 4 then none: {stats:?}, process threads {max_threads} (baseline {baseline})");

    // A render dropped while its template thread waits at depth DEPTH (a
    // closed connection): the thread unwinds its templates and is free
    // again. With a limit of 1, the next render would wait forever for a
    // thread that is stuck.
    set_template_thread_limit(Some(1));
    let mut slow = Element::from_php(&nested_with_leaf(DEPTH, true)).unwrap();
    let dropped = tokio::time::timeout(
        Duration::from_millis(300),
        renderer.render_in_isolation(&mut slow),
    )
    .await;
    assert!(dropped.is_err(), "the slow render finished: {dropped:?}");
    let again = tokio::time::timeout(Duration::from_secs(30), render(&renderer))
        .await
        .expect("the template thread of the dropped render is stuck");
    assert_eq!(again, expected);
}
