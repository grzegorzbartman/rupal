//! `PermissionHandler::getPermissions()` (the `user.permissions` service): the declared permissions of the enabled modules
//! (`rupal-extension`) and the permission callbacks of node, media,
//! taxonomy, block_content, filter, field_ui, content_moderation and
//! layout_builder (node displays), each with its provider, title (the
//! untranslated string and its arguments), description, `restrict access`,
//! warning and dependencies, sorted like `sortPermissions()`.
//!
//! The callbacks of content_translation (`translate <bundle> <type>`,
//! `translate <type>`) and rest (`restful <method> <plugin>`) are here; [`unported_callbacks`] stays for callers that must
//! know every permission (it names no module now).
//!
//! PHP sorts by the provider's display name, then by the title:
//! `TranslatableMarkup` objects compare the untranslated string first, then
//! the arguments, so a module's generated permissions (strings starting with
//! `%`) come before its static ones.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use rupal_php_compat::{PhpArray, Value};

/// One permission definition.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PermissionDef {
    /// The machine name (`administer nodes`).
    pub name: String,
    /// The module that provides it.
    pub provider: String,
    /// The provider's display name (`Node`).
    pub provider_name: String,
    /// The untranslated title (`%type_name: Create new content`).
    pub title: String,
    /// The title's placeholders and values, in order.
    pub title_args: Vec<(String, String)>,
    /// The untranslated description (may hold HTML) and its placeholders.
    pub description: Option<(String, Vec<(String, String)>)>,
    /// `restrict access`.
    pub restrict_access: bool,
    /// An explicit `warning` (layout_builder).
    pub warning: Option<(String, Vec<(String, String)>)>,
    /// `dependencies` (`config` → names, `module` → names).
    pub dependencies: Vec<(String, Vec<String>)>,
}

impl PermissionDef {
    /// The title as markup (translated, placeholders formatted).
    #[must_use]
    pub fn title_markup(&self) -> String {
        format_markup(&self.title, &self.title_args)
    }

    /// The title as plain text.
    #[must_use]
    pub fn title_text(&self) -> String {
        let mut t = rupal_string_translation::translate(&self.title, "").into_owned();
        for (k, v) in &self.title_args {
            t = t.replace(k.as_str(), v);
        }
        t
    }

    /// The description as markup.
    #[must_use]
    pub fn description_markup(&self) -> String {
        self.description
            .as_ref()
            .map(|(d, args)| format_markup(d, args))
            .unwrap_or_default()
    }

    /// The warning: the explicit one, else "Warning: Give to trusted roles
    /// only; this permission has security implications." for `restrict
    /// access` permissions.
    #[must_use]
    pub fn warning_markup(&self) -> String {
        match &self.warning {
            Some((w, args)) => format_markup(w, args),
            None if self.restrict_access => format_markup(
                "Warning: Give to trusted roles only; this permission has security implications.",
                &[],
            ),
            None => String::new(),
        }
    }
}

fn format_markup(template: &str, args: &[(String, String)]) -> String {
    let args: Vec<(&str, Value)> = args
        .iter()
        .map(|(k, v)| (k.as_str(), Value::str(v)))
        .collect();
    rupal_form::php::to_str(&rupal_form::php::t(template, &args))
}

/// The config objects that the permission callbacks read: `node.type.*`,
/// `media.type.*`, `taxonomy.vocabulary.*`, `block_content.type.*`,
/// `filter.format.*`, `filter.settings`, `workflows.workflow.*` and
/// `core.entity_view_display.*`.
pub const CONFIG_PREFIXES: [&str; 10] = [
    "node.type.",
    "media.type.",
    "taxonomy.vocabulary.",
    "block_content.type.",
    "filter.format.",
    "filter.settings",
    "workflows.workflow.",
    "core.entity_view_display.",
    // content_translation and rest.
    "language.content_settings.",
    "rest.resource.",
];

/// A bundle config prefix and its label key.
type BundleInfo = (&'static str, &'static str);

