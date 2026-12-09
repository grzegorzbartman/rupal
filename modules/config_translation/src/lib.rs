//! Port of the Drupal core module `config_translation` (`docs/guides/modules/config_translation.md`).
//!
//! - [`MAPPERS`]: the simple config mappers of core (`*.config_translation.yml`
//!   of system and user, `ConfigNamesMapper`).
//! - [`routes_alter`]: `RouteSubscriber`: the overview, add, edit and delete
//!   routes of each mapper whose base route exists.
//! - [`ItemPage`]: `ConfigTranslationController::itemPage()` (the language
//!   table with the operations).
//! - [`TranslationForm`]: `ConfigTranslationAddForm` and
//!   `ConfigTranslationEditForm` (`ConfigTranslationFormBase`, the
//!   `ListElement`, `Textfield` and `Textarea` form elements); a save runs
//!   `LocaleConfigSubscriber::onOverrideChange()`
//!   (`rupal_module_locale::config::LocaleConfigManager::update_locale_storage`).
//!
//! The config entity mappers (views, node types, fields, blocks, ...:
//! `ConfigEntityMapper`, `ConfigFieldMapper`,
//! `rupal_menu::config_translation::CONFIG_ENTITY_MAPPERS`) get their routes
//! (for the "Translate <type>" tabs of `rupal_menu::tasks`) and run on the
//! same pages ([`mapper`]; [`delete`]:
//! `ConfigTranslationDeleteForm`; [`lists`]: the mapper list and the entity
//! lists. Not ported: the contextual links deriver, the `TextFormat` and
//! `PluralVariants` elements.

rupal_hook::module!("config_translation");

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

use async_trait::async_trait;
use rupal_config::DatabaseStorage;
use rupal_config::schema::{NodeId, SchemaRegistry, TypedConfig};
use rupal_form::php::{list, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, ControllerResponse,
    HtmlController,
};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;
use rupal_routing::{Route, RouteDefinition, RouteName, Url};
use rupal_theme::hook_theme::{ExtensionTheme, ThemeHookDef};

pub mod delete;
pub mod lists;
pub mod mapper;

use mapper::{ActiveMapper, active_mapper};

rupal_theme::register_extension_theme!(module "config_translation", registration);

/// `config_translation_theme()`.
#[must_use]
pub fn registration() -> ExtensionTheme {
    ExtensionTheme {
        hooks: vec![
            ThemeHookDef::new("config_translation_manage_form_element")
                .render_element("element")
                .template("config_translation_manage_form_element"),
        ],
        preprocess: Vec::new(),
        registry_alter: None,
    }
}

/// A simple config mapper (`ConfigNamesMapper`) of a
/// `*.config_translation.yml` file.
#[derive(Debug, Clone, Copy)]
pub struct Mapper {
    /// The plugin ID.
    pub id: &'static str,
    /// `title` (translatable).
    pub title: &'static str,
    /// `base_route_name`.
    pub base_route_name: &'static str,
    /// `names`.
    pub names: &'static [&'static str],
}

/// The simple config mappers of Drupal 12.0.0-rc1 core
/// (`system.config_translation.yml`, `user.config_translation.yml`), in
/// discovery order.
pub const MAPPERS: &[Mapper] = &[
    Mapper {
        id: "system.site_maintenance_mode",
        title: "System maintenance",
        base_route_name: "system.site_maintenance_mode",
        names: &["system.maintenance"],
    },
    Mapper {
        id: "system.site_information_settings",
        title: "System information",
        base_route_name: "system.site_information_settings",
        names: &["system.site"],
    },
    Mapper {
        id: "entity.user.admin_form",
        title: "Account settings",
        base_route_name: "entity.user.admin_form",
        names: &["user.settings", "user.mail"],
    },
];

/// The mapper of a plugin ID.
#[must_use]
pub fn mapper(id: &str) -> Option<&'static Mapper> {
    MAPPERS.iter().find(|m| m.id == id)
}

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

const ITEM_PAGE: &str =
    "\\Drupal\\config_translation\\Controller\\ConfigTranslationController::itemPage";
const ADD_FORM: &str = "\\Drupal\\config_translation\\Form\\ConfigTranslationAddForm";
const EDIT_FORM: &str = "\\Drupal\\config_translation\\Form\\ConfigTranslationEditForm";
const DELETE_FORM: &str = "\\Drupal\\config_translation\\Form\\ConfigTranslationDeleteForm";

