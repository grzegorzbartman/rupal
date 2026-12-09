//! Query parameters: `Filter`, `Sort`, `OffsetPage`, `include` and sparse
//! fieldsets, and their application to the entity query (`FieldResolver`
//! for paths on the resource type's own fields).

use std::collections::{BTreeMap, VecDeque};

use rupal_cache::CacheableMetadata;
use rupal_database::Value as DbValue;
use rupal_entity::entity_type::EntityTypeDefinition;
use rupal_entity::field_type::{FieldTypeContext, field_type_info};
use rupal_entity::query::{ConditionGroup, EntityQuery, QueryValue};
use rupal_php_compat::{PhpArray, Value};
use rupal_session::AccountInterface;
use rupal_typed_data::DataDefinition;

use crate::document::JsonApiError;
use crate::resource::Env;
use crate::resource_type::{Field, Kind, Repository, ResourceType};

/// `OffsetPage::SIZE_MAX`.
pub const SIZE_MAX: u64 = 50;

/// One filter condition.
#[derive(Debug, Clone)]
pub struct Condition {
    pub path: String,
    pub operator: String,
    pub value: Value,
    pub member_of: String,
}

/// A condition group.
#[derive(Debug, Clone)]
pub struct Group {
    pub conjunction: String,
    pub member_of: String,
}

/// The parsed query parameters.
#[derive(Debug, Clone, Default)]
pub struct Params {
    pub filters: Vec<(String, Condition)>,
    pub groups: BTreeMap<String, Group>,
    /// The keys of the conditions and groups in parameter order
    /// (`Filter::buildTree()` keeps it).
    pub members: Vec<String>,
    pub sorts: Vec<(String, String)>,
    pub offset: u64,
    pub limit: u64,
    pub include: Vec<String>,
    pub fields: BTreeMap<String, Vec<String>>,
}

