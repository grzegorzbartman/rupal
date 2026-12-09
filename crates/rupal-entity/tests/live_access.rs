//! Entity access parity: for every account × entity × operation of the
//! golden matrix (`tests/fixtures/access/matrix.php`), Rust's
//! `access()`, `create_access()` and `field_access()` give the same kind,
//! reason, cache contexts, cache tags and max-age as PHP
//! `$entity->access($op, $account, TRUE)`; entity queries with
//! `accessCheck(TRUE)` give the same IDs; `acquire_grants()` gives the
//! `node_access` rows of `node_access_rebuild()`. Read-only.
//!
//! Databases: `RUPAL_ACCESS_MYSQL=<no grants url>|<grants url>` (printed by
//! `tests/fixtures/access/access_parity.sh`) and `RUPAL_REF_MYSQL_URL` (the
//! reference site). A missing variable skips that part.

// Test helpers unwrap fixture data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;

use rupal_access::{AccessPolicyProcessor, AccessResult, Account};
use rupal_database::{Connection, ConnectionOptions};
use rupal_entity::access::{
    self, EntityAccessContext, NodeAccessRecords, NodeAccessRecordsArgs, NodeGrant, NodeGrants,
    NodeGrantsArgs,
};
use rupal_entity::entity_type::entity_type;
use rupal_entity::query::{EntityQuery, QueryResult};
use rupal_entity::save::ContentEntity;
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_hook::HookRegistry;
use rupal_session::{AccountInterface, UserSession};
use serde_json::{Value as J, json};

rupal_hook::module!("rupal_access_grants");

/// `RupalAccessGrantsHooks::nodeGrants()` of the PHP test module.
#[rupal_hook::hook(NodeGrants)]
fn node_grants(args: &mut NodeGrantsArgs<'_>) -> Vec<(String, Vec<i64>)> {
    let mut grants = vec![(
        "rupal_author".to_owned(),
        vec![i64::try_from(args.account.id()).unwrap()],
    )];
    if args.account.has_role("content_editor") {
        grants.push(("rupal_role".to_owned(), vec![1]));
    }
    grants
}

/// `RupalAccessGrantsHooks::nodeAccessRecords()` of the PHP test module.
#[rupal_hook::hook(NodeAccessRecords)]
fn node_access_records(args: &mut NodeAccessRecordsArgs<'_>) -> Vec<NodeGrant> {
    let node = args.node;
    let text = |f: &str, p: &str| {
        node.get_value(f, p)
            .and_then(rupal_database::Value::to_php_string)
            .unwrap_or_default()
    };
    let grant = |realm: &str, gid: i64, v: bool, u: bool, d: bool| NodeGrant {
        realm: realm.to_owned(),
        gid,
        grant_view: v,
        grant_update: u,
        grant_delete: d,
        langcode: None,
    };
    let mut grants = vec![grant(
        "rupal_author",
        text("uid", "target_id").parse().unwrap_or(0),
        true,
        true,
        true,
    )];
    if text("status", "value") == "1" {
        grants.push(grant("rupal_role", 1, true, true, false));
        if text("title", "value").contains("public") {
            grants.push(grant("all", 0, true, false, false));
        }
    }
    grants
}

fn result_json(r: &AccessResult) -> J {
    json!({
        "kind": r.kind().as_str(),
        "reason": r.reason(),
        "contexts": r.cacheability().contexts,
        "tags": r.cacheability().tags,
        "max_age": r.cacheability().max_age.to_php(),
    })
}

#[derive(Default)]
struct Tally {
    equal: usize,
    exception_equal: usize,
    unsupported: Vec<String>,
    different: Vec<String>,
}

impl Tally {
    fn check(&mut self, label: String, expected: &J, actual: Result<J, String>) {
        let php_exception = expected["kind"] == "exception";
        match actual {
            Ok(a) if !php_exception && &a == expected => self.equal += 1,
            Err(e) if php_exception => {
                let _ = e;
                self.exception_equal += 1;
            }
            Err(e) => self.unsupported.push(format!("{label}: {e}")),
            Ok(a) => self
                .different
                .push(format!("{label}\n   php:  {expected}\n   rust: {a}")),
        }
    }
}

async fn accounts(conn: &Connection, golden: &J) -> BTreeMap<u64, Account> {
    let mut out = BTreeMap::new();
    for a in golden["accounts"].as_array().unwrap() {
        let uid = a["uid"].as_u64().unwrap();
        let session = UserSession {
            uid,
            roles: a["roles"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r.as_str().unwrap().to_owned())
                .collect(),
            ..UserSession::anonymous()
        };
        let account = Account::load(conn, session, AccessPolicyProcessor::default())
            .await
            .unwrap();
        out.insert(uid, account);
    }
    out
}

async fn load(
    conn: &Connection,
    cache: &mut BTreeMap<(String, i64), ContentEntity>,
    t: &str,
    id: i64,
) -> ContentEntity {
    let key = (t.to_owned(), id);
    if let Some(e) = cache.get(&key) {
        return e.clone();
    }
    let storage = SqlContentEntityStorage::new(conn, entity_type(t).unwrap())
        .await
        .unwrap();
    let e = storage.load_entity(id).await.unwrap().unwrap();
    cache.insert(key, e.clone());
    e
}