/// `RouteSubscriber::alterRoutes()`: four routes per mapper.
#[rupal_hook::hook(rupal_page::hooks::RoutesAlter)]
pub fn routes_alter(args: &mut rupal_page::hooks::RoutesAlterArgs<'_>) {
    let simple = MAPPERS.iter().map(|m| {
        (
            m.id.to_owned(),
            m.base_route_name.to_owned(),
            format!("config_translation.item.overview.{}", m.base_route_name),
            None,
        )
    });
    // ConfigEntityMapper / ConfigFieldMapper (`configTranslationInfo()`):
    // the overview route is `getOverviewRouteName()`. Their controllers
    // answer 501.
    let entity = rupal_menu::config_translation::CONFIG_ENTITY_MAPPERS
        .iter()
        .map(|m| {
            (
                m.id.to_owned(),
                m.base_route_name(),
                m.overview_route_name(),
                Some(m.entity_type),
            )
        });
    let mappers: Vec<_> = simple.chain(entity).collect();
    for (plugin_id, base_route_name, overview_route_name, entity_type) in mappers {
        let Some(base) = args.collection.get(&base_route_name) else {
            continue;
        };
        let base_path = base.path().to_owned();
        // `processRoute()` adds the entity's parameter conversion; Rupal
        // keeps the base route's conversion (the converters it lacks would
        // make an anonymous 403 a 501; the pages are not ported).
        let mut options = PhpArray::new();
        if entity_type.is_some()
            && let Some(Value::Array(parameters)) = base.option("parameters")
        {
            options.insert("parameters", Value::Array(parameters.clone()));
        }
        for (kind, suffix, key, handler, access) in [
            (
                "overview",
                "/translate",
                "_controller",
                ITEM_PAGE,
                "_config_translation_overview_access",
            ),
            (
                "add",
                "/translate/{langcode}/add",
                "_form",
                ADD_FORM,
                "_config_translation_form_access",
            ),
            (
                "edit",
                "/translate/{langcode}/edit",
                "_form",
                EDIT_FORM,
                "_config_translation_form_access",
            ),
            (
                "delete",
                "/translate/{langcode}/delete",
                "_form",
                DELETE_FORM,
                "_config_translation_form_access",
            ),
        ] {
            let defaults = arr(&[
                (key, Value::str(handler)),
                ("plugin_id", Value::str(&plugin_id)),
            ]);
            let Ok(route) = Route::new(RouteDefinition {
                path: format!("{base_path}{suffix}"),
                defaults,
                requirements: vec![(access.to_owned(), "TRUE".to_owned())],
                options: options.clone(),
                ..RouteDefinition::default()
            }) else {
                continue;
            };
            let name = if kind == "overview" {
                overview_route_name.clone()
            } else {
                format!("config_translation.item.{kind}.{base_route_name}")
            };
            args.collection.add(RouteName::new(name), route);
        }
    }
}

/// The override of `name` in `langcode` (`language.<langcode>` collection).
async fn override_data(
    conn: &rupal_database::Connection,
    langcode: &str,
    name: &str,
) -> Result<Option<PhpArray>, PageError> {
    Ok(
        match DatabaseStorage::new(conn)
            .read(&format!("language.{langcode}"), name)
            .await
            .map_err(|e| PageError::Setup(e.to_string()))?
        {
            Some(Value::Array(a)) => Some(a),
            Some(_) => Some(PhpArray::new()),
            None => None,
        },
    )
}

fn dialog_attributes() -> Value {
    Value::Array(arr(&[
        ("class", list(&["use-ajax"])),
        ("data-dialog-type", Value::str("modal")),
        (
            "data-dialog-options",
            Value::str(&rupal_page::json::encode(&Value::Array(arr(&[(
                "width",
                Value::Int(880),
            )])))),
        ),
    ]))
}

fn operation(
    title: &str,
    route: &str,
    params: PhpArray,
    attributes: Option<Value>,
    options: PhpArray,
) -> Value {
    let url = Url::from_route(route, params, options);
    let mut item = arr(&[
        ("title", t(title, &[])),
        ("url", rupal_theme::values::url_value(&url)),
    ]);
    if let Some(a) = attributes {
        item.insert("attributes", a);
    }
    Value::Array(item)
}

/// `ConfigTranslationController::itemPage()`.
#[plugin(Controller, id = "Drupal\\config_translation\\Controller\\ConfigTranslationController.itemPage", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\config_translation\\Controller\\ConfigTranslationController::itemPage"),
})]
#[derive(Debug)]
pub struct ItemPage;