fn s(v: Option<&Value>) -> String {
    v.and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

fn bad(detail: impl Into<String>) -> JsonApiError {
    JsonApiError::new(400, detail)
}

const OPERATORS: &[&str] = &[
    "=",
    "<>",
    ">",
    ">=",
    "<",
    "<=",
    "STARTS_WITH",
    "CONTAINS",
    "ENDS_WITH",
    "IN",
    "NOT IN",
    "BETWEEN",
    "NOT BETWEEN",
    "IS NULL",
    "IS NOT NULL",
];

/// The detail of an invalid `page[offset]`.
pub const INVALID_OFFSET: &str = "The page[offset] parameter needs to be a non-negative integer.";

/// `page[offset]`: PHP's `OffsetPage` keeps the raw string, the SQL query
/// casts it with `(int)` and the pager links compute with it. A negative
/// `(int)` gives MySQL's syntax error and a string without a leading number
/// PHP's `TypeError` (`"abc" - 50` of the `prev` link), both a 500 whose
/// `detail` prints the SQL text or the PHP message. Rupal answers both with
/// a cacheable 400 (a deliberate difference).
/// An empty offset is 0; a leading-numeric string is its `(int)` (`1.5`,
/// `2x`: PHP only warns).
fn offset(raw: &str) -> Result<u64, JsonApiError> {
    if raw.is_empty() {
        return Ok(0);
    }
    let t = raw.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let t = t.strip_prefix(['+', '-']).unwrap_or(t);
    let t = t.strip_prefix('.').unwrap_or(t);
    if !t.starts_with(|c: char| c.is_ascii_digit()) {
        return Err(invalid_offset());
    }
    u64::try_from(rupal_typed_data::php::string_to_int(raw)).map_err(|_| invalid_offset())
}

fn invalid_offset() -> JsonApiError {
    let mut e = bad(INVALID_OFFSET);
    e.contexts.push("url.query_args:page".to_owned());
    e.extra.parameter = Some("page".to_owned());
    e
}

/// Parses `$request->query`.
///
/// # Errors
///
/// A 400 error for invalid parameters.
pub fn parse(query: &PhpArray) -> Result<Params, JsonApiError> {
    let mut p = Params {
        limit: SIZE_MAX,
        ..Params::default()
    };
    if let Some(Value::Array(page)) = query.get("page") {
        if let Some(o) = page.get("offset") {
            p.offset = offset(&s(Some(o)))?;
        }
        if let Some(l) = page.get("limit") {
            let l: i64 = s(Some(l)).parse().unwrap_or(0);
            if l <= 0 {
                return Err(bad("The page size needs to be a positive integer."));
            }
            p.limit = l.unsigned_abs().min(SIZE_MAX);
        }
    }
    match query.get("sort") {
        Some(Value::Array(a)) => {
            for (_, v) in a.iter() {
                if let Value::Array(item) = v {
                    let dir = s(item.get("direction"));
                    p.sorts.push((
                        s(item.get("path")),
                        if dir.is_empty() {
                            "ASC".into()
                        } else {
                            dir.to_uppercase()
                        },
                    ));
                }
            }
        }
        Some(v) => {
            for part in s(Some(v)).split(',') {
                let part = part.trim();
                match part.strip_prefix('-') {
                    Some(f) => p.sorts.push((f.to_owned(), "DESC".into())),
                    None => p.sorts.push((part.to_owned(), "ASC".into())),
                }
            }
        }
        None => {}
    }
    if let Some(Value::Array(f)) = query.get("filter") {
        for (k, v) in f.iter() {
            let key = String::from_utf8_lossy(&k.to_php_string()).into_owned();
            match v {
                Value::Array(a) if a.get("condition").is_some() => {
                    let Some(Value::Array(c)) = a.get("condition") else {
                        continue;
                    };
                    let operator = match c.get("operator") {
                        Some(o) => s(Some(o)),
                        None => "=".into(),
                    };
                    if !OPERATORS.contains(&operator.as_str()) {
                        return Err(bad(format!(
                            "The '{operator}' operator is not allowed in a filter parameter."
                        )));
                    }
                    p.members.push(key.clone());
                    p.filters.push((
                        key,
                        Condition {
                            path: s(c.get("path")),
                            operator,
                            value: c.get("value").cloned().unwrap_or(Value::Null),
                            member_of: s(c.get("memberOf")),
                        },
                    ));
                }
                Value::Array(a) if a.get("group").is_some() => {
                    let Some(Value::Array(g)) = a.get("group") else {
                        continue;
                    };
                    p.members.push(key.clone());
                    p.groups.insert(
                        key,
                        Group {
                            conjunction: s(g.get("conjunction")).to_uppercase(),
                            member_of: s(g.get("memberOf")),
                        },
                    );
                }
                Value::Array(a) => {
                    // `filter[field][value]=x&filter[field][operator]=...`:
                    // `Filter::expandItem()` makes it a condition, and
                    // `EntityCondition::validate()` checks its operator like
                    // the long form's. The operator becomes SQL text
                    // (docs/security/review-2026-12.md, S-01).
                    let operator = a.get("operator").map_or("=".into(), |o| s(Some(o)));
                    if !OPERATORS.contains(&operator.as_str()) {
                        return Err(bad(format!(
                            "The '{operator}' operator is not allowed in a filter parameter."
                        )));
                    }
                    p.members.push(key.clone());
                    p.filters.push((
                        key.clone(),
                        Condition {
                            path: key,
                            operator,
                            value: a.get("value").cloned().unwrap_or(Value::Null),
                            member_of: String::new(),
                        },
                    ));
                }
                other => {
                    p.members.push(key.clone());
                    p.filters.push((
                        key.clone(),
                        Condition {
                            path: key,
                            operator: "=".into(),
                            value: other.clone(),
                            member_of: String::new(),
                        },
                    ));
                }
            }
        }
    }
    if let Some(i) = query.get("include") {
        p.include = s(Some(i))
            .split(',')
            .map(|x| x.trim().to_owned())
            .filter(|x| !x.is_empty())
            .collect();
    }
    if let Some(Value::Array(f)) = query.get("fields") {
        for (k, v) in f.iter() {
            p.fields.insert(
                String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                s(Some(v)).split(',').map(|x| x.trim().to_owned()).collect(),
            );
        }
    }
    Ok(p)
}

/// The property definitions of a resource type field's item
/// (`getItemDefinition()->getPropertyDefinitions()`); `None` for a field
/// type without a registered item.
fn item_properties(f: &Field) -> Vec<(String, DataDefinition)> {
    let mut settings = PhpArray::new();
    if let Some(t) = &f.target_type {
        settings.insert("target_type", Value::str(t));
    }
    field_type_info(&f.field_type)
        .map(|i| {
            (i.properties)(FieldTypeContext {
                settings: &settings,
                label: None,
            })
        })
        .unwrap_or_default()
}

/// The target entity type of a data reference property (`entity`).
fn reference_target(d: &DataDefinition) -> Option<String> {
    if d.data_type != "entity_reference" {
        return None;
    }
    d.constraints.get("EntityType").and_then(|c| match c {
        Value::Array(a) => a.get("type").and_then(Value::as_str).map(str::to_owned),
        other => other.as_str().map(str::to_owned),
    })
}

type Candidates = Vec<(ResourceType, Vec<(String, DataDefinition)>)>;

/// `getPathPartPropertyName()`.
fn property_part(part: &str) -> &str {
    part.split_once(':').map_or(part, |(p, _)| p)
}

/// `isCandidateDefinitionProperty()`.
fn is_candidate_property(part: &str, candidates: &Candidates) -> bool {
    let part = property_part(part);
    candidates.iter().any(|(_, props)| {
        props.iter().any(|(p, d)| {
            if d.reference_target {
                format!("drupal_internal__{p}") == part
            } else {
                p == part
            }
        })
    })
}

/// `isCandidateDefinitionReferenceProperty()`.
fn is_reference_property(part: &str, candidates: &Candidates) -> bool {
    let part = property_part(part);
    candidates.iter().any(|(_, props)| {
        props
            .iter()
            .any(|(p, d)| p == part && reference_target(d).is_some())
    })
}

/// `getAllDataReferencePropertyNames()`: `entity:taxonomy_term`.
fn reference_property_names(candidates: &Candidates) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (_, props) in candidates {
        for (p, d) in props {
            if let Some(t) = reference_target(d) {
                let name = format!("{p}:{t}");
                if !out.contains(&name) {
                    out.push(name);
                }
            }
        }
    }
    out
}

