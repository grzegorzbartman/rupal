# Access: access results, permissions, entity access and node grants

Crates: `rupal-access` (result model, permission calculation), `rupal-entity` (`access`:
entity and field access handlers, node grants)..
Drupal source: `core/lib/Drupal/Core/Access/AccessResult*.php`,
`core/lib/Drupal/Core/Session/{AccessPolicyProcessor,SuperUserAccessPolicy,UserRolesAccessPolicy,RefinableCalculatedPermissions}.php`,
`core/lib/Drupal/Core/Entity/EntityAccessControlHandler.php`, the handlers of node, user,
taxonomy, file, block_content, menu_link_content, `node/src/NodeGrantDatabaseStorage.php`,
`node/src/Hook/{NodeEntityHooks,NodeDatabaseHooks}.php`.

## rupal-access

| Item | PHP |
|---|---|
| `AccessResult` | `AccessResult` + `AccessResultAllowed/Neutral/Forbidden`: `allowed()`, `neutral(reason)`, `forbidden(reason)`, `allowed_if`, `forbidden_if`, `allowed_if_has_permission(s)` (reasons and `user.permissions` like PHP), `or_if`, `and_if`, `inherit_cacheability`, `cache_per_permissions`, `cache_per_user`, `add_cacheable_dependency` |
| `AccessKind` | the value without metadata (`rupal-http` route checks use it as `access::AccessResult`) |
| `Permissions` | `CalculatedPermissionsItem` of scope `drupal` (admin flag, names) |
| `CalculatedPermissions` | item + cacheability: contexts `user.is_super_user`, `user.roles`; tags `config:user.role.<rid>`…, `access_policies` |
| `AccessPolicyProcessor { enable_super_user }` | `AccessPolicyProcessor` with `SuperUserAccessPolicy` (removed when the container parameter `security.enable_super_user` is FALSE) and `UserRolesAccessPolicy` (`user.role.*` config, `is_admin`) |
| `Account` | an account (`UserSession`) with its calculated permissions; `has_permission()` = `PermissionChecker` |

Merge rules that matter (all from PHP, all covered by the parity matrix):

- `orIf()`: the other side's metadata is merged when it decides the result, when this side is
  uncacheable and the other has the same kind, or when neither is forbidden and both are
  cacheable. Reasons: the first non-empty reason of a forbidden (or, for neutral, of either) side.
- `andIf()`: the other side is merged only when it is used; an uncacheable left side keeps the
  result uncacheable unless it is forbidden.
- `inheritCacheability()`: when one side has max-age 0 the result gets the *other* side's
  max-age (so `0` inherited from `60` becomes `60`).
- An allowed result has no reason (`reason()` is `None`); neutral/forbidden reasons are `""`
  when unset (PHP casts `NULL`).

## Entity access (`rupal_entity::access`)

```rust
let account = Account::load(&conn, session, AccessPolicyProcessor::default()).await?;
let ctx = EntityAccessContext { conn: &conn, hooks: Some(&registry), multilingual: false };
let r = access::access(&ctx, &node, "update", &account).await?;        // $node->access('update', $account, TRUE)
let c = access::create_access(entity_type("node").unwrap(), Some("article"), &account);
let f = access::field_access(&ctx, entity_type("user").unwrap(), "edit", "mail", &account, Some(&user)).await?;
let ids = query.execute_for(&storage, &ctx, &account).await?;          // accessCheck(TRUE) with node grants
```

| Entity type | Handler | Notes |
|---|---|---|
| all | `EntityAccessControlHandler::access()` | `view label` → `view` (not for users); `revert`/`delete revision` of a default revision: forbidden for every content entity (all are `RevisionableInterface`); hooks: neutral, then `orIf(checkAccess())`; `checkAccess()`: delete of a new entity forbidden, else the admin permission |
| node | `NodeAccessControlHandler` + node's `hook_node_access()` | `bypass node access`, `access content`, `checkViewAccess()` (own unpublished: `user.permissions`, `user.roles:authenticated`, `user`, `user.node_grants:view` with grant modules), revision operations, `NodeGrantDatabaseStorage::access()` |
| user | `UserAccessControlHandler` | `view label`, anonymous forbidden, `administer users`, `access user profiles` + active, own account; `user_access(uid, active, op, account)` for callers without a loaded entity (`rupal-http`) |
| taxonomy_term | `TermAccessControlHandler` | all operations with PHP's reasons |
| file | `FileAccessControlHandler` | `public://` view/download; other schemes: owner without usages (with usages: `Unsupported`) |
| block_content | `BlockContentAccessControlHandler` | non-reusable blocks without an access dependency: forbidden (no `BlockContentGetDependencyEvent` subscriber in the standard profile) |
| menu_link_content | `MenuLinkContentAccessControlHandler` | `update` of a routed link without `link to any page` needs `AccessManager::checkNamedRoute()`: `Unsupported` |
| path_alias | base handler | admin permission `administer url aliases` |