/// The translatable core content entity types: ID, provider, singular
/// label and, for `permission_granularity: bundle`, the bundle config
/// prefix and its label key.
const TRANSLATABLE: &[(&str, &str, &str, Option<BundleInfo>)] = &[
    ("block_content", "block_content", "content block", None),
    ("comment", "comment", "comment", None),
    ("file", "file", "file", None),
    (
        "media",
        "media",
        "media item",
        Some(("media.type.", "label")),
    ),
    (
        "menu_link_content",
        "menu_link_content",
        "custom menu link",
        None,
    ),
    ("node", "node", "content item", Some(("node.type.", "name"))),
    ("path_alias", "path_alias", "URL alias", None),
    (
        "taxonomy_term",
        "taxonomy",
        "taxonomy term",
        Some(("taxonomy.vocabulary.", "name")),
    ),
    ("user", "user", "user", None),
];

/// The enabled modules whose permission callbacks are not ported (none
/// since content_translation and rest are; a REST
/// resource plugin other than the entity resources, `dblog` and
/// `user_registration` gives no permissions here).
#[must_use]
pub fn unported_callbacks(modules: &[String]) -> Vec<String> {
    let _ = modules;
    Vec::new()
}

fn text(v: Option<&Value>) -> String {
    v.map(rupal_form::php::to_str).unwrap_or_default()
}

