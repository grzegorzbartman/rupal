//! `HelpController`: `helpMain()` (`help.main`, `/admin/help`) and
//! `helpPage()` (`help.page`, `/admin/help/{name}`);
//! `HelpTopicPluginController::viewHelpTopic()` (`help.help_topic`,
//! `/admin/help/topic/{id}`) for Rupal's own topics.

use std::borrow::Cow;

use rupal_page::controller::{Controller, ControllerDefinition, HtmlController, MainContent};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_render::Element;
use rupal_routing::Url;
use rupal_theme::values::url_value;

use crate::topics::{self, LinkTarget};

/// The page renders in one of Rupal's themes.
fn rupal_theme(ctx: &PageContext) -> bool {
    rupal_template::is_rupal_theme(&ctx.theme)
}

/// `t()` without placeholders, as a string.
fn t(source: &str) -> String {
    rupal_string_translation::translate(source, "").into_owned()
}

fn strs(items: &[&str]) -> Value {
    let mut a = PhpArray::new();
    for i in items {
        a.push(Value::str(i));
    }
    Value::Array(a)
}

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn link(title: &str, route: &str, params: &[(&str, &str)]) -> Value {
    let mut p = PhpArray::new();
    for (k, v) in params {
        p.insert(*k, Value::str(v));
    }
    let url = Url::from_route(route, p, PhpArray::new());
    Value::Array(arr(&[
        ("#type", Value::str("link")),
        ("#title", Value::str(title)),
        ("#url", url_value(&url)),
    ]))
}

/// `HookHelpSection::listTopics()`: a link to the help page of each enabled
/// module that implements `hook_help()`, sorted by module name (`ksort()`).
fn module_overviews(ctx: &PageContext) -> Vec<(String, Value)> {
    let mut out: Vec<(String, Value)> = ctx
        .modules
        .iter()
        .filter(|m| crate::implements_help(ctx, m))
        .map(|m| {
            let title = crate::module_name(ctx, m);
            let l = link(&title, "help.page", &[("name", m)]);
            (title, l)
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

fn section(plugin_id: &str, title: &str, description: &str, links: PhpArray, weight: i64) -> Value {
    Value::Array(arr(&[
        ("#theme", Value::str("help_section")),
        ("#plugin_id", Value::str(plugin_id)),
        ("#title", Value::str(title)),
        ("#description", Value::str(description)),
        (
            "#empty",
            Value::str(&t("There is currently nothing in this section.")),
        ),
        ("#links", Value::Array(links)),
        ("#weight", Value::Int(weight)),
    ]))
}

/// `HelpController::helpMain()`.
#[plugin(Controller, id = "Drupal\\help\\Controller\\HelpController.helpMain", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\help\\Controller\\HelpController::helpMain"),
})]
#[derive(Debug)]
pub struct HelpMain;

impl CreatePlugin<Controller> for HelpMain {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for HelpMain {
    fn main_content(&self, ctx: &PageContext) -> Result<MainContent, PageError> {
        // A Rupal theme lists Rupal's own topics; a Drupal theme lists
        // Drupal's topics of the docroot (the legacy path).
        let rupal = rupal_theme(ctx);
        #[cfg(feature = "drupal-themes")]
        let all = if rupal {
            topics::enabled(&ctx.modules)
                .iter()
                .map(|t| t.summary())
                .collect()
        } else {
            crate::legacy::site_topics(ctx)
        };
        // Without the `drupal-themes` feature every page is in a Rupal theme.
        #[cfg(not(feature = "drupal-themes"))]
        let all = topics::enabled(&ctx.modules)
            .iter()
            .map(|t| t.summary())
            .collect();
        let top = topics::top_level(all);
        let mut topic_links = PhpArray::new();
        for t in &top {
            topic_links.push(link(&t.label, "help.help_topic", &[("id", &t.id)]));
        }
        let mut module_links = PhpArray::new();
        for (title, l) in module_overviews(ctx) {
            module_links.insert(title.as_str(), l);
        }
        // HelpSectionManager::getDefinitions(): the sections sorted by
        // weight (the renderer sorts the children by `#weight`).
        let mut out = PhpArray::new();
        out.insert(
            "help_topics",
            section(
                "help_topics",
                &t("Topics"),
                &if rupal {
                    t("Rupal and its installed modules provide these help topics:")
                } else {
                    t("Topics can be provided by modules or themes. Top-level help topics on your site:")
                },
                topic_links,
                -10,
            ),
        );
        out.insert(
            "hook_help",
            section(
                "hook_help",
                &t("Module overviews"),
                &t(
                    "Module overviews are provided by modules. Overviews available for your installed modules:",
                ),
                module_links,
                0,
            ),
        );
        // $cacheability->applyTo($output): user.permissions and the topic
        // plugins' `core.extension` tag.
        let mut cache = arr(&[("contexts", strs(&["user.permissions"]))]);
        if !top.is_empty() {
            cache.insert("tags", strs(&["core.extension"]));
        }
        cache.insert("max-age", Value::Int(-1));
        out.insert("#cache", Value::Array(cache));
        Ok(MainContent {
            parameters: Vec::new(),
            element: Element::from_php(&out)?,
            title: None,
        })
    }
}

/// `HelpController::helpPage()`.
#[plugin(Controller, id = "Drupal\\help\\Controller\\HelpController.helpPage", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\help\\Controller\\HelpController::helpPage"),
})]
#[derive(Debug)]
pub struct HelpPage;