impl CreatePlugin<Controller> for ItemPage {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

/// The base route's internal path (`getOverviewPath()` of the destination).
fn overview_path(m: &ActiveMapper, ctx: &PageContext) -> String {
    ctx.request
        .path
        .trim_start_matches('/')
        .split('?')
        .next()
        .map(str::to_owned)
        .filter(|p| p.ends_with("/translate"))
        .unwrap_or_else(|| format!("{}/translate", m.base_route_name))
}

/// `ConfigTranslationOverviewAccess::doCheckAccess()` beyond the permission
/// (checked by the route): the mapper has schema and a translatable
/// element, and its source language is not locked.
pub(crate) fn check_overview_access(
    m: &ActiveMapper,
    schema: &SchemaRegistry,
    languages: &rupal_module_language::language::LanguageList,
) -> Result<(), PageError> {
    let source = m.langcode().unwrap_or_else(|| "en".to_owned());
    let locked = languages.get(&source).is_some_and(|l| l.locked);
    if !m.has_translatable(schema) || locked {
        return Err(PageError::AccessDenied);
    }
    Ok(())
}

impl HtmlController for ItemPage {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "the config translation overview needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let conn = &request.services.conn;
            let m = active_mapper(ctx, conn).await?;
            let languages =
                rupal_module_language::language::LanguageList::from_config(&ctx.config.objects);
            check_overview_access(&m, site_schema(ctx)?.as_ref(), &languages)?;
            let fctx = rupal_page::form::form_context(ctx, request);
            if languages.configurable().count() == 1 {
                fctx.messenger.add_message(
                    t(
                        "In order to translate configuration, the website must have at least two <a href=\":url\">languages</a>.",
                        &[(
                            ":url",
                            Value::str(&ctx.url_path("/admin/config/regional/language")),
                        )],
                    ),
                    "warning",
                );
            }
            // ConfigMapperLanguageException: the objects have different
            // language codes; only the source row keeps its operations.
            let (original, operations_access) = match m.langcode() {
                Some(code) => (code, true),
                None => {
                    let items: Vec<String> = m
                        .names
                        .iter()
                        .map(|n| {
                            rupal_form::php::to_str(&t(
                                "@name: @langcode",
                                &[
                                    ("@name", Value::str(n)),
                                    ("@langcode", Value::str(&m.langcode_of(n))),
                                ],
                            ))
                        })
                        .collect();
                    let list: String = items.iter().map(|i| format!("<li>{i}</li>")).collect();
                    fctx.messenger.add_message(
                        Value::str(&format!(
                            "{}<ul>{list}</ul>",
                            rupal_form::php::to_str(&t(
                                "The configuration objects have different language codes so they cannot be translated:",
                                &[]
                            ))
                        )),
                        "warning",
                    );
                    ("und".to_owned(), false)
                }
            };
            let mut rows: Vec<rupal_module_language::language::Language> =
                languages.configurable().cloned().collect();
            if !rows.iter().any(|l| l.id == original) {
                // A dummy language for the listing (`getLanguageName()`).
                let name = languages
                    .get(&original)
                    .map(|l| l.name.clone())
                    .unwrap_or_else(|| original.clone());
                rows.push(rupal_module_language::language::Language {
                    id: original.clone(),
                    name,
                    direction: "ltr".into(),
                    weight: 0,
                    locked: false,
                });
            }
            let mut header = PhpArray::new();
            header.push(t("Language", &[]));
            header.push(t("Operations", &[]));
            let mut table = rupal_form::admin_elements::table_element(
                header,
                PhpArray::new(),
                Value::str(""),
                PhpArray::new(),
                &ctx.theme,
            );
            let mut tags: Vec<String> = Vec::new();
            for language in &rows {
                let langcode = language.id.as_str();
                let mut ops = PhpArray::new();
                let name_markup = if langcode == original {
                    // `checkNamedRoute()` of the base route.
                    let edit_access = ctx
                        .menu
                        .as_ref()
                        .map(|menu| {
                            menu.access
                                .check_named_route(&m.base_route_name, &m.base_params)
                                .unwrap_or(true)
                        })
                        .unwrap_or(true);
                    if edit_access {
                        let mut q = PhpArray::new();
                        q.insert("destination", Value::str(&overview_path(&m, ctx)));
                        ops.insert(
                            "edit",
                            operation(
                                "Edit",
                                &m.base_route_name,
                                m.base_params.clone(),
                                None,
                                arr(&[("query", Value::Array(q))]),
                            ),
                        );
                    }
                    let s = t(
                        "@language (original)",
                        &[("@language", Value::str(&language.name))],
                    );
                    format!("<strong>{}</strong>", rupal_form::php::to_str(&s))
                } else {
                    for n in &m.names {
                        let tag = format!("config:{n}");
                        if !tags.contains(&tag) {
                            tags.push(tag);
                        }
                    }
                    let mut has = false;
                    for n in &m.names {
                        has |= override_data(conn, langcode, n).await?.is_some();
                    }
                    let params = m.langcode_params(langcode);
                    if has {
                        ops.insert(
                            "edit",
                            operation(
                                "Edit",
                                &m.item_route_name("edit"),
                                params.clone(),
                                Some(dialog_attributes()),
                                PhpArray::new(),
                            ),
                        );
                        ops.insert(
                            "delete",
                            operation(
                                "Delete",
                                &m.item_route_name("delete"),
                                params,
                                Some(dialog_attributes()),
                                PhpArray::new(),
                            ),
                        );
                    } else {
                        ops.insert(
                            "add",
                            operation(
                                "Add",
                                &m.item_route_name("add"),
                                params,
                                Some(dialog_attributes()),
                                PhpArray::new(),
                            ),
                        );
                    }
                    language.name.clone()
                };
                let mut row = PhpArray::new();
                row.insert(
                    "language",
                    Value::Array(arr(&[("#markup", Value::str(&name_markup))])),
                );
                row.insert(
                    "operations",
                    Value::Array({
                        let mut el =
                            rupal_form::admin_elements::operations_element(ops, &ctx.theme);
                        el.insert(
                            "#attached",
                            Value::Array(arr(&[(
                                "library",
                                list(&[rupal_template::library_map::core::DRUPAL_DIALOG_AJAX]),
                            )])),
                        );
                        if langcode != original && !operations_access {
                            el.insert("#access", Value::Bool(false));
                        }
                        el
                    }),
                );
                table.insert(langcode, Value::Array(row));
            }
            let mut page = PhpArray::new();
            page.insert("languages", Value::Array(table));
            if !tags.is_empty() {
                page.insert("#cache", Value::Array(arr(&[("tags", list(&tags))])));
            }
            let title = t("Translations for %label", &[("%label", m.title.clone())]);
            Ok(ControllerResponse::Page(Box::new(MainContent {
                element: Element::from_php(&page)?,
                title: Some(title),
                parameters: Vec::new(),
            })))
        })
    }
}

type Registries = Mutex<Vec<(String, Arc<SchemaRegistry>)>>;

fn registries() -> &'static Registries {
    static R: OnceLock<Registries> = OnceLock::new();
    R.get_or_init(|| Mutex::new(Vec::new()))
}

