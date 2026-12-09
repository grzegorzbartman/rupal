//! The visibility UI of `BlockForm` (`buildVisibilityInterface()`,
//! `submitVisibility()`) for the condition plugins of the reference site:
//! `response_status`, `request_path` (system), `user_role` (user),
//! `entity_bundle:node`, `entity_bundle:taxonomy_term` (core deriver) and
//! `language` (language module, shown only on multilingual sites). `current_theme` is never shown; the
//! `entity_bundle` derivatives of other entity types have no context on
//! the block form (`getFilteredDefinitions()`) and are not shown either.
//! Conditions of the stored visibility that the form does not show are
//! kept, and stored conditions keep their order (`getConfiguration()` of
//! the plugin collection: the original order, new conditions at the end).
//!

use rupal_form::php::{self, list, t};
use rupal_php_compat::{ArrayKey, PhpArray, Value};

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

/// The labels the condition forms list (roles by weight, bundles by ID).
#[derive(Debug, Clone, Default)]
pub struct VisibilityFacts {
    /// `Role::loadMultiple()`: (id, label).
    pub roles: Vec<(String, String)>,
    /// Node types: (id, label).
    pub node_types: Vec<(String, String)>,
    /// Vocabularies (taxonomy enabled): (id, label).
    pub vocabularies: Option<Vec<(String, String)>>,
    /// The languages of a multilingual site (`None`: the `language`
    /// condition is not shown).
    pub languages: Option<LanguageFacts>,
}

/// The `language` condition's form facts.
#[derive(Debug, Clone, Default)]
pub struct LanguageFacts {
    /// `getLanguages()` (configurable, by weight then name): (id, name).
    pub languages: Vec<(String, String)>,
    /// The contexts of `CurrentLanguageContext::getAvailableContexts()`: the
    /// configurable language types with a name (context ID, label).
    pub contexts: Vec<(String, String)>,
}

/// The context ID of a language type (`CurrentLanguageContext`).
#[must_use]
pub fn language_context(language_type: &str) -> String {
    format!("@language.current_language_context:{language_type}")
}

/// The name of a language type (`getDefinedLanguageTypesInfo()`).
#[must_use]
pub fn language_type_name(language_type: &str) -> Option<&'static str> {
    match language_type {
        "language_interface" => Some("Interface text"),
        "language_content" => Some("Content"),
        "language_url" => Some("URL"),
        _ => None,
    }
}

/// `language.types:configurable` (the default of the language module when
/// the config has none).
#[must_use]
pub fn configurable_language_types(ctx: &rupal_page::PageContext) -> Vec<String> {
    match ctx.config.value("language.types", &["configurable"]) {
        Some(Value::Array(types)) => types.iter().map(|(_, t)| php::to_str(t)).collect(),
        _ => vec!["language_interface".to_owned()],
    }
}

/// The `language` condition's facts of the page's site: `None` unless the
/// language module is enabled and the site is multilingual
/// (`isMultilingual()`: more than one configurable language).
#[must_use]
pub fn language_facts(ctx: &rupal_page::PageContext) -> Option<LanguageFacts> {
    if !ctx.modules.iter().any(|m| m == "language") {
        return None;
    }
    let mut languages: Vec<(i64, String, String)> = ctx
        .config
        .with_prefix("language.entity.")
        .filter(|(_, d)| {
            !d.get("locked")
                .is_some_and(|v| !rupal_render::markup::php_empty(v))
        })
        .map(|(_, d)| {
            (
                d.get("weight").and_then(Value::as_int).unwrap_or(0),
                php::str_of(d, "id"),
                php::str_of(d, "label"),
            )
        })
        .collect();
    if languages.len() < 2 {
        return None;
    }
    languages.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| rupal_config::entity::strnatcasecmp(a.2.as_bytes(), b.2.as_bytes()))
    });
    let contexts = configurable_language_types(ctx)
        .into_iter()
        .filter_map(|t| language_type_name(&t).map(|n| (language_context(&t), n.to_owned())))
        .collect();
    Some(LanguageFacts {
        languages: languages.into_iter().map(|(_, i, l)| (i, l)).collect(),
        contexts,
    })
}