Field access: `defaultAccess()` of the item list (`ChangedFieldItemList`: no edit;
`PathFieldItemList`: alias permissions), ID/UUID edit rules, `andIf(checkFieldAccess())` of
node (status, uid, created, promote, sticky, revision fields; `revision_log` edit reads
`node.type.<bundle>:new_revision`), user (name, mail, pass, timezone, languages, created, roles,
status, access, login, init), file (create-only fields, status) and the base revision log
rule (`view revision` OR `update`). PHP throws for node `revision_log` edit without items;
Rust returns `Unsupported`.

## Node grants

- Hooks: `#[hook(NodeGrants)] fn(&mut NodeGrantsArgs) -> Vec<(realm, gids)>` and
  `#[hook(NodeAccessRecords)] fn(&mut NodeAccessRecordsArgs) -> Vec<NodeGrant>`; merged like
  `invokeAll()` and `NodeGrantsHelper` (`['all' => [0]]` first).
- `grant_access()` = `NodeGrantDatabaseStorage::access()` (context `user.node_grants:<op>`,
  max-age 0 for update/delete); `check_all_grants()`; `acquire_grants()` (default `all`/0 view
  grant for published nodes); `write_grants()` (default translation only).
- `node_access_query_condition()` = `query_node_access_alter` + `alterQuery()`: `EXISTS
  (SELECT na.nid FROM node_access na WHERE grants AND na.grant_view >= 1 AND base.nid = na.nid)`,
  skipped for `bypass node access`, without grant modules, or with a global view grant.
  `EntityQuery::execute_for()` applies it to node queries with `accessCheck(TRUE)`.

## Parity test

```sh
crates/rupal-entity/tests/fixtures/access/access_parity.sh   # as root; needs the MySQL save scratch snapshot
export RUPAL_ACCESS_MYSQL='<printed>' RUPAL_REF_MYSQL_URL=mysql://db:db@127.0.0.1:<port>/db
cargo test -p rupal-entity --test live_access -- --nocapture
```

Two scratch sites (copies of `rupal_scratch_base`; `setup.php`: role `rupal_reviewer`, users
editor/writer/blocked/plain, 6 nodes of 3 owners published and unpublished, 2 terms, 2 files,
3 block contents, 2 menu links, 1 alias), the second with the test module
`rupal_access_grants` (site module folder, `node_access_rebuild()`). `matrix.php` writes, for
each account × entity × operation (`view`, `update`, `delete`, `view label`, `view revision`,
`view all revisions`, `delete revision`, `download`), create access per bundle, field access of
38 fields with and without items, and node/user/term queries with `accessCheck(TRUE)`.
The reference site is only read (accounts: anonymous, admin, an unsaved content editor session).

Result (2026-12-02, MySQL): no grants 3 715 equal + 5 PHP errors = Rust `Unsupported`, 18/18
queries; grants 3 715 + 5, 18/18 queries, 10/10 `node_access` rows; reference 1 270 + 2, 9/9.

## Gaps

- Hook dispatch for `hook_entity_access()`, `hook_ENTITY_TYPE_access()` (other modules),
  `hook_entity_create_access()`, `hook_entity_field_access()` and their alters; the handlers'
  static result cache (results are recomputed).
- Revisions other than the default one (`revert revision`, `view revision` of an old
  revision), translations (`isNewTranslation`, `fallback` grants for multilingual sites),
  grant writes on node save (`write_grants()` exists; `node_access_rebuild()` uses it:
  `rupal node:access-rebuild`), `hook_node_grants_alter`,
  `hook_node_access_records_alter`.
- File access through referencing entities (`FileReferenceResolver`), anonymous session file
  IDs; menu link route access; block content access dependencies.
- PostgreSQL and SQLite runs of the parity matrix (the code is driver independent).
- `rupal-http` route checks use `AccessKind` (no cacheability yet) and compute only user entity
  access for `_entity_access`.