/// The schema of the site of a page (`config.typed`), read once per
/// docroot and extension list.
pub(crate) fn site_schema(ctx: &PageContext) -> Result<Arc<SchemaRegistry>, PageError> {
    let ext = ctx.config.objects.get("core.extension");
    let keys = |k: &str| -> Vec<String> {
        ext.and_then(|e| e.get(k))
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
                    .collect()
            })
            .unwrap_or_default()
    };
    // `core.extension` is not among the page's config objects: the
    // enabled modules come from the page context.
    let modules = if ctx.modules.is_empty() {
        keys("module")
    } else {
        ctx.modules.clone()
    };
    let themes = keys("theme");
    let profile = ext
        .and_then(|e| e.get("profile"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let key = format!(
        "{}|{}|{}",
        profile.as_deref().unwrap_or_default(),
        modules.join(","),
        themes.join(",")
    );
    if let Ok(list) = registries().lock()
        && let Some((_, r)) = list.iter().find(|(k, _)| *k == key)
    {
        return Ok(Arc::clone(r));
    }
    let registry = Arc::new(
        SchemaRegistry::installed(profile.as_deref(), &modules, &themes)
            .map_err(|e| PageError::Setup(format!("config schema: {e}")))?,
    );
    if let Ok(mut list) = registries().lock() {
        list.push((key, Arc::clone(&registry)));
    }
    Ok(registry)
}

/// The form element class of a typed config element
/// (`form_element_class` of `config_translation_config_schema_info_alter()`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FormElementKind {
    List,
    Textfield,
    Textarea,
    /// `DateFormat`: a textfield with the PHP date format description and
    /// the "Displayed as" preview of the translated pattern.
    DateFormat,
    /// A class Rupal does not port (`TextFormat`, `PluralVariants`): left
    /// out of the form.
    Other,
}

fn form_element(tree: &TypedConfig, id: NodeId) -> Option<FormElementKind> {
    let node = tree.node(id);
    let class = node
        .definition
        .get("form_element_class")
        .and_then(Value::as_str)
        .map(|c| c.trim_start_matches('\\').to_owned());
    match class.as_deref() {
        Some("Drupal\\config_translation\\FormElement\\ListElement") => Some(FormElementKind::List),
        Some("Drupal\\config_translation\\FormElement\\Textfield") => {
            Some(FormElementKind::Textfield)
        }
        Some("Drupal\\config_translation\\FormElement\\Textarea") => {
            Some(FormElementKind::Textarea)
        }
        Some("Drupal\\config_translation\\FormElement\\DateFormat") => {
            Some(FormElementKind::DateFormat)
        }
        Some(_) => Some(FormElementKind::Other),
        // A type derived from `mapping` or `sequence` (a config entity's
        // `image.style.*`, `config_entity`, ...) inherits the class that
        // `config_translation_config_schema_info_alter()` gives its base
        // type: PHP merges the definitions of the type chain.
        None if node.class.is_array_element() => Some(FormElementKind::List),
        None => None,
    }
}

fn label_of(tree: &TypedConfig, id: NodeId) -> String {
    tree.node(id)
        .definition
        .get("label")
        .and_then(Value::as_str)
        .filter(|l| !l.is_empty())
        .unwrap_or("n/a")
        .to_owned()
}

fn scalar(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => String::from_utf8_lossy(s).into_owned(),
        Some(Value::Int(i)) => i.to_string(),
        Some(Value::Float(f)) => f.to_string(),
        Some(Value::Bool(true)) => "1".to_owned(),
        _ => String::new(),
    }
}

/// The languages of a form.
struct Languages<'a> {
    source: &'a rupal_module_language::language::Language,
    target: &'a rupal_module_language::language::Language,
    /// `DateFormatter::format(REQUEST_TIME, 'custom', $pattern)` of the page.
    date_preview: Option<&'a (dyn Fn(&str) -> String + Send + Sync)>,
}