impl VisibilityFacts {
    /// Reads roles, node types and vocabularies from the config storage.
    ///
    /// # Errors
    ///
    /// A config storage error.
    pub async fn load(
        conn: &rupal_database::Connection,
        taxonomy: bool,
    ) -> Result<Self, rupal_config::ConfigError> {
        let storage = rupal_config::DatabaseStorage::cached(conn);
        let read = |prefix: &'static str, label: &'static str| {
            let storage = &storage;
            async move {
                let mut out: Vec<(String, String, i64)> = Vec::new();
                for name in storage.list_all("", prefix).await? {
                    if let Some(Value::Array(d)) = storage.read("", &name).await? {
                        let id = name.trim_start_matches(prefix).to_owned();
                        let weight = d.get("weight").and_then(Value::as_int).unwrap_or(0);
                        out.push((id, php::str_of(&d, label), weight));
                    }
                }
                Ok::<_, rupal_config::ConfigError>(out)
            }
        };
        let mut roles = read("user.role.", "label").await?;
        // Role::sort(): weight, then label.
        roles.sort_by(|a, b| a.2.cmp(&b.2).then_with(|| a.1.cmp(&b.1)));
        let node_types = read("node.type.", "name").await?;
        let vocabularies = if taxonomy {
            Some(
                read("taxonomy.vocabulary.", "name")
                    .await?
                    .into_iter()
                    .map(|(i, l, _)| (i, l))
                    .collect(),
            )
        } else {
            None
        };
        Ok(Self {
            roles: roles.into_iter().map(|(i, l, _)| (i, l)).collect(),
            node_types: node_types.into_iter().map(|(i, l, _)| (i, l)).collect(),
            vocabularies,
            languages: None,
        })
    }
}

/// A condition of the UI: plugin ID, details title, the context slot and
/// context ID (`addContextAssignmentElement()` with one matching context;
/// the `language` slot is built from [`LanguageFacts`]).
struct ConditionUi {
    id: &'static str,
    title: &'static str,
    context: Option<(&'static str, &'static str)>,
}

fn conditions(facts: &VisibilityFacts) -> Vec<ConditionUi> {
    let mut out = Vec::new();
    // The definitions' order of PHP's form: language first.
    if facts.languages.is_some() {
        out.push(ConditionUi {
            id: "language",
            title: "Language",
            context: None,
        });
    }
    out.extend([
        ConditionUi {
            id: "response_status",
            title: "Response status",
            context: None,
        },
        ConditionUi {
            id: "request_path",
            title: "Pages",
            context: None,
        },
        ConditionUi {
            id: "user_role",
            title: "Roles",
            context: Some(("user", "@user.current_user_context:current_user")),
        },
        ConditionUi {
            id: "entity_bundle:node",
            title: "Content type",
            context: Some(("node", "@node.node_route_context:node")),
        },
    ]);
    if facts.vocabularies.is_some() {
        out.push(ConditionUi {
            id: "entity_bundle:taxonomy_term",
            title: "Vocabulary",
            context: Some((
                "taxonomy_term",
                "@taxonomy_term.taxonomy_term_route_context:taxonomy_term",
            )),
        });
    }
    out
}

fn options(items: &[(String, String)]) -> PhpArray {
    let mut o = PhpArray::new();
    for (k, l) in items {
        o.insert(k.as_str(), Value::str(l));
    }
    o
}

/// The keys of a stored list or map (`#default_value` of checkboxes).
fn default_keys(config: &PhpArray, key: &str) -> Value {
    let mut out = PhpArray::new();
    if let Some(Value::Array(a)) = config.get(key) {
        for (_, v) in a.iter() {
            out.push(v.clone());
        }
    }
    Value::Array(out)
}