/// `constructInternalPath()`.
fn internal_path(references: &[String], property_path: &[String]) -> String {
    let field_path = property_path
        .iter()
        .map(|p| p.replace("drupal_internal__", ""))
        .collect::<Vec<_>>()
        .join(".");
    let entity_path = references.join(".");
    if field_path.is_empty() {
        entity_path
    } else {
        format!("{entity_path}.{field_path}")
    }
}

fn is_content(rt: &ResourceType) -> bool {
    matches!(rt.kind, Kind::Content(_))
}

/// `ResourceType::getInternalName()`: the internal name of a public name.
fn rt_internal_name(rt: &ResourceType, public: &str) -> String {
    rt.fields
        .iter()
        .find(|f| f.public == public)
        .map_or_else(|| public.to_owned(), |f| f.internal.clone())
}

/// `FieldResolver::resolveInternalEntityQueryPath()`: the entity query path
/// of a filter or sort path (`uid.name` → `uid.entity:user.name`, `uid.id`
/// → `uid.entity:user.uuid`), with the field access checks of each field on
/// the way (`getFieldAccess()`).
///
/// # Errors
///
/// 400 for an invalid path, 403 when a field may not be filtered by.
pub async fn resolve(
    env: &Env<'_>,
    rt: &ResourceType,
    external: &str,
    operator: Option<&str>,
    cache: &mut CacheableMetadata,
) -> Result<String, JsonApiError> {
    cache.add_contexts(&[
        "url.query_args:filter".to_owned(),
        "url.query_args:sort".to_owned(),
    ]);
    if external.is_empty() {
        return Err(bad("No field name was provided for the filter."));
    }
    let unresolved: Vec<String> = external.split('.').map(str::to_owned).collect();
    let mut parts: VecDeque<String> = unresolved.iter().cloned().collect();
    let mut breadcrumbs: Vec<String> = Vec::new();
    let mut rts: Vec<ResourceType> = vec![rt.clone()];
    while let Some(part) = parts.pop_front() {
        // isMemberFilterable().
        let filterable = rts.iter().any(|r| {
            part == "id"
                || r.field(&rt_internal_name(r, &part))
                    .is_some_and(|f| f.enabled)
        });
        if !filterable {
            return Err(bad(format!(
                "Invalid nested filtering. The field `{part}`, given in the path `{external}`, does not exist."
            )));
        }
        // getInternalName().
        let mut field_name = part.clone();
        for r in &rts {
            if field_name != part {
                break;
            }
            field_name = if part == "id" {
                match &r.kind {
                    Kind::Content(t) => t.key("uuid").unwrap_or("uuid").to_owned(),
                    Kind::Config(_) => "uuid".to_owned(),
                }
            } else {
                rt_internal_name(r, &part)
            };
        }
        if !rts.iter().any(is_content) {
            breadcrumbs.push(field_name);
            let rest: Vec<String> = parts.into_iter().collect();
            return Ok(internal_path(&breadcrumbs, &rest));
        }
        let candidates: Candidates = rts
            .iter()
            .filter_map(|r| {
                r.field(&field_name)
                    .map(|f| (r.clone(), item_properties(f)))
            })
            .collect();
        breadcrumbs.push(field_name.clone());
        rts = candidates.iter().map(|(r, _)| r.clone()).collect();
        // getFieldAccess() of each resource type.
        for r in &rts {
            let Kind::Content(t) = &r.kind else { continue };
            let access = rupal_entity::access::field_access(
                &env.ctx(),
                t,
                "view",
                &field_name,
                &env.account,
                None,
            )
            .await
            .map_err(|e| JsonApiError::new(500, e.to_string()))?;
            *cache = cache.merge(access.cacheability());
            if !access.is_allowed() {
                let mut message = format!(
                    "The current user is not authorized to filter by the `{field_name}` field, given in the path `{}`.",
                    breadcrumbs.join(".")
                );
                if let Some(reason) = access.reason().filter(|r| !r.is_empty()) {
                    message.push(' ');
                    message.push_str(reason);
                }
                return Err(JsonApiError::new(403, message));
            }
        }
        // getRelatableResourceTypes().
        let mut relatable: Vec<ResourceType> = Vec::new();
        for r in &rts {
            if let Some(target) = r
                .field(&field_name)
                .filter(|f| f.relationship)
                .and_then(|f| f.target_type.clone())
            {
                for t in env.repo.types.iter().filter(|t| t.entity_type_id == target) {
                    if !relatable.iter().any(|x| x.type_name == t.type_name) {
                        relatable.push(t.clone());
                    }
                }
            }
        }
        rts = relatable;
        let mut at_least_one_reference = false;
        let mut names: Vec<String> = Vec::new();
        let mut push = |n: String| {
            if !names.contains(&n) {
                names.push(n);
            }
        };
        for (_, props) in &candidates {
            for (p, d) in props {
                if !d.internal {
                    push(if d.reference_target {
                        "id".to_owned()
                    } else {
                        p.clone()
                    });
                }
                if d.reference_target {
                    at_least_one_reference = true;
                    push(format!("drupal_internal__{p}"));
                }
            }
        }
        let specifier_needed = at_least_one_reference || names.len() > 1;
        if parts.is_empty() {
            if specifier_needed
                && (!at_least_one_reference || !matches!(operator, Some("IS NULL" | "IS NOT NULL")))
            {
                let possible: Vec<String> = names
                    .iter()
                    .map(|s| {
                        if at_least_one_reference && s != "id" {
                            format!("meta.{s}")
                        } else {
                            s.clone()
                        }
                    })
                    .collect();
                return Err(bad(format!(
                    "Invalid nested filtering. The field `{part}`, given in the path `{external}` is incomplete, it must end with one of the following specifiers: `{}`.",
                    possible.join("`, `")
                )));
            }
            return Ok(internal_path(&breadcrumbs, &[]));
        }
        if parts
            .front()
            .is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
            && let Some(delta) = parts.pop_front()
        {
            breadcrumbs.push(delta);
        }
        if parts.is_empty() {
            return Ok(internal_path(&breadcrumbs, &[]));
        }
        let first = parts.front().cloned().unwrap_or_default();
        if at_least_one_reference && first != "id" {
            if first == "meta" {
                parts.pop_front();
            } else if names.contains(&first) && !is_reference_property(&first, &candidates) {
                return Err(bad(format!(
                    "Invalid nested filtering. The property `{first}`, given in the path `{external}` belongs to the meta object of a relationship and must be preceded by `meta`."
                )));
            }
        }
        let next = parts.front().cloned().unwrap_or_default();
        let reference_names = reference_property_names(&candidates);
        if !is_candidate_property(&next, &candidates) && !reference_names.is_empty() {
            // getDataReferencePropertyName(): `uid.name` → `uid.entity.name`.
            if reference_names.len() > 1 {
                let prior = &unresolved[..unresolved.len() - parts.len()];
                let remaining: Vec<String> = parts.iter().cloned().collect();
                let choices: Vec<String> = reference_names
                    .iter()
                    .map(|n| {
                        let mut all: Vec<String> = prior.to_vec();
                        all.push(n.clone());
                        all.extend(remaining.iter().cloned());
                        all.join(".")
                    })
                    .collect();
                return Err(bad(format!(
                    "Ambiguous path. Try one of the following: {}, in place of the given path: {}",
                    choices.join(", "),
                    unresolved.join(".")
                )));
            }
            breadcrumbs.push(reference_names[0].clone());
        } else {
            if !is_reference_property(&next, &candidates) {
                if names.len() == 1 {
                    let short = &external[..external.len().saturating_sub(next.len() + 1)];
                    return Err(bad(format!(
                        "Invalid nested filtering. The property `{next}`, given in the path `{external}`, does not exist. Filter by `{short}`, not `{external}` (the JSON:API module elides property names from single-property fields)."
                    )));
                } else if !names.contains(&next) {
                    return Err(bad(format!(
                        "Invalid nested filtering. The property `{next}`, given in the path `{external}`, does not exist. Must be one of the following property names: `{}`.",
                        names.join("`, `")
                    )));
                }
                let rest: Vec<String> = parts.into_iter().collect();
                return Ok(internal_path(&breadcrumbs, &rest));
            }
            if let Some(p) = parts.pop_front() {
                breadcrumbs.push(p);
            }
        }
    }
    Ok(internal_path(&breadcrumbs, &[]))
}