/// `FormElementBase::getTranslationBuild()` / `ListElement::getTranslationBuild()`.
fn translation_build(
    tree: &TypedConfig,
    id: NodeId,
    kind: FormElementKind,
    langs: &Languages<'_>,
    (source, translation): (Option<&Value>, Option<&Value>),
    parents: &[String],
    nested: bool,
) -> PhpArray {
    match kind {
        FormElementKind::List => {
            let mut build = PhpArray::new();
            for child in &tree.node(id).children {
                let Some(child_kind) = form_element(tree, *child) else {
                    continue;
                };
                if child_kind == FormElementKind::Other {
                    continue;
                }
                let key = tree.node(*child).name.clone().unwrap_or_default();
                let akey = ArrayKey::php(key.as_bytes());
                let sub_source = source
                    .and_then(Value::as_array)
                    .and_then(|a| a.get(akey.clone()));
                let sub_translation = translation
                    .and_then(Value::as_array)
                    .and_then(|a| a.get(akey.clone()));
                let mut p = parents.to_vec();
                p.push(key.clone());
                let sub = translation_build(
                    tree,
                    *child,
                    child_kind,
                    langs,
                    (sub_source, sub_translation),
                    &p,
                    true,
                );
                if sub.is_empty() {
                    continue;
                }
                let mut entry = PhpArray::new();
                if child_kind == FormElementKind::List {
                    let title = group_title(&label_of(tree, *child), &sub);
                    entry.insert("#type", Value::str("details"));
                    entry.insert("#title", Value::str(&title));
                    entry.insert("#open", Value::Bool(!nested));
                }
                for (k, v) in sub.iter() {
                    if !entry.contains_key(k.clone()) {
                        entry.insert(k.clone(), v.clone());
                    }
                }
                build.insert(akey, Value::Array(entry));
            }
            build
        }
        FormElementKind::Textfield | FormElementKind::Textarea | FormElementKind::DateFormat => {
            let label = t(&label_of(tree, id), &[]);
            let title = |lang: &str| {
                t(
                    "@label <span class=\"visually-hidden\">(@source_language)</span>",
                    &[
                        ("@label", label.clone()),
                        ("@source_language", Value::str(lang)),
                    ],
                )
            };
            let source_text = scalar(source);
            let markup = if source_text.is_empty() || source_text == "0" {
                rupal_form::php::to_str(&t("(Empty)", &[]))
            } else {
                format!(
                    "<span lang=\"{}\">{}</span>",
                    langs.source.id,
                    nl2br(&rupal_component::html::escape(&source_text))
                )
            };
            let mut source_el = arr(&[
                ("#type", Value::str("item")),
                ("#title", title(&langs.source.name)),
                ("#markup", Value::str(&markup)),
            ]);
            let mut sp = vec!["source".to_owned()];
            sp.extend(parents.iter().cloned());
            source_el.insert("#parents", list(&sp));
            let translation_text = translation.map(|v| scalar(Some(v)));
            let mut translation_el = PhpArray::new();
            if matches!(
                kind,
                FormElementKind::Textfield | FormElementKind::DateFormat
            ) {
                translation_el.insert("#type", Value::str("textfield"));
            } else {
                translation_el.insert("#type", Value::str("textarea"));
                let rows = translation_text.as_deref().map_or(1, |s| {
                    let words = s.split_whitespace().count();
                    let by_words = words.div_ceil(5);
                    let by_lines = s.matches('\n').count() + 1;
                    by_words.max(by_lines)
                });
                translation_el.insert("#rows", Value::Int(i64::try_from(rows).unwrap_or(1)));
            }
            translation_el.insert("#title", title(&langs.target.name));
            translation_el.insert(
                "#default_value",
                translation.cloned().unwrap_or(Value::Null),
            );
            if kind == FormElementKind::DateFormat {
                // DateFormat::getTranslationElement(): its keys win over the
                // parent's (`+`), so the `lang` attribute is not set.
                let pattern = translation_text.clone().unwrap_or_default();
                let preview = langs.date_preview.map(|f| f(&pattern)).unwrap_or_default();
                translation_el.insert(
                    "#description",
                    t(
                        "A user-defined date format. See the <a href=\"https://www.php.net/manual/datetime.format.php#refsect1-datetime.format-parameters\">PHP manual</a> for available options.",
                        &[],
                    ),
                );
                translation_el.insert(
                    "#field_suffix",
                    Value::str(&format!(
                        " <small data-drupal-date-formatter=\"preview\">{}</small>",
                        rupal_form::php::to_str(&t(
                            "Displayed as %date_format",
                            &[("%date_format", Value::str(&preview))],
                        ))
                    )),
                );
                translation_el.insert(
                    "#attributes",
                    Value::Array(arr(&[("data-drupal-date-formatter", Value::str("source"))])),
                );
            } else {
                translation_el.insert(
                    "#attributes",
                    Value::Array(arr(&[("lang", Value::str(&langs.target.id))])),
                );
            }
            let mut tp = vec!["translation".to_owned()];
            tp.extend(parents.iter().cloned());
            translation_el.insert("#parents", list(&tp));
            arr(&[
                (
                    "#theme",
                    Value::str("config_translation_manage_form_element"),
                ),
                ("source", Value::Array(source_el)),
                ("translation", Value::Array(translation_el)),
            ])
        }
        FormElementKind::Other => PhpArray::new(),
    }
}

/// PHP `nl2br()`.
fn nl2br(s: &str) -> String {
    s.replace("\r\n", "<br />\r\n").replace('\n', "<br />\n")
}

/// `ListElement::getGroupTitle()`.
fn group_title(label: &str, build: &PhpArray) -> String {
    let source_markup = |k: &ArrayKey| -> Option<String> {
        build
            .get(k.clone())
            .and_then(Value::as_array)
            .and_then(|e| e.get("source"))
            .and_then(Value::as_array)
            .and_then(|s| s.get("#markup"))
            .map(rupal_form::php::to_str)
    };
    let mut title = source_markup(&ArrayKey::str("title"))
        .or_else(|| source_markup(&ArrayKey::str("label")))
        .unwrap_or_default();
    if title.is_empty() {
        for (k, _) in build.iter() {
            let ks = String::from_utf8_lossy(&k.to_php_string()).into_owned();
            if (ks.contains("title") || ks.contains("label"))
                && let Some(m) = source_markup(k)
            {
                title = m;
                break;
            }
        }
    }
    let label = rupal_form::php::to_str(&t(label, &[]));
    if title.is_empty() {
        label
    } else {
        format!("{} {label}", strip_tags(&title))
    }
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in s.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            c if !inside => out.push(c),
            _ => {}
        }
    }
    out
}

/// Add or edit (`ConfigTranslationAddForm`, `ConfigTranslationEditForm`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormKind {
    /// `config_translation_add_form`.
    Add,
    /// `config_translation_edit_form`.
    Edit,
}

/// `ConfigTranslationFormBase`.
#[derive(Clone)]
pub struct TranslationForm {
    kind: FormKind,
    mapper: ActiveMapper,
    source: rupal_module_language::language::Language,
    target: rupal_module_language::language::Language,
    schema: Arc<SchemaRegistry>,
    /// Active data of each config name.
    base: BTreeMap<String, PhpArray>,
    /// The overrides of the target language.
    overrides: BTreeMap<String, Option<PhpArray>>,
    conn: Arc<rupal_database::Connection>,
    /// The date formats and request time of the page (`DateFormat`'s
    /// preview).
    dates: Arc<(rupal_page::context::PageConfig, i64)>,
}