/// `BlockForm::buildVisibilityInterface()`: `$form['visibility']`.
pub fn build(visibility: &PhpArray, facts: &VisibilityFacts) -> PhpArray {
    let mut form = PhpArray::new();
    form.insert(
        "visibility_tabs",
        Value::Array(arr(&[
            ("#type", Value::str("vertical_tabs")),
            ("#title", t("Visibility", &[])),
            ("#parents", list(&["visibility_tabs"])),
            (
                "#attached",
                Value::Array(arr(&[("library", list(&["block/drupal.block"]))])),
            ),
        ])),
    );
    for c in conditions(facts) {
        let config = match visibility.get(c.id) {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        };
        let negate = config
            .get("negate")
            .is_some_and(|v| !rupal_render::markup::php_empty(v));
        let mut f = PhpArray::new();
        match c.id {
            "response_status" => {
                let mut o = PhpArray::new();
                for (code, label) in [
                    (200, "Success (@status_code)"),
                    (403, "Access denied (@status_code)"),
                    (404, "Page not found (@status_code)"),
                ] {
                    o.insert(
                        ArrayKey::Int(code),
                        t(label, &[("@status_code", Value::Int(code))]),
                    );
                }
                f.insert(
                    "status_codes",
                    Value::Array(arr(&[
                        ("#type", Value::str("checkboxes")),
                        ("#title", t("Response status", &[])),
                        ("#options", Value::Array(o)),
                        ("#default_value", default_keys(&config, "status_codes")),
                        (
                            "#description",
                            t(
                                "Shows the block on pages with any matching response status. If nothing is checked, the block is shown on all pages. Other response statuses are not used.",
                                &[],
                            ),
                        ),
                    ])),
                );
            }
            "request_path" => {
                f.insert(
                    "pages",
                    Value::Array(arr(&[
                        ("#type", Value::str("textarea")),
                        ("#title", t("Pages", &[])),
                        ("#default_value", Value::str(&php::str_of(&config, "pages"))),
                        (
                            "#description",
                            t(
                                "Specify pages by using their paths. Enter one path per line. The '*' character is a wildcard. An example path is %user-wildcard for every user page. %front is the front page.",
                                &[
                                    ("%user-wildcard", Value::str("/user/*")),
                                    ("%front", Value::str("<front>")),
                                ],
                            ),
                        ),
                    ])),
                );
            }
            "user_role" => {
                f.insert(
                    "roles",
                    Value::Array(arr(&[
                        ("#type", Value::str("checkboxes")),
                        ("#title", t("When the user has the following roles", &[])),
                        ("#default_value", default_keys(&config, "roles")),
                        (
                            "#options",
                            Value::Array(options(
                                &facts
                                    .roles
                                    .iter()
                                    .map(|(i, l)| (i.clone(), rupal_component::html::escape(l)))
                                    .collect::<Vec<_>>(),
                            )),
                        ),
                    ])),
                );
            }
            "language" => {
                let languages = facts
                    .languages
                    .as_ref()
                    .map(|l| l.languages.clone())
                    .unwrap_or_default();
                f.insert(
                    "langcodes",
                    Value::Array(arr(&[
                        ("#type", Value::str("checkboxes")),
                        ("#title", t("Language selection", &[])),
                        ("#default_value", default_keys(&config, "langcodes")),
                        ("#options", Value::Array(options(&languages))),
                        (
                            "#description",
                            t(
                                "Select languages to enforce. If none are selected, all languages will be allowed.",
                                &[],
                            ),
                        ),
                    ])),
                );
            }
            _ => {
                let items = if c.id == "entity_bundle:node" {
                    facts.node_types.clone()
                } else {
                    facts.vocabularies.clone().unwrap_or_default()
                };
                f.insert(
                    "bundles",
                    Value::Array(arr(&[
                        ("#title", t(c.title, &[])),
                        ("#type", Value::str("checkboxes")),
                        ("#options", Value::Array(options(&items))),
                        ("#default_value", default_keys(&config, "bundles")),
                    ])),
                );
            }
        }
        // ConditionPluginBase::buildConfigurationForm(): context mapping
        // (one matching context: a value) and negate.
        let mut mapping = PhpArray::new();
        if c.id == "language" {
            language_context_element(&mut mapping, &config, facts);
        }
        if let Some((slot, context)) = c.context {
            mapping.insert("#tree", Value::Bool(true));
            mapping.insert(
                slot,
                Value::Array(arr(&[
                    ("#type", Value::str("value")),
                    ("#value", Value::str(context)),
                ])),
            );
        }
        f.insert("context_mapping", Value::Array(mapping));
        let negate_el = match c.id {
            "request_path" => arr(&[
                ("#type", Value::str("radios")),
                ("#title", t("Negate the condition", &[])),
                ("#default_value", Value::Int(i64::from(negate))),
                ("#title_display", Value::str("invisible")),
                (
                    "#options",
                    Value::Array({
                        let mut o = PhpArray::new();
                        o.push(t("Show for the listed pages", &[]));
                        o.push(t("Hide for the listed pages", &[]));
                        o
                    }),
                ),
            ]),
            "entity_bundle:taxonomy_term" => arr(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Negate the condition", &[])),
                ("#default_value", Value::Bool(negate)),
            ]),
            // $disable_negation: a value element.
            _ => arr(&[
                ("#type", Value::str("value")),
                ("#title", t("Negate the condition", &[])),
                ("#default_value", Value::Bool(negate)),
                ("#value", Value::Bool(negate)),
            ]),
        };
        f.insert("negate", Value::Array(negate_el));
        f.insert("#type", Value::str("details"));
        f.insert("#title", t(c.title, &[]));
        f.insert("#group", Value::str("visibility_tabs"));
        form.insert(c.id, Value::Array(f));
    }
    form
}