impl CreatePlugin<Controller> for HelpPage {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for HelpPage {
    fn main_content(&self, ctx: &PageContext) -> Result<MainContent, PageError> {
        let name = ctx.request.raw_parameter("name").unwrap_or_default();
        if !crate::implements_help(ctx, name) {
            return Err(PageError::NotFound);
        }
        let module_name = crate::module_name(ctx, name);
        let text = crate::block::invoke_module_help(ctx, name, &format!("help.page.{name}"))?
            .ok_or_else(|| PageError::NotImplemented(format!("hook_help() of module {name}")))?;
        let mut build = PhpArray::new();
        let top = match text.filter(|t| !t.is_empty()) {
            Some(t) => t,
            None => format!(
                "No help is available for module <em class=\"placeholder\">{}</em>.",
                rupal_component::html::escape(&module_name)
            ),
        };
        build.insert("top", Value::Array(arr(&[("#markup", Value::str(&top))])));
        let mut links = PhpArray::new();
        for (title, _, url) in rupal_page::admin_list::module_admin_links(ctx, name)? {
            links.push(Value::Array(arr(&[
                ("url", url_value(&url)),
                ("title", Value::str(&title)),
            ])));
        }
        if rupal_page::admin_list::provides_permissions(name)
            && ctx.account.has_permission("administer permissions")
        {
            let mut p = PhpArray::new();
            p.insert("modules", Value::str(name));
            let url = Url::from_route("user.admin_permissions.module", p, PhpArray::new());
            links.push(Value::Array(arr(&[
                ("url", url_value(&url)),
                (
                    "title",
                    Value::str(&format!("Configure {module_name} permissions")),
                ),
            ])));
        }
        if !links.is_empty() {
            build.insert(
                "links",
                Value::Array(arr(&[
                    ("#theme", Value::str("links__help")),
                    (
                        "#heading",
                        Value::Array(arr(&[
                            ("level", Value::str("h3")),
                            (
                                "text",
                                Value::str(&format!("{module_name} administration pages")),
                            ),
                        ])),
                    ),
                    ("#links", Value::Array(links)),
                ])),
            );
        }
        Ok(MainContent {
            parameters: Vec::new(),
            element: Element::from_php(&build)?,
            title: Some(Value::str(&module_name)),
        })
    }
}

/// The URL of a link target of a Rupal help topic: a route without
/// parameters the user may access, or an enabled topic; `None` for plain
/// text (`help_route_link()`, `help_topic_link()`).
fn topic_link_url(ctx: &PageContext, target: LinkTarget<'_>) -> Option<String> {
    match target {
        LinkTarget::Route(name) => {
            let menu = ctx.menu.as_deref()?;
            let entry = menu.routes.route_by_name(name)?;
            let path = entry.route.path();
            if path.contains('{') {
                return None;
            }
            menu.access
                .check_named_route(name, &PhpArray::new())
                .ok()
                .filter(|allowed| *allowed)?;
            Some(ctx.url_path(path))
        }
        LinkTarget::Topic(id) => topics::find(&ctx.modules, id)
            .map(|t| ctx.url_path(&format!("/admin/help/topic/{}", t.id))),
    }
}

/// `HelpTopicPluginController::viewHelpTopic()` for Rupal's own topics. A
/// page in a Drupal theme answers 501 (Drupal's Twig topics are not ported).
#[plugin(Controller, id = "Drupal\\help\\Controller\\HelpTopicPluginController.viewHelpTopic", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\help\\Controller\\HelpTopicPluginController::viewHelpTopic"),
})]
#[derive(Debug)]
pub struct HelpTopicPage;

impl CreatePlugin<Controller> for HelpTopicPage {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for HelpTopicPage {
    fn main_content(&self, ctx: &PageContext) -> Result<MainContent, PageError> {
        if !rupal_theme(ctx) {
            return Err(PageError::NotImplemented(
                "help topics of a Drupal theme (Twig help_topics)".into(),
            ));
        }
        let id = ctx.request.raw_parameter("id").unwrap_or_default();
        let topic = topics::find(&ctx.modules, id).ok_or(PageError::NotFound)?;
        let body = topics::render_body(topic, &|target| topic_link_url(ctx, target));
        let mut build = PhpArray::new();
        build.insert("#theme", Value::str("help_topic"));
        build.insert(
            "#body",
            Value::Array(arr(&[("#markup", Value::str(&body))])),
        );
        let mut links = PhpArray::new();
        for other in topics::related(&ctx.modules, topic) {
            let url = Url::from_route(
                "help.help_topic",
                arr(&[("id", Value::str(other.id))]),
                PhpArray::new(),
            );
            links.insert(
                other.id,
                Value::Array(arr(&[
                    ("title", Value::str(&t(other.label))),
                    ("url", url_value(&url)),
                ])),
            );
        }
        if !links.is_empty() {
            build.insert(
                "#related",
                Value::Array(arr(&[
                    ("#theme", Value::str("links__related")),
                    (
                        "#heading",
                        Value::Array(arr(&[
                            ("text", Value::str(&t("Related topics"))),
                            ("level", Value::str("h2")),
                        ])),
                    ),
                    ("#links", Value::Array(links)),
                ])),
            );
        }
        // The topics change with the enabled modules.
        build.insert(
            "#cache",
            Value::Array(arr(&[
                ("contexts", strs(&["user.permissions"])),
                ("tags", strs(&["core.extension"])),
            ])),
        );
        let label = t(topic.label);
        Ok(MainContent {
            parameters: Vec::new(),
            element: Element::from_php(&build)?,
            title: Some(Value::str(&label)),
        })
    }
}