impl std::fmt::Debug for TranslationForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TranslationForm")
            .field("kind", &self.kind)
            .field("mapper", &self.mapper.plugin_id)
            .finish_non_exhaustive()
    }
}

/// `ListElement::setConfig()` / `FormElementBase::setConfig()`: the override
/// data of the submitted values (a value equal to the base value is left
/// out).
fn set_config(
    tree: &TypedConfig,
    id: NodeId,
    kind: FormElementKind,
    base: Option<&Value>,
    values: Option<&Value>,
    out: &mut PhpArray,
    key: Option<ArrayKey>,
) {
    match kind {
        FormElementKind::List => {
            let mut sub = PhpArray::new();
            for child in &tree.node(id).children {
                let Some(child_kind) = form_element(tree, *child) else {
                    continue;
                };
                if child_kind == FormElementKind::Other {
                    continue;
                }
                let name = tree.node(*child).name.clone().unwrap_or_default();
                let akey = ArrayKey::php(name.as_bytes());
                let b = base
                    .and_then(Value::as_array)
                    .and_then(|a| a.get(akey.clone()));
                let v = values
                    .and_then(Value::as_array)
                    .and_then(|a| a.get(akey.clone()));
                set_config(tree, *child, child_kind, b, v, &mut sub, Some(akey));
            }
            match key {
                Some(k) => {
                    if !sub.is_empty() {
                        out.insert(k, Value::Array(sub));
                    }
                }
                None => {
                    for (k, v) in sub.iter() {
                        out.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        FormElementKind::Textfield | FormElementKind::Textarea | FormElementKind::DateFormat => {
            let Some(k) = key else { return };
            let value = values.cloned().unwrap_or(Value::Null);
            // `$base_config->get($base_key) !== $config_values`.
            let same = match (base, &value) {
                (Some(Value::String(a)), Value::String(b)) => a == b,
                (None | Some(Value::Null), Value::Null) => true,
                _ => false,
            };
            if !same {
                out.insert(k, value);
            }
        }
        FormElementKind::Other => {}
    }
}

#[async_trait]
impl FormInterface for TranslationForm {
    fn form_id(&self) -> String {
        match self.kind {
            FormKind::Add => "config_translation_add_form".into(),
            FormKind::Edit => "config_translation_edit_form".into(),
        }
    }

    fn base_form_id(&self) -> Option<String> {
        Some("config_translation_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let dates = Arc::clone(&self.dates);
        let preview = move |pattern: &str| {
            rupal_page::context::format_date(&dates.0, dates.1, "custom", pattern, "")
        };
        let langs = Languages {
            source: &self.source,
            target: &self.target,
            date_preview: Some(&preview),
        };
        let mut attached = PhpArray::new();
        attached.insert(
            "library",
            list(&["config_translation/drupal.config_translation.admin"]),
        );
        form.insert("#attached", Value::Array(attached));
        let mut names = arr(&[("#type", Value::str("container"))]);
        for name in &self.mapper.names {
            let name = name.as_str();
            let mut container = arr(&[("#type", Value::str("container"))]);
            let base = self.base.get(name).cloned().unwrap_or_default();
            let translated = match self.overrides.get(name) {
                Some(Some(o)) => rupal_component::nested_array::merge_deep_array(
                    &[base.clone(), o.clone()],
                    true,
                ),
                _ => base.clone(),
            };
            let tree = TypedConfig::create_from_name_and_data(
                &self.schema,
                name,
                &Value::Array(base.clone()),
            );
            if let Ok(tree) = tree
                && let Some(kind) = form_element(&tree, tree.root())
            {
                let parents = vec!["config_names".to_owned(), name.to_owned()];
                let build = translation_build(
                    &tree,
                    tree.root(),
                    kind,
                    &langs,
                    (Some(&Value::Array(base)), Some(&Value::Array(translated))),
                    &parents,
                    false,
                );
                for (k, v) in build.iter() {
                    container.insert(k.clone(), v.clone());
                }
            }
            names.insert(name, Value::Array(container));
        }
        form.insert("config_names", Value::Array(names));
        let mut actions = arr(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save translation", &[])),
                ("#button_type", Value::str("primary")),
            ])),
        );
        form.insert("actions", Value::Array(actions));
        let template = match self.kind {
            FormKind::Add => "Add @language translation for %label",
            FormKind::Edit => "Edit @language translation for %label",
        };
        form.insert(
            "#title",
            t(
                template,
                &[
                    ("%label", self.mapper.title.clone()),
                    ("@language", Value::str(&self.target.name)),
                ],
            ),
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let err = |e: String| rupal_form::FormError::Database(e);
        let values = state
            .get_value("translation")
            .and_then(Value::as_array)
            .and_then(|t| t.get("config_names"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let storage = DatabaseStorage::new(&self.conn);
        let collection = format!("language.{}", self.target.id);
        for (name_key, value) in values.iter() {
            let name = String::from_utf8_lossy(&name_key.to_php_string()).into_owned();
            let base = self.base.get(&name).cloned().unwrap_or_default();
            let Ok(tree) = TypedConfig::create_from_name_and_data(
                &self.schema,
                &name,
                &Value::Array(base.clone()),
            ) else {
                continue;
            };
            let Some(kind) = form_element(&tree, tree.root()) else {
                continue;
            };
            // The existing override keeps the keys the form does not show.
            let mut data = self
                .overrides
                .get(&name)
                .cloned()
                .flatten()
                .unwrap_or_default();
            let mut set = PhpArray::new();
            set_config(
                &tree,
                tree.root(),
                kind,
                Some(&Value::Array(base)),
                Some(value),
                &mut set,
                None,
            );
            clear_form_keys(&tree, tree.root(), kind, &mut data);
            data = rupal_component::nested_array::merge_deep_array(&[data, set], true);
            let lang = Value::str(&self.target.name);
            if data.is_empty() {
                storage
                    .delete(&collection, &name)
                    .await
                    .map_err(|e| err(e.to_string()))?;
                ctx.messenger.add_message(
                    t(
                        "@language translation was not added. To add a translation, you must modify the configuration.",
                        &[("@language", lang)],
                    ),
                    "status",
                );
            } else {
                storage
                    .write(&collection, &name, &Value::Array(data.clone()))
                    .await
                    .map_err(|e| err(e.to_string()))?;
                ctx.messenger.add_message(
                    t(
                        "Successfully saved @language translation.",
                        &[("@language", lang)],
                    ),
                    "status",
                );
            }
            rupal_cache::invalidate_tags_now(&self.conn, &[format!("config:{name}")])
                .await
                .map_err(|e| err(e.to_string()))?;
            // LanguageConfigOverrideEvents::SAVE_OVERRIDE / DELETE_OVERRIDE:
            // LocaleConfigSubscriber::onOverrideChange() saves the changed
            // strings as customized `locales_target` translations.
            let reference = self.base.get(&name).cloned().unwrap_or_default();
            let mut locale = rupal_module_locale::config::LocaleConfigManager::load(&self.conn)
                .await
                .map_err(|e| err(e.to_string()))?;
            locale
                .update_locale_storage(&name, &self.target.id, &data, &reference)
                .await
                .map_err(|e| err(e.to_string()))?;
        }
        if self.kind == FormKind::Edit {
            ctx.messenger.add_message(
                t(
                    "Successfully updated @language translation.",
                    &[("@language", Value::str(&self.target.name))],
                ),
                "status",
            );
        }
        state.set_redirect(
            &self.mapper.overview_route_name(),
            self.mapper.base_params.clone(),
        );
        Ok(())
    }
}

/// Removes the keys that the form manages from an override
/// (`LanguageConfigOverride::clear()` of the elements equal to the base).
fn clear_form_keys(tree: &TypedConfig, id: NodeId, kind: FormElementKind, data: &mut PhpArray) {
    if kind != FormElementKind::List {
        return;
    }
    for child in &tree.node(id).children {
        let Some(child_kind) = form_element(tree, *child) else {
            continue;
        };
        if child_kind == FormElementKind::Other {
            continue;
        }
        let name = tree.node(*child).name.clone().unwrap_or_default();
        let akey = ArrayKey::php(name.as_bytes());
        match child_kind {
            FormElementKind::List => {
                if let Some(Value::Array(sub)) = data.get_mut(akey.clone()) {
                    clear_form_keys(tree, *child, child_kind, sub);
                    if sub.is_empty() {
                        data.remove(akey);
                    }
                }
            }
            _ => {
                data.remove(akey);
            }
        }
    }
}

/// The controller of the add and edit routes (`_form`).
#[derive(Debug)]
pub struct FormController(FormKind);

#[plugin(Controller, id = "Drupal\\config_translation\\Form\\ConfigTranslationAddForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\config_translation\\Form\\ConfigTranslationAddForm"),
})]
#[derive(Debug)]
pub struct AddFormController(FormController);

impl CreatePlugin<Controller> for AddFormController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self(FormController(FormKind::Add)))
    }
}