/// `addContextAssignmentElement()` of the `language` slot: a value for one
/// language context, a required select for more (the configurable
/// language types).
fn language_context_element(mapping: &mut PhpArray, config: &PhpArray, facts: &VisibilityFacts) {
    let contexts = facts
        .languages
        .as_ref()
        .map(|l| l.contexts.clone())
        .unwrap_or_default();
    match contexts.as_slice() {
        [] => {}
        [(id, _)] => {
            mapping.insert("#tree", Value::Bool(true));
            mapping.insert(
                "language",
                Value::Array(arr(&[
                    ("#type", Value::str("value")),
                    ("#value", Value::str(id)),
                ])),
            );
        }
        many => {
            mapping.insert("#tree", Value::Bool(true));
            let mut o = PhpArray::new();
            for (id, label) in many {
                o.insert(id.as_str(), t(label, &[]));
            }
            let default = match config.get("context_mapping") {
                Some(Value::Array(m)) => m.get("language").map(php::to_str).unwrap_or_default(),
                _ => String::new(),
            };
            mapping.insert(
                "language",
                Value::Array(arr(&[
                    ("#title", t("Language", &[])),
                    ("#type", Value::str("select")),
                    ("#options", Value::Array(o)),
                    ("#required", Value::Bool(true)),
                    ("#default_value", Value::str(&default)),
                    ("#description", Value::Null),
                ])),
            );
        }
    }
}

/// A checkboxes value: the checked keys (`array_filter()`).
fn checked(v: Option<&Value>) -> Vec<Value> {
    let mut out = Vec::new();
    if let Some(Value::Array(a)) = v {
        for (_, x) in a.iter() {
            if !rupal_render::markup::php_empty(x) {
                out.push(x.clone());
            }
        }
    }
    out
}