fn query_value(v: &Value) -> QueryValue {
    match v {
        Value::Null => QueryValue::None,
        Value::Array(a) => {
            QueryValue::List(a.iter().map(|(_, x)| DbValue::Str(s(Some(x)))).collect())
        }
        other => QueryValue::One(DbValue::Str(s(Some(other)))),
    }
}

/// An `EntityCondition` or `EntityConditionGroup` with a resolved path.
#[derive(Debug, Clone)]
enum Member {
    Condition {
        field: String,
        value: QueryValue,
        operator: String,
    },
    Group {
        or: bool,
        members: Vec<Member>,
    },
}

/// `Filter::buildTree()`: the members of group `id` in parameter order.
fn tree(params: &Params, resolved: &BTreeMap<String, String>, id: &str) -> Vec<Member> {
    let mut members = Vec::new();
    for key in &params.members {
        if let Some((_, c)) = params.filters.iter().find(|(k, _)| k == key) {
            if c.member_of == id {
                members.push(Member::Condition {
                    field: resolved.get(key).cloned().unwrap_or_default(),
                    value: query_value(&c.value),
                    operator: c.operator.clone(),
                });
            }
        } else if let Some(g) = params.groups.get(key)
            && g.member_of == id
        {
            members.push(Member::Group {
                or: g.conjunction == "OR",
                members: tree(params, resolved, key),
            });
        }
    }
    members
}