#[plugin(Controller, id = "Drupal\\config_translation\\Form\\ConfigTranslationEditForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\config_translation\\Form\\ConfigTranslationEditForm"),
})]
#[derive(Debug)]
pub struct EditFormController(FormController);

impl CreatePlugin<Controller> for EditFormController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self(FormController(FormKind::Edit)))
    }
}

impl FormController {
    async fn run(
        &self,
        ctx: &PageContext,
        request: &Arc<ControllerRequest>,
    ) -> Result<ControllerResponse, PageError> {
        let conn = Arc::clone(&request.services.conn);
        let m = active_mapper(ctx, &conn).await?;
        let langcode = ctx.request.raw_parameter("langcode").unwrap_or_default();
        let languages =
            rupal_module_language::language::LanguageList::from_config(&ctx.config.objects);
        let schema = site_schema(ctx)?;
        // ConfigTranslationFormAccess: the overview access, one source
        // language, and a configurable target language that is not the
        // source language.
        check_overview_access(&m, &schema, &languages)?;
        let source_code = m.langcode().ok_or(PageError::AccessDenied)?;
        let target = languages
            .configurable_language(langcode)
            .cloned()
            .ok_or(PageError::NotFound)?;
        if target.id == source_code {
            return Err(PageError::AccessDenied);
        }
        let source = languages
            .get(&source_code)
            .cloned()
            .ok_or(PageError::NotFound)?;
        let base = m.data.clone();
        let mut overrides = BTreeMap::new();
        for n in &m.names {
            overrides.insert(n.clone(), override_data(&conn, &target.id, n).await?);
        }
        let form = TranslationForm {
            kind: self.0,
            mapper: m,
            source,
            target,
            schema,
            base,
            overrides,
            conn,
            dates: Arc::new((ctx.config.clone(), request.services.time.request_time())),
        };
        let fctx = rupal_page::form::form_context(ctx, request);
        rupal_page::form::run_form(&form, fctx).await
    }
}