/// `submitVisibility()` + `ConditionPluginCollection::getConfiguration()`:
/// the stored `visibility` (conditions equal to their defaults are left
/// out; keys in the config schema order: `id`, `negate`,
/// `context_mapping`, then the plugin's settings) and the modules and
/// config the conditions depend on. `old` is the stored visibility: its
/// conditions keep their place, the form's new ones follow, and the ones
/// the form does not show stay as they are.
pub fn submit(
    values: &PhpArray,
    old: &PhpArray,
    facts: &VisibilityFacts,
) -> (PhpArray, Vec<String>, Vec<String>) {
    let mut submitted = PhpArray::new();
    let shown = conditions(facts);
    for c in &shown {
        let Some(Value::Array(v)) = values.get(c.id) else {
            continue;
        };
        let negate = v
            .get("negate")
            .is_some_and(|x| !rupal_render::markup::php_empty(x));
        let mut context = c.context.map(|(slot, id)| (slot, id.to_owned()));
        let (key, setting, is_default) = match c.id {
            "response_status" => {
                let mut codes = PhpArray::new();
                for x in checked(v.get("status_codes")) {
                    let code = php::to_str(&x).parse::<i64>().map_or(x, Value::Int);
                    codes.push(code);
                }
                let empty = codes.is_empty();
                ("status_codes", Value::Array(codes), empty)
            }
            "request_path" => {
                let pages = v.get("pages").map(php::to_str).unwrap_or_default();
                let empty = pages.is_empty();
                ("pages", Value::str(&pages), empty)
            }
            "user_role" | "entity_bundle:node" | "entity_bundle:taxonomy_term" | "language" => {
                let field = match c.id {
                    "user_role" => "roles",
                    "language" => "langcodes",
                    _ => "bundles",
                };
                let mut map = PhpArray::new();
                for x in checked(v.get(field)) {
                    let k = php::to_str(&x);
                    map.insert(k.as_str(), Value::str(&k));
                }
                if c.id == "language" {
                    // setContextMapping() of the submitted `context_mapping`.
                    context = match v.get("context_mapping") {
                        Some(Value::Array(m)) => m
                            .get("language")
                            .map(|x| ("language", php::to_str(x)))
                            .filter(|(_, x)| !x.is_empty()),
                        _ => None,
                    };
                }
                let empty = map.is_empty();
                (field, Value::Array(map), empty)
            }
            _ => continue,
        };
        if is_default && !negate {
            continue;
        }
        let mut cfg = PhpArray::new();
        cfg.insert("id", Value::str(c.id));
        cfg.insert("negate", Value::Bool(negate));
        if let Some((slot, context)) = context {
            cfg.insert(
                "context_mapping",
                Value::Array(arr(&[(slot, Value::str(&context))])),
            );
        }
        cfg.insert(key, setting);
        submitted.insert(c.id, Value::Array(cfg));
    }
    // The plugin collection's order: the stored conditions first.
    let mut out = PhpArray::new();
    for (id, config) in old.iter() {
        let id = php::key_str(id);
        if shown.iter().any(|c| c.id == id) {
            if let Some(v) = submitted.get(id.as_str()) {
                out.insert(id.as_str(), v.clone());
            }
        } else {
            out.insert(id.as_str(), config.clone());
        }
    }
    for (id, v) in submitted.iter() {
        if !out.contains_key(id.clone()) {
            out.insert(id.clone(), v.clone());
        }
    }
    let (modules, config_deps) = dependencies(&out);
    (out, modules, config_deps)
}

/// The modules and config that the stored conditions depend on
/// (`Block::calculateDependencies()` of the visibility conditions:
/// `getPluginDependencies()`, the provider of each plugin).
fn dependencies(visibility: &PhpArray) -> (Vec<String>, Vec<String>) {
    let mut modules = Vec::new();
    let config = Vec::new();
    for (id, _) in visibility.iter() {
        let id = php::key_str(id);
        match id.as_str() {
            "request_path" | "response_status" => modules.push("system".to_owned()),
            "user_role" => modules.push("user".to_owned()),
            "language" => modules.push("language".to_owned()),
            // The `EntityBundle` deriver's provider is the entity type's
            // module; the plugin has no config dependencies (PHP's block
            // config on the scratch site: `module: [node]`).
            other => {
                if let Some(t) = other
                    .strip_prefix("entity_bundle:")
                    .and_then(rupal_entity::entity_type::entity_type)
                {
                    modules.push(t.provider.to_owned());
                }
            }
        }
    }
    (modules, config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_path_is_stored_in_schema_order_and_defaults_are_dropped() {
        let facts = VisibilityFacts::default();
        let mut values = PhpArray::new();
        values.insert(
            "request_path",
            Value::Array(arr(&[
                ("pages", Value::str("/node/1")),
                ("negate", Value::str("0")),
            ])),
        );
        values.insert(
            "user_role",
            Value::Array(arr(&[
                ("roles", Value::Array(arr(&[("editor", Value::Int(0))]))),
                ("negate", Value::Bool(false)),
            ])),
        );
        let (vis, modules, config) = submit(&values, &PhpArray::new(), &facts);
        assert_eq!(vis.len(), 1);
        let rp = vis
            .get("request_path")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let keys: Vec<String> = rp.iter().map(|(k, _)| php::key_str(k)).collect();
        assert_eq!(keys, ["id", "negate", "pages"]);
        assert_eq!(rp.get("negate"), Some(&Value::Bool(false)));
        assert_eq!(modules, ["system"]);
        assert!(config.is_empty());
    }
}