/// `Filter::buildGroup()`: an `and`/`or` condition group of the query.
fn build_group(or: bool, members: &[Member]) -> ConditionGroup {
    let mut g = if or {
        ConditionGroup::or()
    } else {
        ConditionGroup::and()
    };
    for m in members {
        match m {
            Member::Condition {
                field,
                value,
                operator,
            } => match operator.as_str() {
                "IS NULL" => {
                    g.not_exists(field);
                }
                "IS NOT NULL" => {
                    g.exists(field);
                }
                op => {
                    g.condition(field, value.clone(), op);
                }
            },
            Member::Group { or, members } => {
                g.group(build_group(*or, members));
            }
        }
    }
    g
}

/// `TemporaryQueryGuard::collectFilteredFields()`.
fn collect_fields(members: &[Member], out: &mut Vec<String>) {
    for m in members {
        match m {
            Member::Condition { field, .. } => {
                if !out.contains(field) {
                    out.push(field.clone());
                }
            }
            Member::Group { members, .. } => collect_fields(members, out),
        }
    }
}

/// `TemporaryQueryGuard::buildTree()`: specifiers merged by their first part.
#[derive(Debug, Default)]
struct SpecTree(Vec<(String, SpecTree)>);

fn spec_tree(paths: &[Vec<String>]) -> SpecTree {
    let mut merged: Vec<(String, Vec<Vec<String>>)> = Vec::new();
    for parts in paths {
        let Some((first, rest)) = parts.split_first() else {
            continue;
        };
        match merged.iter_mut().find(|(k, _)| k == first) {
            Some((_, v)) => v.push(rest.to_vec()),
            None => merged.push((first.clone(), vec![rest.to_vec()])),
        }
    }
    SpecTree(
        merged
            .into_iter()
            .map(|(k, v)| (k, spec_tree(&v)))
            .collect(),
    )
}