impl HtmlController for AddFormController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "the config translation form needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { self.0.run(ctx, request).await })
    }
}

impl HtmlController for EditFormController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "the config translation form needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { self.0.run(ctx, request).await })
    }
}

/// `ConfigTranslationHooks::help()` of the mapper list (the module help page
/// `help.page.config_translation` is not ported: 501).
#[rupal_hook::hook(rupal_page::help::Help)]
pub fn help(args: &mut rupal_page::help::HelpArgs<'_>) -> rupal_page::help::HelpOutput {
    Ok(match args.route_name {
        "config_translation.mapper_list" => Some(format!(
            "<p>{}</p>",
            rupal_page::help::t(
                "This page lists all configuration items on your site that have translatable text, like your site name, role names, etc.",
                &[],
            )
        )),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The form elements of `system.site` (`ConfigTranslationFormBase`
    /// shows `name` and `slogan`, the `label` elements of the schema).
    #[test]
    fn system_site_form_elements() {
        // The schema declarations of these modules' crates.
        use rupal_module_system as _;
        use rupal_module_user as _;
        let modules: Vec<String> = ["system", "user", "config_translation", "language"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let schema = SchemaRegistry::installed(None, &modules, &[]).unwrap();
        let mut data = PhpArray::new();
        for (k, v) in [
            ("langcode", "en"),
            ("uuid", "x"),
            ("name", "Rupal"),
            ("mail", "a@b.c"),
            ("slogan", ""),
        ] {
            data.insert(k, Value::str(v));
        }
        let mut page = PhpArray::new();
        page.insert(403, Value::str(""));
        page.insert(404, Value::str(""));
        page.insert("front", Value::str("/node"));
        data.insert("page", Value::Array(page));
        data.insert("admin_compact_mode", Value::Bool(false));
        data.insert("weight_select_max", Value::Int(100));
        data.insert("default_langcode", Value::str("en"));
        data.insert("mail_notification", Value::Null);
        let mut core = PhpArray::new();
        core.insert("default_config_hash", Value::str("x"));
        data.insert("_core", Value::Array(core));
        let tree = TypedConfig::create_from_name_and_data(
            &schema,
            "system.site",
            &Value::Array(data.clone()),
        )
        .unwrap();
        assert_eq!(
            form_element(&tree, tree.root()),
            Some(FormElementKind::List)
        );
        let source = rupal_module_language::language::Language {
            id: "en".into(),
            name: "English".into(),
            direction: "ltr".into(),
            weight: 0,
            locked: false,
        };
        let langs = Languages {
            source: &source,
            target: &source,
            date_preview: None,
        };
        let build = translation_build(
            &tree,
            tree.root(),
            FormElementKind::List,
            &langs,
            (Some(&Value::Array(data.clone())), Some(&Value::Array(data))),
            &["config_names".into(), "system.site".into()],
            false,
        );
        let keys: Vec<String> = build
            .iter()
            .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
            .collect();
        assert_eq!(keys, ["name", "slogan"]);
    }

    /// A config entity (`image.style.*`, a `config_entity` with a
    /// `required_label`): PHP's form shows the label (ListElement of the
    /// derived mapping, Textfield of the derived label type).
    #[test]
    fn image_style_form_elements() {
        use rupal_module_image as _;
        use rupal_module_system as _;
        use rupal_module_user as _;
        let modules: Vec<String> = ["system", "user", "image", "config_translation", "language"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let schema = SchemaRegistry::installed(None, &modules, &[]).unwrap();
        let mut data = PhpArray::new();
        for (k, v) in [
            ("uuid", "x"),
            ("langcode", "en"),
            ("name", "large"),
            ("label", "Large (480×480)"),
        ] {
            data.insert(k, Value::str(v));
        }
        data.insert("status", Value::Bool(true));
        data.insert("dependencies", Value::Array(PhpArray::new()));
        data.insert("effects", Value::Array(PhpArray::new()));
        let tree = TypedConfig::create_from_name_and_data(
            &schema,
            "image.style.large",
            &Value::Array(data.clone()),
        )
        .unwrap();
        assert_eq!(
            form_element(&tree, tree.root()),
            Some(FormElementKind::List)
        );
        let source = rupal_module_language::language::Language {
            id: "en".into(),
            name: "English".into(),
            direction: "ltr".into(),
            weight: 0,
            locked: false,
        };
        let langs = Languages {
            source: &source,
            target: &source,
            date_preview: None,
        };
        let build = translation_build(
            &tree,
            tree.root(),
            FormElementKind::List,
            &langs,
            (Some(&Value::Array(data.clone())), Some(&Value::Array(data))),
            &["config_names".into(), "image.style.large".into()],
            false,
        );
        let keys: Vec<String> = build
            .iter()
            .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
            .collect();
        assert_eq!(keys, ["label"]);
    }

    #[test]
    fn group_titles() {
        let mut build = PhpArray::new();
        let mut el = PhpArray::new();
        el.insert(
            "source",
            Value::Array(arr(&[(
                "#markup",
                Value::str("<span lang=\"en\">Content</span>"),
            )])),
        );
        build.insert("label", Value::Array(el));
        assert_eq!(group_title("Display", &build), "Content Display");
        assert_eq!(group_title("Display", &PhpArray::new()), "Display");
    }

    #[test]
    fn nl2br_like_php() {
        assert_eq!(nl2br("a\nb"), "a<br />\nb");
    }
}