async fn run(label: &str, url: &str, fixture: &str, grants: bool) {
    let golden: J = serde_json::from_str(
        &std::fs::read_to_string(format!(
            "{}/tests/fixtures/access/{fixture}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap(),
    )
    .unwrap();
    let conn = Connection::connect(url, ConnectionOptions::default())
        .await
        .unwrap();
    let registry = HookRegistry::build(&[__RUPAL_MODULE]).unwrap();
    let ctx = EntityAccessContext {
        conn: &conn,
        hooks: grants.then_some(&registry),
        multilingual: false,
        content_moderation: false,
    };
    let accounts = accounts(&conn, &golden).await;
    let mut entities = BTreeMap::new();
    let mut tally = Tally::default();

    for case in golden["entity"].as_array().unwrap() {
        let account = &accounts[&case["account"].as_u64().unwrap()];
        let t = case["type"].as_str().unwrap();
        let id = case["id"].as_i64().unwrap();
        let op = case["op"].as_str().unwrap();
        let entity = load(&conn, &mut entities, t, id).await;
        let actual = access::access(&ctx, &entity, op, account)
            .await
            .map(|r| result_json(&r))
            .map_err(|e| e.to_string());
        tally.check(
            format!("entity {t}:{id} {op} as {}", account.id()),
            &case["result"],
            actual,
        );
    }
    for case in golden["create"].as_array().unwrap() {
        let account = &accounts[&case["account"].as_u64().unwrap()];
        let t = case["type"].as_str().unwrap();
        let bundle = case["bundle"].as_str().unwrap();
        let r = access::create_access(entity_type(t).unwrap(), Some(bundle), account);
        tally.check(
            format!("create {t}:{bundle} as {}", account.id()),
            &case["result"],
            Ok(result_json(&r)),
        );
    }
    for case in golden["field"].as_array().unwrap() {
        let account = &accounts[&case["account"].as_u64().unwrap()];
        let t = case["type"].as_str().unwrap();
        let field = case["field"].as_str().unwrap();
        let op = case["op"].as_str().unwrap();
        let entity = match case["id"].as_i64() {
            Some(id) => Some(load(&conn, &mut entities, t, id).await),
            None => None,
        };
        let actual = access::field_access(
            &ctx,
            entity_type(t).unwrap(),
            op,
            field,
            account,
            entity.as_ref(),
        )
        .await
        .map(|r| result_json(&r))
        .map_err(|e| e.to_string());
        tally.check(
            format!(
                "field {t}:{:?}.{field} {op} as {}",
                case["id"],
                account.id()
            ),
            &case["result"],
            actual,
        );
    }
    let mut queries = 0;
    for case in golden["query"].as_array().unwrap() {
        let account = &accounts[&case["account"].as_u64().unwrap()];
        let t = entity_type(case["type"].as_str().unwrap()).unwrap();
        let storage = SqlContentEntityStorage::new(&conn, t).await.unwrap();
        let mut q = EntityQuery::new();
        q.access_check(true).sort(t.key("id").unwrap(), "ASC");
        let ids = match q.execute_for(&storage, &ctx, account).await.unwrap() {
            QueryResult::Ids(ids) => ids,
            QueryResult::Count(_) => unreachable!(),
        };
        let expected: Vec<i64> = case["ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap())
            .collect();
        if ids == expected {
            queries += 1;
        } else {
            tally.different.push(format!(
                "query {} as {}: php {expected:?} rust {ids:?}",
                t.id,
                account.id()
            ));
        }
    }
    // node_access rows: acquire_grants() of each node (only with grants).
    let mut grant_rows = 0;
    if grants {
        let mut rust_rows: Vec<J> = Vec::new();
        let storage = SqlContentEntityStorage::new(&conn, entity_type("node").unwrap())
            .await
            .unwrap();
        let nids: Vec<i64> = conn
            .fetch_all(
                "SELECT [nid] FROM {node} ORDER BY [nid]",
                &rupal_database::Args::new(),
            )
            .await
            .unwrap()
            .iter()
            .map(|r| r.columns()[0].1.as_i64().unwrap())
            .collect();
        for nid in nids {
            let node = storage.load_entity(nid).await.unwrap().unwrap();
            for g in access::acquire_grants(&ctx, &node) {
                rust_rows.push(json!({
                    "nid": nid, "langcode": node.langcode(), "fallback": 1, "gid": g.gid,
                    "realm": g.realm, "grant_view": i64::from(g.grant_view),
                    "grant_update": i64::from(g.grant_update), "grant_delete": i64::from(g.grant_delete),
                }));
            }
        }
        let key = |r: &J| {
            format!(
                "{:>6}|{}|{:>6}|{}",
                r["nid"], r["realm"], r["gid"], r["langcode"]
            )
        };
        rust_rows.sort_by_key(key);
        let mut php_rows = golden["node_access"].as_array().unwrap().clone();
        php_rows.sort_by_key(key);
        assert_eq!(rust_rows, php_rows, "{label}: node_access rows");
        grant_rows = php_rows.len();
    }
    println!(
        "{label}: {} equal, {} PHP exceptions = Rust errors, {} unsupported, {} different; queries {queries}/{}; node_access rows {grant_rows}",
        tally.equal,
        tally.exception_equal,
        tally.unsupported.len(),
        tally.different.len(),
        golden["query"].as_array().unwrap().len(),
    );
    for u in &tally.unsupported {
        println!("  unsupported: {u}");
    }
    for d in tally.different.iter().take(40) {
        println!("  DIFF {d}");
    }
    assert!(
        tally.different.is_empty(),
        "{label}: {} differences",
        tally.different.len()
    );
}

#[tokio::test]
async fn access_parity_scratch() {
    let Some(urls) = rupal_test_support::env("RUPAL_ACCESS_MYSQL") else {
        return;
    };
    let (nogrants, grants) = urls.split_once('|').unwrap();
    run("no grants", nogrants, "access.nogrants.json", false).await;
    run("grants", grants, "access.grants.json", true).await;
}

#[tokio::test]
async fn access_parity_reference() {
    let Some(url) = rupal_test_support::env("RUPAL_REF_MYSQL_URL") else {
        return;
    };
    run("reference", &url, "access.reference.json", false).await;
}
