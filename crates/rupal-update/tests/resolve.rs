//! `update_resolve_dependencies()` parity: the order, `allowed`,
//! `missing_dependencies` and dependency map equal PHP's
//! (`tests/fixtures/resolve.php` → `resolve.json`), with
//! `hook_update_dependencies()`, a system update that depends on a non-system
//! update, and a missing update. Plus the other list rules (offline).

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use indexmap::IndexMap;
use rupal_update::list::{
    SiteExtensions, pending_post_updates, update_get_update_list, update_resolve_dependencies,
};
use rupal_update::requirements::{RequirementsInput, Severity, system_update_requirements};
use rupal_update::{
    Body, HookUpdateN, PostUpdate, Registry, RemovedPostUpdates, UpdateDependencies,
    UpdateLastRemoved,
};

fn leak<T>(v: T) -> &'static T {
    Box::leak(Box::new(v))
}

fn update(module: &'static str, number: i64) -> &'static HookUpdateN {
    leak(HookUpdateN {
        module,
        number,
        description: "Test.",
        body: Body::NotImplemented,
    })
}

fn installed() -> IndexMap<String, i64> {
    // system.schema of the upd-php scratch site, name order.
    [
        ("block", 8003),
        ("dblog", 10101),
        ("dynamic_page_cache", 8000),
        ("field", 8500),
        ("filter", 8000),
        ("minimal", 8000),
        ("mysql", 8000),
        ("node", 8700),
        ("page_cache", 8000),
        ("path_alias", 8000),
        ("system", 12002),
        ("text", 11001),
        ("update", 8001),
        ("user", 10000),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect()
}

#[test]
fn resolve_matches_php() {
    let updates = [
        update("dblog", 10200),
        update("dblog", 10201),
        update("page_cache", 8001),
        update("page_cache", 8002),
        update("dynamic_page_cache", 8001),
        update("dynamic_page_cache", 8002),
        update("system", 12003),
        update("system", 12004),
    ];
    let deps = leak(UpdateDependencies {
        declared_by: "dblog",
        dependencies: &[
            ("dblog", 10201, "page_cache", 8002),
            ("system", 12004, "dynamic_page_cache", 8001),
            ("page_cache", 8001, "update", 8005),
        ],
    });
    let registry = Registry::from_parts(updates, [], [], [], [deps]).unwrap();
    let installed = installed();
    let modules: Vec<String> = installed.keys().cloned().collect();
    let start: IndexMap<String, i64> = [
        ("system", 12003),
        ("dblog", 10200),
        ("page_cache", 8001),
        ("dynamic_page_cache", 8001),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    let resolved = update_resolve_dependencies(&registry, &modules, &installed, &start);
    let got: Vec<serde_json::Value> = resolved
        .iter()
        .map(|r| {
            serde_json::json!({
                "function": r.function,
                "allowed": r.allowed,
                "missing_dependencies": r.missing_dependencies,
                "depends_on": r.depends_on,
            })
        })
        .collect();
    let golden: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/resolve.json")).unwrap();
    assert_eq!(serde_json::Value::Array(got), golden);
}

#[test]
fn update_list_system_first_and_warnings() {
    let registry = Registry::from_parts(
        [
            update("text", 11001),
            update("system", 12000),
            update("node", 8000),
        ],
        [],
        [],
        [],
        [],
    )
    .unwrap();
    let mut installed = installed();
    installed.insert("text".into(), 11000);
    installed.insert("system".into(), 11999);
    installed.insert("node".into(), 7000);
    installed.insert("gone".into(), 8000);
    let site = SiteExtensions {
        modules: installed.keys().filter(|m| *m != "gone").cloned().collect(),
        themes: vec!["stark".into()],
        known: installed.keys().filter(|m| *m != "gone").cloned().collect(),
    };
    let mut notices = Vec::new();
    let list = update_get_update_list(&registry, &installed, &site, &mut notices);
    let keys: Vec<&str> = list.keys().map(String::as_str).collect();
    assert_eq!(keys, ["system", "node", "text"]);
    assert_eq!(list["system"].start, Some(12000));
    assert_eq!(list["system"].pending[&12000], "12000 - Test.");
    assert!(
        list["node"]
            .warning
            .as_deref()
            .unwrap()
            .contains("Its schema version is 7000")
    );
    assert_eq!(notices.len(), 1);
    assert!(notices[0].message.contains("is missing from your site"));
}

#[test]
fn removed_post_update_that_still_exists_fails() {
    let p = leak(PostUpdate {
        extension: "block",
        name: "x",
        description: "X.",
        body: Body::NotImplemented,
    });
    let removed = leak(RemovedPostUpdates {
        extension: "block",
        removed: &[("block_post_update_x", "9.0.0")],
    });
    let registry = Registry::from_parts([], [p], [removed], [], []).unwrap();
    let site = SiteExtensions {
        modules: vec!["block".into()],
        themes: vec![],
        known: Default::default(),
    };
    let err = pending_post_updates(&registry, &site, &[]).unwrap_err();
    assert!(err.to_string().contains("block_post_update_x"));
}

#[test]
fn last_removed_and_missing_post_updates_are_errors() {
    let removed = leak(RemovedPostUpdates {
        extension: "block",
        removed: &[
            ("block_post_update_a", "9.0.0"),
            ("block_post_update_b", "10.0.0"),
        ],
    });
    let last = leak(UpdateLastRemoved {
        module: "node",
        number: 8700,
    });
    let registry = Registry::from_parts([], [], [removed], [last], []).unwrap();
    let modules = vec!["block".to_owned(), "node".to_owned()];
    let names = IndexMap::new();
    let inst = installed();
    let eq = IndexMap::new();
    // node at 8700: fine; block misses both removed post updates.
    let input = RequirementsInput {
        registry: &registry,
        modules: &modules,
        module_names: &names,
        installed: &inst,
        existing_post_updates: &[],
        equivalent_updates: &eq,
    };
    let r = system_update_requirements(&input);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].0, "block_post_update_removed");
    assert_eq!(r[0].1.severity, Some(Severity::Error));
    assert!(
        r[0].1
            .description
            .as_deref()
            .unwrap()
            .contains("all of the following: 9.0.0, 10.0.0")
    );
    // node below its last removed update: only that error.
    let mut inst2 = inst.clone();
    inst2.insert("node".into(), 8600);
    let input = RequirementsInput {
        installed: &inst2,
        ..input
    };
    let r = system_update_requirements(&input);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].0, "node_update_last_removed");
    assert!(
        r[0].1
            .description
            .as_deref()
            .unwrap()
            .contains("last removed version: 8700, installed version: 8600")
    );
}

#[test]
fn duplicate_registration_fails() {
    let a = update("dblog", 10200);
    let b = update("dblog", 10200);
    assert!(Registry::from_parts([a, b], [], [], [], []).is_err());
}