/// An access result of the `jsonapi_*_filter_access` hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Subset {
    Neutral,
    Allowed,
    Forbidden,
}

impl Subset {
    fn or_if(self, other: Self) -> Self {
        match (self, other) {
            (Self::Forbidden, _) | (_, Self::Forbidden) => Self::Forbidden,
            (Self::Allowed, _) | (_, Self::Allowed) => Self::Allowed,
            _ => Self::Neutral,
        }
    }
}

/// The hook results `[all, published, enabled, own]` of
/// `getAccessResultsFromEntityFilterHook()` (core's implementations in
/// `JsonapiHooks`).
fn filter_hook_results(
    t: &EntityTypeDefinition,
    account: &rupal_access::Account,
    cache: &mut CacheableMetadata,
) -> [Subset; 4] {
    let has = |p: &str| account.permissions.has_permission(p);
    let if_has = |p: &str| {
        if has(p) {
            Subset::Allowed
        } else {
            Subset::Neutral
        }
    };
    let mut r = [Subset::Neutral; 4];
    let mut per_permissions = false;
    // jsonapi_entity_filter_access: the admin permission.
    if let Some(admin) = t.admin_permission {
        r[0] = r[0].or_if(if_has(admin));
        per_permissions = true;
    }
    let specific: [Subset; 4] = match t.id {
        "block_content" => [
            if_has("access block library"),
            Subset::Allowed,
            Subset::Neutral,
            Subset::Neutral,
        ],
        "comment" => [
            if_has("administer comments"),
            if_has("access comments"),
            Subset::Neutral,
            Subset::Neutral,
        ],
        "file" => [
            if_has("access content"),
            Subset::Neutral,
            Subset::Neutral,
            Subset::Neutral,
        ],
        "media" => [
            Subset::Neutral,
            if_has("view media"),
            Subset::Neutral,
            Subset::Neutral,
        ],
        "node" if has("bypass node access") => [
            Subset::Allowed,
            Subset::Neutral,
            Subset::Neutral,
            Subset::Neutral,
        ],
        "node" if !has("access content") => [Subset::Forbidden; 4],
        "node" => [
            Subset::Neutral,
            Subset::Allowed,
            Subset::Neutral,
            if_has("view own unpublished content"),
        ],
        "taxonomy_term" => [
            if_has("administer taxonomy"),
            if_has("access content"),
            Subset::Neutral,
            Subset::Neutral,
        ],
        "user" => [
            Subset::Neutral,
            Subset::Neutral,
            if_has("access user profiles"),
            Subset::Allowed,
        ],
        "workspace" => [
            if_has("view any workspace"),
            Subset::Neutral,
            Subset::Neutral,
            if_has("view own workspace"),
        ],
        _ => [Subset::Neutral; 4],
    };
    if matches!(
        t.id,
        "block_content"
            | "comment"
            | "file"
            | "media"
            | "node"
            | "taxonomy_term"
            | "user"
            | "workspace"
    ) {
        per_permissions = true;
    }
    for (a, b) in r.iter_mut().zip(specific) {
        *a = a.or_if(b);
    }
    if per_permissions {
        cache.add_contexts(&["user.permissions".to_owned()]);
    }
    r
}

fn cond(field: &str, value: DbValue, operator: &str) -> Member {
    Member::Condition {
        field: field.to_owned(),
        value: QueryValue::One(value),
        operator: operator.to_owned(),
    }
}

/// `TemporaryQueryGuard::alwaysFalse()`.
fn always_false(t: &EntityTypeDefinition) -> Member {
    let id = t.key("id").unwrap_or("id");
    Member::Group {
        or: false,
        members: vec![
            cond(id, DbValue::Int(1), "<"),
            cond(id, DbValue::Int(1), ">"),
        ],
    }
}

