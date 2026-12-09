//! The translation forms of nodes:
//! `ContentTranslationController::add()`/`edit()` and
//! `ContentTranslationFormHooks::formAlter()` with
//! `NodeTranslationHandler::entityFormAlter()` as a typed alter of the node
//! form. The entity builder (outdated flags), the translation-aware save and
//! the delete form of a translation are in `rupal_module_node::translation`.

use std::borrow::Cow;
use std::sync::Arc;

use rupal_database::Value as DbValue;
use rupal_form::FormAlterArgs;
use rupal_form::php::{self, t};
use rupal_module_node::form::NodeForm;
use rupal_module_node::translation::{
    CLUE_PROPERTY, HIDE_PROPERTY, SHARED_ELEMENTS, TRANSLATION_FORM_PROPERTY,
};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, HtmlController,
};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_routing::Url;

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn needs_request() -> PageError {
    PageError::NotImplemented("the translation form needs the request".into())
}

/// The entity types with ported translation forms: node (revision 1) and
/// taxonomy_term (revision 9), block_content and media (revision 10).
fn ported(ctx: &PageContext) -> Result<&str, PageError> {
    let entity_type = ctx.request.route_default("entity_type_id").unwrap_or("");
    if matches!(
        entity_type,
        "node" | "taxonomy_term" | "block_content" | "media"
    ) {
        Ok(entity_type)
    } else {
        Err(PageError::NotImplemented(format!(
            "translation forms of {entity_type}"
        )))
    }
}

/// `ContentTranslationController::add()`.
#[plugin(Controller, id = "Drupal\\content_translation\\Controller\\ContentTranslationController.add", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\content_translation\\Controller\\ContentTranslationController::add"),
})]
#[derive(Debug)]
pub struct AddController;

impl CreatePlugin<Controller> for AddController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for AddController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let entity_type = ported(ctx)?;
            let source = ctx.request.raw_parameter("source").unwrap_or("").to_owned();
            let target = ctx.request.raw_parameter("target").unwrap_or("").to_owned();
            match entity_type {
                "block_content" => {
                    return rupal_module_block_content::form::translation_add_page(
                        ctx, request, &source, &target,
                    )
                    .await;
                }
                "media" => {
                    return rupal_module_media::media_form::translation_add_page(
                        ctx, request, &source, &target,
                    )
                    .await;
                }
                _ => {}
            }
            if entity_type == "taxonomy_term" {
                return rupal_module_taxonomy::term::translation_add_page(
                    ctx, request, &source, &target,
                )
                .await;
            }
            rupal_module_node::form::translation_add_page(ctx, request, &source, &target).await
        })
    }
}

/// `ContentTranslationController::edit()`.
#[plugin(Controller, id = "Drupal\\content_translation\\Controller\\ContentTranslationController.edit", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\content_translation\\Controller\\ContentTranslationController::edit"),
})]
#[derive(Debug)]
pub struct EditController;

impl CreatePlugin<Controller> for EditController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for EditController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(needs_request())
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let entity_type = ported(ctx)?;
            let language = ctx
                .request
                .raw_parameter("language")
                .unwrap_or("")
                .to_owned();
            match entity_type {
                "block_content" => {
                    return rupal_module_block_content::form::translation_edit_page(
                        ctx, request, &language,
                    )
                    .await;
                }
                "media" => {
                    return rupal_module_media::media_form::translation_edit_page(
                        ctx, request, &language,
                    )
                    .await;
                }
                _ => {}
            }
            if entity_type == "taxonomy_term" {
                return rupal_module_taxonomy::term::translation_edit_page(ctx, request, &language)
                    .await;
            }
            rupal_module_node::form::translation_edit_page(ctx, request, &language).await
        })
    }
}