/// The config entities of a prefix as `(id, name, values)`, sorted by ID.
fn bundles<'a>(
    config: &'a BTreeMap<String, PhpArray>,
    prefix: &'a str,
) -> impl Iterator<Item = (&'a str, &'a String, &'a PhpArray)> + 'a {
    config
        .range(prefix.to_owned()..)
        .take_while(move |(k, _)| k.starts_with(prefix))
        .map(move |(k, v)| (&k[prefix.len()..], k, v))
}

fn def(
    name: String,
    title: &str,
    args: &[(&str, &str)],
    description: Option<&str>,
    dependencies: Vec<(String, Vec<String>)>,
) -> PermissionDef {
    PermissionDef {
        name,
        title: title.into(),
        title_args: args
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
        description: description.map(|d| (d.to_owned(), Vec::new())),
        dependencies,
        ..PermissionDef::default()
    }
}

/// The content entity types with a Field UI base route: (ID, label,
/// provider).
const FIELD_UI_TYPES: [(&str, &str, &str); 7] = [
    ("block_content", "Content block", "block_content"),
    ("comment", "Comment", "comment"),
    ("contact_message", "Contact message", "contact"),
    ("media", "Media", "media"),
    ("node", "Content", "node"),
    ("taxonomy_term", "Taxonomy term", "taxonomy"),
    ("user", "User", "user"),
];

/// The generated permissions of one module's callbacks.
fn generated(
    module: &str,
    modules: &[String],
    config: &BTreeMap<String, PhpArray>,
) -> Vec<PermissionDef> {
    let mut out = Vec::new();
    let config_dep = |name: &str| vec![("config".to_owned(), vec![name.to_owned()])];
    match module {
        "node" => {
            for (id, name, t) in bundles(config, "node.type.") {
                let label = text(t.get("name"));
                let a = [("%type_name", label.as_str())];
                for (perm, title, description) in [
                    ("create {} content", "%type_name: Create new content", None),
                    (
                        "edit own {} content",
                        "%type_name: Edit own content",
                        Some(
                            "Note that anonymous users with this permission are able to edit any content created by any anonymous user.",
                        ),
                    ),
                    ("edit any {} content", "%type_name: Edit any content", None),
                    (
                        "delete own {} content",
                        "%type_name: Delete own content",
                        Some(
                            "Note that anonymous users with this permission are able to delete any content created by any anonymous user.",
                        ),
                    ),
                    (
                        "delete any {} content",
                        "%type_name: Delete any content",
                        None,
                    ),
                    (
                        "view {} revisions",
                        "%type_name: View revisions",
                        Some(
                            "To view a revision, you also need permission to view the content item.",
                        ),
                    ),
                    (
                        "revert {} revisions",
                        "%type_name: Revert revisions",
                        Some(
                            "To revert a revision, you also need permission to edit the content item.",
                        ),
                    ),
                    (
                        "delete {} revisions",
                        "%type_name: Delete revisions",
                        Some(
                            "To delete a revision, you also need permission to delete the content item.",
                        ),
                    ),
                ] {
                    out.push(def(
                        perm.replace("{}", id),
                        title,
                        &a,
                        description,
                        config_dep(name),
                    ));
                }
            }
        }
        "media" => {
            for (id, name, t) in bundles(config, "media.type.") {
                let label = text(t.get("label"));
                let a = [("%type_name", label.as_str())];
                for (perm, title) in [
                    ("create {} media", "%type_name: Create new media"),
                    ("edit own {} media", "%type_name: Edit own media"),
                    ("edit any {} media", "%type_name: Edit any media"),
                    ("delete own {} media", "%type_name: Delete own media"),
                    ("delete any {} media", "%type_name: Delete any media"),
                    (
                        "view any {} media revisions",
                        "%type_name: View any media revision pages",
                    ),
                    (
                        "revert any {} media revisions",
                        "Revert %type_name: Revert media revisions",
                    ),
                    (
                        "delete any {} media revisions",
                        "Delete %type_name: Delete media revisions",
                    ),
                ] {
                    out.push(def(
                        perm.replace("{}", id),
                        title,
                        &a,
                        None,
                        config_dep(name),
                    ));
                }
            }
        }
        "taxonomy" => {
            for (id, name, v) in bundles(config, "taxonomy.vocabulary.") {
                let label = text(v.get("name"));
                let a = [("%vocabulary", label.as_str())];
                for (perm, title, description) in [
                    ("create terms in {}", "%vocabulary: Create terms", None),
                    ("delete terms in {}", "%vocabulary: Delete terms", None),
                    ("edit terms in {}", "%vocabulary: Edit terms", None),
                    (
                        "view term revisions in {}",
                        "%vocabulary: View term revisions",
                        None,
                    ),
                    (
                        "revert term revisions in {}",
                        "%vocabulary: Revert term revisions",
                        Some(
                            "To revert a revision you also need permission to edit the taxonomy term.",
                        ),
                    ),
                    (
                        "delete term revisions in {}",
                        "%vocabulary: Delete term revisions",
                        Some(
                            "To delete a revision you also need permission to delete the taxonomy term.",
                        ),
                    ),
                ] {
                    out.push(def(
                        perm.replace("{}", id),
                        title,
                        &a,
                        description,
                        config_dep(name),
                    ));
                }
            }
        }
        "block_content" => {
            for (id, name, t) in bundles(config, "block_content.type.") {
                let label = text(t.get("label"));
                let a = [("%type_name", label.as_str())];
                for (perm, title) in [
                    (
                        "create {} block content",
                        "%type_name: Create new content block",
                    ),
                    (
                        "edit any {} block content",
                        "%type_name: Edit content block",
                    ),
                    (
                        "delete any {} block content",
                        "%type_name: Delete content block",
                    ),
                    (
                        "view any {} block content history",
                        "%type_name: View content block history pages",
                    ),
                    (
                        "revert any {} block content revisions",
                        "%type_name: Revert content block revisions",
                    ),
                    (
                        "delete any {} block content revisions",
                        "%type_name: Delete content block revisions",
                    ),
                ] {
                    out.push(def(
                        perm.replace("{}", id),
                        title,
                        &a,
                        None,
                        config_dep(name),
                    ));
                }
            }
        }
        "filter" => {
            // FilterPermissions::permissions(): enabled formats with a
            // permission (not the fallback format), in sort order.
            let fallback = config
                .get("filter.settings")
                .map(|s| text(s.get("fallback_format")))
                .unwrap_or_else(|| "plain_text".into());
            let mut formats: Vec<(&str, &String, &PhpArray)> = bundles(config, "filter.format.")
                .filter(|(id, _, f)| {
                    *id != fallback
                        && matches!(f.get("status"), Some(Value::Bool(true) | Value::Int(1)))
                })
                .collect();
            formats.sort_by(|a, b| {
                let w = |f: &PhpArray| f.get("weight").and_then(Value::as_int).unwrap_or(0);
                w(a.2).cmp(&w(b.2)).then_with(|| {
                    rupal_config::entity::strnatcasecmp(
                        text(a.2.get("name")).as_bytes(),
                        text(b.2.get("name")).as_bytes(),
                    )
                })
            });
            for (id, name, f) in formats {
                let label = text(f.get("name"));
                let mut d = def(
                    format!("use text format {id}"),
                    "Use the @label text format",
                    &[("@label", label.as_str())],
                    None,
                    config_dep(name),
                );
                d.description = Some((
                    "<em>Warning: This permission may have security implications depending on how the text format is configured.</em>"
                        .into(),
                    Vec::new(),
                ));
                out.push(d);
            }
        }
        "field_ui" => {
            for (entity_type, label, provider) in FIELD_UI_TYPES {
                if !modules.iter().any(|m| m == provider) {
                    continue;
                }
                let deps = vec![("module".to_owned(), vec![provider.to_owned()])];
                let a = [("%entity_label", label)];
                let mut fields = def(
                    format!("administer {entity_type} fields"),
                    "%entity_label: Administer fields",
                    &a,
                    None,
                    deps.clone(),
                );
                fields.restrict_access = true;
                out.push(fields);
                out.push(def(
                    format!("administer {entity_type} form display"),
                    "%entity_label: Administer form display",
                    &a,
                    None,
                    deps.clone(),
                ));
                out.push(def(
                    format!("administer {entity_type} display"),
                    "%entity_label: Administer display",
                    &a,
                    None,
                    deps,
                ));
            }
        }
        "content_moderation" => {
            for (id, name, w) in bundles(config, "workflows.workflow.") {
                if text(w.get("type")) != "content_moderation" {
                    continue;
                }
                let label = text(w.get("label"));
                let settings = w.get("type_settings").and_then(Value::as_array);
                let states = settings
                    .and_then(|s| s.get("states"))
                    .and_then(Value::as_array);
                let state_label = |s: &str| {
                    states
                        .and_then(|st| st.get(s))
                        .and_then(|st| st.as_array())
                        .map(|st| text(st.get("label")))
                        .unwrap_or_else(|| s.to_owned())
                };
                let Some(transitions) = settings
                    .and_then(|s| s.get("transitions"))
                    .and_then(Value::as_array)
                else {
                    continue;
                };
                // Workflow::getTransitions(): sorted by weight, then label.
                let mut sorted: Vec<(String, &PhpArray)> = transitions
                    .iter()
                    .filter_map(|(k, v)| Some((rupal_form::php::key_str(k), v.as_array()?)))
                    .collect();
                sorted.sort_by(|a, b| {
                    let w = |t: &PhpArray| t.get("weight").and_then(Value::as_int).unwrap_or(0);
                    w(a.1).cmp(&w(b.1))
                });
                for (tid, t) in sorted {
                    let from: Vec<String> = t
                        .get("from")
                        .and_then(Value::as_array)
                        .map(|f| f.iter().map(|(_, v)| state_label(&text(Some(v)))).collect())
                        .unwrap_or_default();
                    let to = state_label(&text(t.get("to")));
                    let tlabel = text(t.get("label"));
                    let mut d = def(
                        format!("use {id} transition {tid}"),
                        "%workflow workflow: Use %transition transition.",
                        &[
                            ("%workflow", label.as_str()),
                            ("%transition", tlabel.as_str()),
                        ],
                        None,
                        config_dep(name),
                    );
                    let plural = rupal_string_translation::format_plural(
                        from.len() as f64,
                        "Move content from %from state to %to state.",
                        "Move content from %from states to %to state.",
                        "",
                        None,
                    );
                    d.description = Some((
                        plural,
                        vec![("%from".into(), from.join(", ")), ("%to".into(), to)],
                    ));
                    out.push(d);
                }
            }
        }
        "layout_builder" => {
            // LayoutBuilderOverridesPermissions: the node displays that
            // allow overrides (other entity types' displays: not ported).
            for (_, name, d) in bundles(config, "core.entity_view_display.") {
                let allow = d
                    .get("third_party_settings")
                    .and_then(|t| t.get("layout_builder"))
                    .and_then(|l| l.get("allow_custom"))
                    .is_some_and(|v| matches!(v, Value::Bool(true) | Value::Int(1)));
                if !allow || text(d.get("targetEntityType")) != "node" {
                    continue;
                }
                let bundle = text(d.get("bundle"));
                let bundle_label = config
                    .get(&format!("node.type.{bundle}"))
                    .map(|t| text(t.get("name")))
                    .unwrap_or_else(|| bundle.clone());
                let a = [
                    ("%entity_type", "Content"),
                    ("@entity_type_singular", "content item"),
                    ("@entity_type_plural", "content items"),
                    ("%bundle", bundle_label.as_str()),
                ];
                let mut all = def(
                    format!("configure all {bundle} node layout overrides"),
                    "%entity_type - %bundle: Configure all layout overrides",
                    &a,
                    None,
                    config_dep(name),
                );
                all.warning = Some((
                    "Warning: Allows configuring the layout even if the user cannot edit the @entity_type_singular itself.".into(),
                    vec![("@entity_type_singular".into(), "content item".into())],
                ));
                out.push(all);
                out.push(def(
                    format!("configure editable {bundle} node layout overrides"),
                    "%entity_type - %bundle: Configure layout overrides for @entity_type_plural that the user can edit",
                    &a,
                    None,
                    config_dep(name),
                ));
            }
        }
        "content_translation" => {
            // ContentTranslationPermissions::contentPermissions(): the
            // entity types and bundles whose content language settings
            // enable translation; node, media and taxonomy terms have
            // `permission_granularity: bundle`, the others `entity_type`.
            let mut types_done: Vec<String> = Vec::new();
            for (id, _, settings) in bundles(config, "language.content_settings.") {
                let enabled = settings
                    .get("third_party_settings")
                    .and_then(Value::as_array)
                    .and_then(|t| t.get("content_translation"))
                    .and_then(Value::as_array)
                    .is_some_and(|c| {
                        matches!(c.get("enabled"), Some(Value::Bool(true) | Value::Int(1)))
                    });
                if !enabled {
                    continue;
                }
                let Some((entity_type, bundle)) = id.split_once('.') else {
                    continue;
                };
                let Some((_, provider, singular, bundle_info)) =
                    TRANSLATABLE.iter().find(|(t, ..)| *t == entity_type)
                else {
                    continue;
                };
                if !modules.iter().any(|m| m == provider) {
                    continue;
                }
                match bundle_info {
                    Some((prefix, label_key)) => {
                        let bundle_name = format!("{prefix}{bundle}");
                        let (label, deps) = match config.get(&bundle_name) {
                            Some(b) => (text(b.get(*label_key)), config_dep(&bundle_name)),
                            None => (
                                bundle.to_owned(),
                                vec![("module".to_owned(), vec![(*provider).to_owned()])],
                            ),
                        };
                        out.push(def(
                            format!("translate {bundle} {entity_type}"),
                            "Translate %bundle_label @entity_label",
                            &[
                                ("@entity_label", singular),
                                ("%bundle_label", label.as_str()),
                            ],
                            None,
                            deps,
                        ));
                    }
                    None => {
                        if types_done.iter().any(|t| t == entity_type) {
                            continue;
                        }
                        types_done.push(entity_type.to_owned());
                        out.push(def(
                            format!("translate {entity_type}"),
                            "Translate @entity_label",
                            &[("@entity_label", singular)],
                            None,
                            vec![("module".to_owned(), vec![(*provider).to_owned()])],
                        ));
                    }
                }
            }
        }
        "rest" => {
            // RestPermissions::permissions(): the permissions of the
            // resource plugins of `rest.resource.*` (EntityResource has
            // none; ResourceBase: one per method of the plugin class).
            for (_, name, r) in bundles(config, "rest.resource.") {
                let plugin = text(r.get("plugin_id"));
                let (label, methods): (&str, &[&str]) = match plugin.as_str() {
                    "dblog" => ("Watchdog database log", &["GET"]),
                    "user_registration" => ("User registration", &["POST"]),
                    _ => continue,
                };
                for method in methods {
                    out.push(def(
                        format!("restful {} {plugin}", method.to_lowercase()),
                        "Access @method on %label resource",
                        &[("@method", method), ("%label", label)],
                        None,
                        config_dep(name),
                    ));
                }
            }
        }
        _ => {}
    }
    out
}

/// `getPermissions()`, sorted like `sortPermissions()`.
#[must_use]
pub fn permissions(modules: &[String], config: &BTreeMap<String, PhpArray>) -> Vec<PermissionDef> {
    let mut out: Vec<PermissionDef> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for module in modules {
        let Some(ext) = rupal_extension::find(module) else {
            continue;
        };
        let provider_name = ext.info_str("name").unwrap_or(module).to_owned();
        let declared = ext.permissions.iter().map(|p| PermissionDef {
            name: p.name.to_owned(),
            title: p.title.to_owned(),
            description: p.description.map(|d| (d.to_owned(), Vec::new())),
            restrict_access: p.restrict_access,
            ..PermissionDef::default()
        });
        for mut p in declared.chain(generated(module, modules, config)) {
            // `$all_permissions += ...`: the first definition wins.
            if !seen.insert(p.name.clone()) {
                continue;
            }
            p.provider = module.clone();
            p.provider_name = provider_name.clone();
            out.push(p);
        }
    }
    out.sort_by(|a, b| match a.provider_name.cmp(&b.provider_name) {
        Ordering::Equal => a.title.cmp(&b.title).then_with(|| {
            let va: Vec<&String> = a.title_args.iter().map(|(_, v)| v).collect();
            let vb: Vec<&String> = b.title_args.iter().map(|(_, v)| v).collect();
            va.cmp(&vb)
        }),
        o => o,
    });
    out
}

/// `Role::calculateDependencies()` and `Role::preSave()` on a role's
/// values: permissions that no module defines are removed (PHP logs them),
/// the rest are sorted; `dependencies` are the base dependencies plus each
/// permission's provider and its own dependencies (sorted like
/// `ConfigEntityBase::addDependency()`); `is_admin` defaults to `false`.
pub fn role_pre_save(role: &mut PhpArray, defs: &[PermissionDef]) {
    let by_name: std::collections::HashMap<&str, &PermissionDef> =
        defs.iter().map(|d| (d.name.as_str(), d)).collect();
    let mut granted: Vec<String> = role
        .get("permissions")
        .and_then(Value::as_array)
        .map(|p| p.iter().map(|(_, v)| text(Some(v))).collect())
        .unwrap_or_default();
    granted.retain(|p| by_name.contains_key(p.as_str()));
    granted.sort();
    granted.dedup();
    let mut deps: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for p in &granted {
        let d = by_name[p.as_str()];
        deps.entry("module".into())
            .or_default()
            .push(d.provider.clone());
        for (kind, names) in &d.dependencies {
            deps.entry(kind.clone())
                .or_default()
                .extend(names.iter().cloned());
        }
    }
    let mut dependencies = PhpArray::new();
    // ConfigDependencyManager key order: config, content, module, theme.
    for kind in ["config", "content", "module", "theme"] {
        if let Some(mut names) = deps.remove(kind) {
            // `ConfigEntityBase::addDependency()` skips the provider of the
            // entity type (user) and core.
            if kind == "module" {
                names.retain(|n| n != "user" && n != "core");
            }
            if names.is_empty() {
                continue;
            }
            names.sort();
            names.dedup();
            let mut l = PhpArray::new();
            for n in names {
                l.push(Value::str(&n));
            }
            dependencies.insert(kind, Value::Array(l));
        }
    }
    role.insert("dependencies", Value::Array(dependencies));
    let mut l = PhpArray::new();
    for p in granted {
        l.push(Value::str(&p));
    }
    role.insert("permissions", Value::Array(l));
    if matches!(role.get("is_admin"), None | Some(Value::Null)) {
        role.insert("is_admin", Value::Bool(false));
    }
}

/// The config objects of the permission callbacks ([`CONFIG_PREFIXES`]).
///
/// # Errors
///
/// A config or database error.
pub async fn permission_config(
    conn: &std::sync::Arc<rupal_database::Connection>,
) -> Result<BTreeMap<String, PhpArray>, crate::PageError> {
    let mut out = BTreeMap::new();
    for prefix in CONFIG_PREFIXES {
        if prefix.ends_with('.') {
            for (id, v) in crate::admin_list::config_entities(conn, prefix).await? {
                out.insert(format!("{prefix}{id}"), v);
            }
        } else if let Some(v) = crate::admin_list::config_object(conn, prefix).await? {
            out.insert(prefix.to_owned(), v);
        }
    }
    Ok(out)
}

/// `PermissionHandler::getPermissions()` from the site's current config
/// (for a role save after a config change, like a new text format).
///
/// # Errors
///
/// A config or database error.
pub async fn site_permission_defs(
    conn: &std::sync::Arc<rupal_database::Connection>,
    modules: &[String],
) -> Result<Vec<PermissionDef>, String> {
    let config = permission_config(conn).await.map_err(|e| e.to_string())?;
    Ok(permissions(modules, &config))
}

/// `Role::changePermissions()`: grant the checked permissions (not on an
/// admin role), revoke the unchecked ones.
pub fn change_permissions(role: &mut PhpArray, values: &PhpArray) {
    let is_admin = crate::admin_list::truthy(role.get("is_admin"));
    let mut current: Vec<String> = role
        .get("permissions")
        .and_then(Value::as_array)
        .map(|p| p.iter().map(|(_, v)| text(Some(v))).collect())
        .unwrap_or_default();
    for (k, v) in values.iter() {
        let name = rupal_form::php::key_str(k);
        if crate::admin_list::truthy(Some(v)) {
            if !is_admin && !current.contains(&name) {
                current.push(name);
            }
        } else {
            current.retain(|p| *p != name);
        }
    }
    let mut l = PhpArray::new();
    for p in current {
        l.push(Value::str(&p));
    }
    role.insert("permissions", Value::Array(l));
}

/// `Role::save()`: [`role_pre_save`] with the permission registry, then the
/// config entity save (list tag).
///
/// # Errors
///
/// A config or database error.
pub async fn save_role(
    conn: &rupal_database::Connection,
    mut values: PhpArray,
    defs: &[PermissionDef],
    is_new: bool,
    langcode: &str,
) -> Result<PhpArray, String> {
    role_pre_save(&mut values, defs);
    crate::config_entity::save(conn, "user_role", values, langcode, is_new).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(pairs: &[(&str, &[(&str, Value)])]) -> BTreeMap<String, PhpArray> {
        pairs
            .iter()
            .map(|(k, v)| {
                let mut a = PhpArray::new();
                for (kk, vv) in *v {
                    a.insert(*kk, vv.clone());
                }
                ((*k).to_owned(), a)
            })
            .collect()
    }

    #[test]
    fn content_translation_and_rest_generate_permissions() {
        let modules: Vec<String> = ["node", "user", "content_translation", "rest", "dblog"]
            .map(String::from)
            .to_vec();
        let enabled = |on: bool| {
            let mut ct = PhpArray::new();
            ct.insert("enabled", Value::Bool(on));
            let mut tps = PhpArray::new();
            tps.insert("content_translation", Value::Array(ct));
            Value::Array(tps)
        };
        let config = cfg(&[
            ("node.type.page", &[("name", Value::str("Basic page"))]),
            (
                "language.content_settings.node.page",
                &[("third_party_settings", enabled(true))],
            ),
            (
                "language.content_settings.node.other",
                &[("third_party_settings", enabled(false))],
            ),
            (
                "language.content_settings.user.user",
                &[("third_party_settings", enabled(true))],
            ),
            ("rest.resource.dblog", &[("plugin_id", Value::str("dblog"))]),
            (
                "rest.resource.entity.node",
                &[("plugin_id", Value::str("entity:node"))],
            ),
        ]);
        let p = permissions(&modules, &config);
        let page = p
            .iter()
            .find(|d| d.name == "translate page node")
            .expect("page");
        assert_eq!(page.title_text(), "Translate Basic page content item");
        assert_eq!(
            page.dependencies,
            vec![("config".to_owned(), vec!["node.type.page".to_owned()])]
        );
        assert!(!p.iter().any(|d| d.name == "translate other node"));
        let user = p.iter().find(|d| d.name == "translate user").expect("user");
        assert_eq!(user.title_text(), "Translate user");
        let rest: Vec<&str> = p
            .iter()
            .filter(|d| d.provider == "rest")
            .map(|d| d.name.as_str())
            .collect();
        assert!(rest.contains(&"restful get dblog"));
        assert!(!rest.iter().any(|n| n.contains("entity:node")));
        assert!(unported_callbacks(&modules).is_empty());
    }

    #[test]
    fn node_types_generate_permissions_sorted_before_static_ones() {
        let modules = vec!["system".to_owned(), "node".to_owned(), "user".to_owned()];
        let config = cfg(&[
            ("node.type.page", &[("name", Value::str("Basic page"))]),
            ("node.type.article", &[("name", Value::str("Article"))]),
        ]);
        let p = permissions(&modules, &config);
        let node: Vec<&PermissionDef> = p.iter().filter(|d| d.provider == "node").collect();
        // `%type_name: ...` strings sort before the static titles; the two
        // types by label within one title.
        assert_eq!(node[0].name, "create article content");
        assert_eq!(node[1].name, "create page content");
        assert_eq!(node[0].title_text(), "Article: Create new content");
        assert!(node.iter().any(|d| d.name == "administer nodes"));
        let create = node
            .iter()
            .find(|d| d.name == "create page content")
            .expect("page");
        assert_eq!(
            create.dependencies,
            vec![("config".to_owned(), vec!["node.type.page".to_owned()])]
        );
        // Providers sort by display name: Node, System, User.
        let providers: Vec<&str> = p.iter().map(|d| d.provider.as_str()).collect();
        let first_system = providers
            .iter()
            .position(|x| *x == "system")
            .expect("system");
        let last_node = providers.iter().rposition(|x| *x == "node").expect("node");
        assert!(last_node < first_system);
    }

    #[test]
    fn role_pre_save_sorts_and_computes_dependencies() {
        let modules = vec!["system".to_owned(), "node".to_owned(), "filter".to_owned()];
        let config = cfg(&[
            ("node.type.page", &[("name", Value::str("Basic page"))]),
            (
                "filter.settings",
                &[("fallback_format", Value::str("plain_text"))],
            ),
            (
                "filter.format.basic_html",
                &[
                    ("name", Value::str("Basic HTML")),
                    ("status", Value::Bool(true)),
                ],
            ),
        ]);
        let defs = permissions(&modules, &config);
        let mut role = PhpArray::new();
        let mut perms = PhpArray::new();
        for p in [
            "use text format basic_html",
            "access content",
            "create page content",
            "no such",
        ] {
            perms.push(Value::str(p));
        }
        role.insert("permissions", Value::Array(perms));
        role_pre_save(&mut role, &defs);
        let got: Vec<String> = role
            .get("permissions")
            .and_then(Value::as_array)
            .expect("permissions")
            .iter()
            .map(|(_, v)| text(Some(v)))
            .collect();
        assert_eq!(
            got,
            [
                "access content",
                "create page content",
                "use text format basic_html"
            ]
        );
        let deps = role
            .get("dependencies")
            .and_then(Value::as_array)
            .expect("deps");
        let keys: Vec<String> = deps
            .iter()
            .map(|(k, _)| rupal_form::php::key_str(k))
            .collect();
        assert_eq!(keys, ["config", "module"]);
        let config_deps: Vec<String> = deps
            .get("config")
            .and_then(Value::as_array)
            .expect("config")
            .iter()
            .map(|(_, v)| text(Some(v)))
            .collect();
        assert_eq!(config_deps, ["filter.format.basic_html", "node.type.page"]);
        assert_eq!(role.get("is_admin"), Some(&Value::Bool(false)));
    }
}