/// `getAccessConditionForKnownSubsets()`.
fn known_subsets_condition(
    t: &EntityTypeDefinition,
    account: &rupal_access::Account,
    cache: &mut CacheableMetadata,
) -> Option<Member> {
    let [all, published, enabled, own] = filter_hook_results(t, account, cache);
    if all == Subset::Allowed {
        return None;
    }
    let list_tag = format!("{}_list", t.id);
    let mut conditions = Vec::new();
    if let Some(key) = t.key("published")
        && published == Subset::Allowed
    {
        conditions.push(cond(key, DbValue::Int(1), "="));
        cache.add_tags(std::slice::from_ref(&list_tag));
    }
    let status = if t.id == "user" {
        Some("status")
    } else {
        t.key("status")
    };
    if let Some(key) = status
        && enabled == Subset::Allowed
    {
        conditions.push(cond(key, DbValue::Int(1), "="));
        cache.add_tags(std::slice::from_ref(&list_tag));
    }
    let owner = if t.id == "user" {
        Some("uid")
    } else {
        t.key("owner")
    };
    if let Some(key) = owner
        && own == Subset::Allowed
    {
        cache.add_contexts(&["user".to_owned()]);
        if account.session.is_authenticated() {
            let uid = i64::try_from(account.session.id()).unwrap_or(0);
            conditions.push(cond(key, DbValue::Int(uid), "="));
            cache.add_tags(std::slice::from_ref(&list_tag));
        }
    }
    match conditions.len() {
        0 => Some(always_false(t)),
        1 => conditions.pop(),
        _ => Some(Member::Group {
            or: true,
            members: conditions,
        }),
    }
}

/// `TemporaryQueryGuard::getAccessCondition()`.
fn access_condition(
    t: &EntityTypeDefinition,
    account: &rupal_access::Account,
    cache: &mut CacheableMetadata,
) -> Result<Option<Member>, JsonApiError> {
    let generic = known_subsets_condition(t, account, cache);
    let specific = match t.id {
        "block_content" if t.base_field("reusable").is_some() => {
            cache.add_tags(&["block_content_list".to_owned()]);
            Some(cond("reusable", DbValue::Int(1), "="))
        }
        "comment" => {
            return Err(JsonApiError::new(
                501,
                "not implemented: filters through comments (TemporaryQueryGuard::getCommentAccessCondition)",
            ));
        }
        "file" => {
            cache.add_tags(&["file_list".to_owned()]);
            let uid = i64::try_from(account.session.id()).unwrap_or(0);
            Some(Member::Group {
                or: true,
                members: vec![
                    cond("uri", DbValue::Str("public://".into()), "STARTS_WITH"),
                    cond("uid", DbValue::Int(uid), "="),
                ],
            })
        }
        "user" => Some(cond("uid", DbValue::Str("0".into()), "!=")),
        _ => None,
    };
    let group = |m: Member| match m {
        g @ Member::Group { .. } => g,
        c => Member::Group {
            or: false,
            members: vec![c],
        },
    };
    Ok(match (generic, specific) {
        (Some(g), Some(s)) => Some(Member::Group {
            or: false,
            members: vec![g, s],
        }),
        (Some(g), None) => Some(group(g)),
        (None, Some(s)) => Some(group(s)),
        (None, None) => None,
    })
}

/// `addConditionFieldPrefix()`.
fn prefixed(m: Member, prefix: &str) -> Member {
    match m {
        Member::Condition {
            field,
            value,
            operator,
        } => Member::Condition {
            field: if prefix.is_empty() {
                field
            } else {
                format!("{prefix}.{field}")
            },
            value,
            operator,
        },
        Member::Group { or, members } => Member::Group {
            or,
            members: members.into_iter().map(|x| prefixed(x, prefix)).collect(),
        },
    }
}

/// `applyAccessConditions()`.
fn apply_access_conditions(
    q: &mut EntityQuery,
    entity_type: &str,
    prefix: Option<&str>,
    account: &rupal_access::Account,
    cache: &mut CacheableMetadata,
) -> Result<(), JsonApiError> {
    let Some(t) = rupal_entity::entity_type::entity_type(entity_type) else {
        return Ok(());
    };
    if let Some(c) = access_condition(t, account, cache)? {
        let c = match prefix {
            Some(p) => prefixed(c, p),
            None => c,
        };
        if let Member::Group { or, members } = &c {
            q.group(build_group(*or, members));
        }
    }
    Ok(())
}

/// A field of an entity type in any of its resource types
/// (`getFieldStorageDefinitions()[$name]`).
fn field_of(repo: &Repository, entity_type: &str, name: &str) -> Option<Field> {
    repo.types
        .iter()
        .filter(|t| t.entity_type_id == entity_type)
        .find_map(|t| t.field(name).cloned())
}