/// `ContentTranslationFormHooks::formAlter()` for node forms:
/// `NodeTranslationHandler::entityFormAlter()` (the title, the source
/// language, the language widget, the delete translation link, the
/// Translation details, the submit label) and the `#multilingual` flags of
/// the field widgets.
#[rupal_hook::hook(rupal_module_node::FormNodeFormAlter)]
pub fn form_node_form_alter(args: &mut FormAlterArgs<'_>) {
    let Some(node_form) = args.form_object::<NodeForm>() else {
        return;
    };
    let Some(facts) = &node_form.translation else {
        return;
    };
    let node = node_form.node();
    let form = &mut *args.form;
    let languages = &node_form.languages;
    let language_name = |lc: &str| {
        languages
            .iter()
            .find(|(id, _)| id == lc)
            .map(|(_, n)| n.clone())
    };
    let form_langcode = facts.form_langcode.as_str();
    let new_translation = facts.new_translation;
    let mut translations = facts.translations.clone();
    if new_translation {
        translations.retain(|l| l != form_langcode);
    }
    let is_translation = new_translation || node.langcode() != facts.original_langcode;
    let has_translations = translations.len() > 1;
    let label = node
        .get_value("title", "value")
        .and_then(DbValue::to_php_string)
        .unwrap_or_default();

    // The page title with the language of the translation.
    if let Some(name) = language_name(form_langcode)
        && (has_translations || new_translation)
    {
        let mut title = t(
            "<em>Edit @type</em> @title",
            &[
                ("@type", Value::str(&node_form.type_label)),
                ("@title", Value::str(&label)),
            ],
        );
        if is_translation {
            let t_args = [
                ("%language", Value::str(&name)),
                ("%title", Value::str(&label)),
                ("@title", title.clone()),
            ];
            title = if new_translation {
                t("Create %language translation of %title", &t_args)
            } else {
                t("@title [%language translation]", &t_args)
            };
        }
        form.insert("#title", title);
    }

    // The source language selector of a new translation.
    if has_translations && new_translation {
        let source = node
            .get_value("content_translation_source", "value")
            .and_then(DbValue::to_php_string)
            .unwrap_or_default();
        let mut options = PhpArray::new();
        for (id, name) in languages {
            if translations.contains(id) {
                options.insert(id.as_str(), Value::str(name));
            }
        }
        form.insert(
            "source_langcode",
            Value::Array(arr(&[
                ("#type", Value::str("details")),
                (
                    "#title",
                    t(
                        "Source language: @language",
                        &[(
                            "@language",
                            Value::str(&language_name(&source).unwrap_or_default()),
                        )],
                    ),
                ),
                ("#tree", Value::Bool(true)),
                ("#weight", Value::Int(-100)),
                ("#multilingual", Value::Bool(true)),
                (
                    "source",
                    Value::Array(arr(&[
                        ("#title", t("Select source language", &[])),
                        ("#title_display", Value::str("invisible")),
                        ("#type", Value::str("select")),
                        ("#default_value", Value::str(&source)),
                        ("#options", Value::Array(options)),
                    ])),
                ),
                (
                    "submit",
                    Value::Array(arr(&[
                        ("#type", Value::str("submit")),
                        ("#value", t("Change", &[])),
                        (
                            "#submit",
                            php::list(&[
                                "Drupal\\content_translation\\ContentTranslationHandler::entityFormSourceChange",
                            ]),
                        ),
                    ])),
                ),
            ])),
        );
    }

    // The language widget: only the languages without a translation on the
    // original form, no access on a translation form.
    if let Some(Value::Array(langcode)) = form.get_mut("langcode")
        && let Some(Value::Array(widget)) = langcode.get_mut("widget")
    {
        if !is_translation
            && has_translations
            && let Some(Value::Array(item)) = widget.get_mut(0)
            && let Some(Value::Array(select)) = item.get_mut("value")
            && select.get("#type").map(php::to_str).as_deref() == Some("language_select")
        {
            let mut options = PhpArray::new();
            for (id, name) in languages {
                if !translations.contains(id) || *id == facts.original_langcode {
                    options.insert(id.as_str(), Value::str(name));
                }
            }
            select.insert("#options", Value::Array(options));
        }
        if is_translation {
            widget.insert("#access", Value::Bool(false));
        }
    }

    if is_translation {
        let actions = php::arr_mut(form, "actions");
        if !new_translation {
            let url = if facts.entity_delete {
                Url::from_route(
                    "entity.node.delete_form",
                    arr(&[("node", node.id().map_or(Value::Null, Value::Int))]),
                    arr(&[
                        ("language", Value::str(form_langcode)),
                        (
                            "query",
                            Value::Array(arr(&[("destination", Value::str(&facts.destination))])),
                        ),
                    ]),
                )
            } else {
                Url::from_route(
                    "entity.node.content_translation_delete",
                    arr(&[
                        ("node", node.id().map_or(Value::Null, Value::Int)),
                        ("language", Value::str(form_langcode)),
                    ]),
                    arr(&[(
                        "query",
                        Value::Array(arr(&[("destination", Value::str(&facts.destination))])),
                    )]),
                )
            };
            actions.insert(
                "delete_translation",
                Value::Array(arr(&[
                    ("#type", Value::str("link")),
                    ("#title", t("Delete translation", &[])),
                    ("#access", Value::Bool(facts.delete || facts.entity_delete)),
                    // PHP reads `$form['actions'][$key]['weight']` (no `#`).
                    ("#weight", Value::Int(100)),
                    ("#url", rupal_theme::values::url_value(&url)),
                    (
                        "#attributes",
                        Value::Array(arr(&[("class", php::list(&["button", "button--danger"]))])),
                    ),
                ])),
            );
        }
        actions.remove("delete");
    }

    // The Translation details.
    let anonymous = facts.anonymous.clone();
    let mut details = arr(&[
        ("#type", Value::str("details")),
        ("#title", t("Translation", &[])),
        ("#tree", Value::Bool(true)),
        ("#weight", Value::Int(10)),
        (
            "#access",
            Value::Bool(if new_translation {
                facts.create
            } else {
                facts.update
            }),
        ),
        ("#multilingual", Value::Bool(true)),
    ]);
    if form.contains_key("advanced") {
        details.insert("#group", Value::str("advanced"));
        details.insert(
            "#attributes",
            Value::Array(arr(&[(
                "class",
                php::list(&["entity-translation-options"]),
            )])),
        );
    }
    // The status checkbox is hidden on node forms (NodeTranslationHandler).
    details.insert(
        "status",
        Value::Array(arr(&[
            ("#type", Value::str("checkbox")),
            ("#title", t("This translation is published", &[])),
            ("#default_value", Value::Bool(true)),
            ("#access", Value::Bool(false)),
        ])),
    );
    let outdated = !new_translation && facts.outdated;
    if facts.moderated {
        details.insert(
            "outdated",
            Value::Array(arr(&[(
                "#markup",
                t(
                    "Translations cannot be flagged as outdated when content is moderated.",
                    &[],
                ),
            )])),
        );
    } else if outdated {
        details.insert(
            "outdated",
            Value::Array(arr(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("This translation needs to be updated", &[])),
                ("#default_value", Value::Bool(true)),
                (
                    "#description",
                    t(
                        "When this option is checked, this translation needs to be updated. Uncheck when the translation is up to date again.",
                        &[],
                    ),
                ),
                ("#access", Value::Bool(true)),
            ])),
        );
        details.insert("#open", Value::Bool(true));
    } else {
        details.insert(
            "retranslate",
            Value::Array(arr(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Flag other translations as outdated", &[])),
                ("#default_value", Value::Bool(false)),
                (
                    "#description",
                    t(
                        "If you made a significant change, which means the other translations should be updated, you can flag all translations of this content as outdated. This will not change any other property of them, like whether they are published or not.",
                        &[],
                    ),
                ),
                ("#access", Value::Bool(true)),
            ])),
        );
    }
    details.insert(
        "uid",
        Value::Array(arr(&[
            ("#type", Value::str("entity_autocomplete")),
            ("#title", t("Authored by", &[])),
            ("#target_type", Value::str("user")),
            ("#default_value", Value::str(&facts.author_label)),
            ("#validate_reference", Value::Bool(false)),
            ("#maxlength", Value::Int(1024)),
            (
                "#description",
                t(
                    "Leave blank for %anonymous.",
                    &[("%anonymous", Value::str(&anonymous))],
                ),
            ),
        ])),
    );
    details.insert(
        "created",
        Value::Array(arr(&[
            ("#type", Value::str("textfield")),
            ("#title", t("Authored on", &[])),
            ("#maxlength", Value::Int(25)),
            (
                "#description",
                t("Leave blank to use the time of form submission.", &[]),
            ),
            ("#default_value", Value::str("")),
            ("#access", Value::Bool(false)),
        ])),
    );
    // NodeTranslationHandler: `$form['content_translation']['name']['#access']`.
    details.insert(
        "name",
        Value::Array(arr(&[("#access", Value::Bool(false))])),
    );
    form.insert("content_translation", Value::Array(details));
    // entityFormSharedElements() (rupal_module_node::translation).
    form.insert(
        TRANSLATION_FORM_PROPERTY,
        Value::Bool(facts.translation_form),
    );
    form.insert(CLUE_PROPERTY, Value::Bool(!facts.affected_only));
    if facts.affected_only && !facts.default_translation {
        let mut hide = PhpArray::new();
        for name in &facts.hidden_fields {
            hide.push(Value::str(name));
        }
        hide.push(Value::str(&facts.original_edit_url));
        form.insert(HIDE_PROPERTY, Value::Array(hide));
    }
    php::push(form, "#process", Value::str(SHARED_ELEMENTS));

    // NodeTranslationHandler: the submit label of a translatable status.
    if !node.is_new()
        && let Some(Value::Array(actions)) = form.get_mut("actions")
        && let Some(Value::Array(submit)) = actions.get_mut("submit")
    {
        let value = submit.get("#value").map(php::to_str).unwrap_or_default();
        submit.insert(
            "#value",
            Value::str(&format!(
                "{value} {}",
                php::to_str(&t("(this translation)", &[]))
            )),
        );
    }

    // formAlter(): the widgets of the fields are multilingual when the field
    // is translatable; the footer always.
    if !node.is_new() {
        let untranslatable = node.untranslatable_fields();
        for (name, _) in node.values() {
            if let Some(Value::Array(el)) = form.get_mut(name.as_str())
                && !el.contains_key("#multilingual")
            {
                el.insert(
                    "#multilingual",
                    Value::Bool(!untranslatable.iter().any(|u| u == name)),
                );
            }
        }
    }
    if let Some(Value::Array(footer)) = form.get_mut("footer") {
        footer.insert("#multilingual", Value::Bool(true));
    }
}