/// `TemporaryQueryGuard::secureQuery()`.
fn secure_query(
    env: &Env<'_>,
    q: &mut EntityQuery,
    entity_type: &str,
    tree: &SpecTree,
    cache: &mut CacheableMetadata,
    prefix: Option<&str>,
    storage: Option<&Field>,
) -> Result<(), JsonApiError> {
    if rupal_entity::entity_type::entity_type(entity_type).is_none() {
        // A config entity type: no access conditions.
        return Ok(());
    }
    for (specifier, children) in &tree.0 {
        let child_prefix = match prefix {
            Some(p) => format!("{p}.{specifier}"),
            None => specifier.clone(),
        };
        match storage {
            None => {
                let field = field_of(&env.repo, entity_type, specifier);
                secure_query(
                    env,
                    q,
                    entity_type,
                    children,
                    cache,
                    Some(&child_prefix),
                    field.as_ref(),
                )?;
                if prefix.is_none() {
                    apply_access_conditions(q, entity_type, None, &env.account, cache)?;
                }
            }
            Some(f) => {
                let (property, target) = match specifier.split_once(':') {
                    Some((p, t)) => (p, Some(t.to_owned())),
                    None => (specifier.as_str(), None),
                };
                let props = item_properties(f);
                let definition = props.iter().find(|(p, _)| p == property).map(|(_, d)| d);
                match definition {
                    Some(d) if reference_target(d).is_some() => {
                        let target = target.or_else(|| f.target_type.clone()).unwrap_or_default();
                        apply_access_conditions(
                            q,
                            &target,
                            Some(&child_prefix),
                            &env.account,
                            cache,
                        )?;
                        secure_query(env, q, &target, children, cache, Some(&child_prefix), None)?;
                    }
                    None => {
                        // A delta.
                        secure_query(
                            env,
                            q,
                            entity_type,
                            children,
                            cache,
                            Some(&child_prefix),
                            Some(f),
                        )?;
                    }
                    Some(_) => {}
                }
            }
        }
    }
    Ok(())
}

/// `getCollectionQuery()`: the filter (`Filter::queryCondition()`), the
/// access conditions of `TemporaryQueryGuard::applyAccessControls()` and
/// the sorts, with paths resolved by [`resolve`].
///
/// # Errors
///
/// 400/403 errors of the paths; 501 for unported access conditions.
pub async fn apply(
    env: &Env<'_>,
    rt: &ResourceType,
    params: &Params,
    q: &mut EntityQuery,
    cache: &mut CacheableMetadata,
) -> Result<(), JsonApiError> {
    if !params.filters.is_empty() {
        // Filter::createFromQueryParameter(): every condition path.
        let mut resolved = BTreeMap::new();
        for (key, c) in &params.filters {
            let path = resolve(env, rt, &c.path, Some(&c.operator), cache).await?;
            resolved.insert(key.clone(), path);
        }
        let root = tree(params, &resolved, "");
        q.group(build_group(false, &root));
        let mut fields = Vec::new();
        collect_fields(&root, &mut fields);
        let paths: Vec<Vec<String>> = fields
            .iter()
            .map(|f| f.split('.').map(str::to_owned).collect())
            .collect();
        secure_query(
            env,
            q,
            &rt.entity_type_id,
            &spec_tree(&paths),
            cache,
            None,
            None,
        )?;
    }
    for (path, direction) in &params.sorts {
        let field = resolve(env, rt, path, None, cache).await?;
        q.sort(&field, direction);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(query: &str) -> Result<Params, JsonApiError> {
        parse(&rupal_component::php::parse_str(query.as_bytes()))
    }

    /// Security review S-01: the operator of the short filter form was not
    /// checked and became SQL text (`filter[title][operator]=IS NULL OR 1 =`
    /// returned every article). PHP: 400 from `EntityCondition::validate()`.
    #[test]
    fn short_form_operator_is_validated() {
        for op in ["IS+NULL+OR+1+%3D", "NOPE", "%3D+0+OR+1+%3D"] {
            let Err(e) = params(&format!(
                "filter[title][value]=x&filter[title][operator]={op}"
            )) else {
                panic!("{op} accepted");
            };
            assert_eq!(e.status, 400);
            assert!(
                e.detail
                    .contains("operator is not allowed in a filter parameter")
            );
        }
        assert!(params("filter[title][value]=x&filter[title][operator]=CONTAINS").is_ok());
        assert!(params("filter[title][value]=x").is_ok());
        assert!(params("filter[title]=x").is_ok());
    }
}
