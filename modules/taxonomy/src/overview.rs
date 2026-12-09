//! `OverviewTerms` (`taxonomy_overview_terms`,
//! `entity.taxonomy_vocabulary.overview_form`): the term tree of a
//! vocabulary with drag weights and parents, its submit (weights and
//! parents of the changed terms) and "Reset to alphabetical".

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_form::php::{self, set, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, MainContent, PageContext, PageError, RequestServices,
};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::tree::{Hierarchy, TreeData, TreeTerm};
use crate::vocabulary::{Vocabulary, route_vocabulary};
use crate::{arr, dialog_attributes, form_err, list, setup, url_value};

/// One row of the current page (`$current_page[$key]`).
#[derive(Debug, Clone)]
struct PageRow {
    key: String,
    term: TreeTerm,
}

/// `OverviewTerms`.
#[derive(Clone)]
pub struct OverviewTermsForm {
    vocabulary: Vocabulary,
    hierarchy: Hierarchy,
    tree: Vec<TreeTerm>,
    rows: Vec<PageRow>,
    delta: i64,
    back_step: i64,
    forward_step: i64,
    page_entries: i64,
    first_tid: Option<i64>,
    may_edit: bool,
    may_create: bool,
    may_delete: bool,
    reset_access: bool,
    destination: String,
    langcode: String,
    theme: String,
    services: RequestServices,
}

impl std::fmt::Debug for OverviewTermsForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("OverviewTermsForm")
    }
}

/// The paging walk of `OverviewTerms::buildForm()`.
struct Paged {
    rows: Vec<PageRow>,
    delta: i64,
    back_step: i64,
    forward_step: i64,
    page_entries: i64,
    total: i64,
}

fn page_rows(tree: &[TreeTerm], page: i64, page_increment: i64) -> Paged {
    let mut page_entries = 0i64;
    let mut before_entries = 0i64;
    let mut after_entries = 0i64;
    let mut root_entries = 0i64;
    let mut back_step: Option<i64> = None;
    let mut forward_step = 0i64;
    let mut delta = 0i64;
    let mut term_deltas: HashMap<i64, i64> = HashMap::new();
    let mut rows: Vec<PageRow> = Vec::new();
    let mut complete_tree = false;
    let mut idx: usize = 0;
    while idx < tree.len() {
        delta += 1;
        if page != 0 && page * page_increment > before_entries && back_step.is_none() {
            before_entries += 1;
            idx += 1;
            continue;
        } else if page_entries > page_increment && complete_tree {
            after_entries += 1;
            idx += 1;
            continue;
        }
        let raw = &tree[idx];
        if raw.depth > 0 && back_step.is_none() {
            // Step back to the root term of this branch.
            let mut steps = 0i64;
            let mut restart = None;
            let mut i = idx;
            while i > 0 {
                i -= 1;
                before_entries -= 1;
                steps += 1;
                if tree[i].depth == 0 {
                    restart = Some(i);
                    break;
                }
            }
            back_step = Some(steps);
            if let Some(r) = restart {
                idx = r;
                continue;
            }
        }
        let bs = back_step.unwrap_or(0);
        if back_step.is_none() {
            back_step = Some(0);
        }
        if page_entries > page_increment + bs && raw.depth == 0 && root_entries > 1 {
            complete_tree = true;
            after_entries += 1;
            idx += 1;
            continue;
        }
        if page_entries >= page_increment + bs {
            forward_step += 1;
        }
        page_entries += 1;
        let d = term_deltas
            .entry(raw.tid)
            .and_modify(|d| *d += 1)
            .or_insert(0);
        let key = format!("tid:{}:{}", raw.tid, d);
        if raw.parents.first() == Some(&0) {
            root_entries += 1;
        }
        // A repeated key replaces the earlier row in PHP's array.
        rows.retain(|r| r.key != key);
        rows.push(PageRow {
            key,
            term: raw.clone(),
        });
        idx += 1;
    }
    Paged {
        rows,
        delta,
        back_step: back_step.unwrap_or(0),
        forward_step,
        page_entries,
        total: before_entries + page_entries + after_entries,
    }
}

impl OverviewTermsForm {
    fn help(&self) -> Value {
        let label = self.vocabulary.label();
        let mut chars = label.chars();
        let capital = match chars.next() {
            Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
            None => String::new(),
        };
        let args = [
            ("%capital_name", Value::str(&capital)),
            ("%name", Value::str(&label)),
        ];
        let text = if self.may_edit {
            match self.hierarchy {
                Hierarchy::Disabled => {
                    "You can reorganize the terms in %capital_name using their drag-and-drop handles, and group terms under a parent term by sliding them under and to the right of the parent."
                }
                Hierarchy::Single => {
                    "%capital_name contains terms grouped under parent terms. You can reorganize the terms in %capital_name using their drag-and-drop handles."
                }
                Hierarchy::Multiple => {
                    "%capital_name contains terms with multiple parents. Drag and drop of terms with multiple parents is not supported, but you can re-enable drag-and-drop support by editing each term to include only a single parent."
                }
            }
        } else {
            match self.hierarchy {
                Hierarchy::Disabled => "%capital_name contains the following terms.",
                Hierarchy::Single => "%capital_name contains terms grouped under parent terms",
                Hierarchy::Multiple => "%capital_name contains terms with multiple parents.",
            }
        };
        t(text, &args)
    }

    /// `TermListBuilder::getOperations()` (`getDefaultOperations()` with
    /// `add-child` and `view`).
    fn operations(&self, term: &TreeTerm) -> PhpArray {
        let tid = Value::Int(term.tid);
        let dest = || {
            arr(&[(
                "query",
                Value::Array(arr(&[("destination", Value::str(&self.destination))])),
            )])
        };
        let with_label = |mut o: PhpArray, verb: &str| {
            o.insert(
                "attributes",
                Value::Array(arr(&[(
                    "aria-label",
                    t(
                        &format!("{verb} @label"),
                        &[("@label", Value::str(&term.name))],
                    ),
                )])),
            );
            o.insert("language", Value::str(&self.langcode));
            o
        };
        let mut ops: Vec<(i64, &str, PhpArray)> = Vec::new();
        if self.may_edit_term() {
            ops.push((
                10,
                "edit",
                arr(&[
                    ("title", t("Edit", &[])),
                    (
                        "url",
                        url_value(
                            "entity.taxonomy_term.edit_form",
                            &[("taxonomy_term", tid.clone())],
                            with_label(dest(), "Edit"),
                        ),
                    ),
                ]),
            ));
        }
        if self.may_create {
            ops.push((
                20,
                "add-child",
                arr(&[
                    ("title", t("Add child", &[])),
                    (
                        "url",
                        url_value(
                            "entity.taxonomy_term.add_form",
                            &[("taxonomy_vocabulary", Value::str(&self.vocabulary.id()))],
                            arr(&[(
                                "query",
                                Value::Array(arr(&[("parent", Value::Int(term.tid))])),
                            )]),
                        ),
                    ),
                ]),
            ));
        }
        if self.may_delete {
            ops.push((
                100,
                "delete",
                arr(&[
                    ("title", t("Delete", &[])),
                    (
                        "url",
                        url_value(
                            "entity.taxonomy_term.delete_form",
                            &[("taxonomy_term", tid.clone())],
                            with_label(dest(), "Delete"),
                        ),
                    ),
                    ("attributes", Value::Array(dialog_attributes(&["use-ajax"]))),
                ]),
            ));
        }
        ops.push((
            101,
            "view",
            arr(&[
                ("title", t("View", &[])),
                (
                    "url",
                    url_value(
                        "entity.taxonomy_term.canonical",
                        &[("taxonomy_term", tid)],
                        with_label(PhpArray::new(), "View"),
                    ),
                ),
            ]),
        ));
        ops.sort_by_key(|(w, _, _)| *w);
        let mut links = PhpArray::new();
        for (_, k, v) in ops {
            links.insert(k, Value::Array(v));
        }
        links
    }

    fn may_edit_term(&self) -> bool {
        self.may_edit
    }
}

#[async_trait]
impl FormInterface for OverviewTermsForm {
    fn form_id(&self) -> String {
        "taxonomy_overview_terms".into()
    }

    fn base_form_id(&self) -> Option<String> {
        Some("taxonomy_vocabulary_form".into())
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        set(&mut form, "#title", Value::str(&self.vocabulary.label()));
        // EntityForm::buildForm(): the vocabulary as a cache dependency.
        let cache = php::arr_mut(&mut form, "#cache");
        php::push(
            cache,
            "tags",
            Value::str(&format!(
                "config:taxonomy.vocabulary.{}",
                self.vocabulary.id()
            )),
        );
        if let Some(tid) = self.first_tid {
            set(&mut form, "#first_tid", Value::Int(tid));
        }
        let mut help = arr(&[
            ("#type", Value::str("container")),
            ("message", Value::Array(arr(&[("#markup", self.help())]))),
        ]);
        let operations_access = self.hierarchy == Hierarchy::Multiple;
        if operations_access {
            help.insert(
                "#attributes",
                Value::Array(arr(&[("class", list(&["messages", "messages--warning"]))])),
            );
        }
        set(&mut form, "help", Value::Array(help));
        let empty = if self.may_create {
            t(
                "No terms available. <a href=\":link\">Add term</a>.",
                &[(
                    ":link",
                    Value::str(&format!(
                        "/admin/structure/taxonomy/manage/{}/add",
                        self.vocabulary.id()
                    )),
                )],
            )
        } else {
            t("No terms available.", &[])
        };
        let mut header = PhpArray::new();
        header.insert("term", t("Name", &[]));
        header.insert("status", t("Status", &[]));
        header.insert("operations", t("Operations", &[]));
        header.insert(
            "weight",
            if operations_access {
                Value::Null
            } else {
                t("Weight", &[])
            },
        );
        let mut table = arr(&[
            ("#type", Value::str("table")),
            ("#empty", empty),
            ("#header", Value::Array(header)),
            (
                "#attributes",
                Value::Array(arr(&[("id", Value::str("taxonomy"))])),
            ),
        ]);
        let parent_fields = self.reset_access && self.tree.len() > 1;
        let count = self.tree.len();
        for (row_position, r) in self.rows.iter().enumerate() {
            let term = &r.term;
            let mut row = PhpArray::new();
            let mut cell = arr(&[
                ("#type", Value::str("link")),
                ("#title", Value::str(&term.name)),
                (
                    "#url",
                    url_value(
                        "entity.taxonomy_term.canonical",
                        &[("taxonomy_term", Value::Int(term.tid))],
                        arr(&[("language", Value::str(&self.langcode))]),
                    ),
                ),
            ]);
            // `$this->renderer->render(['#theme' => 'indentation'])`: the
            // markup of the theme's `indentation.html.twig`.
            cell.insert(
                "#prefix",
                if term.depth > 0 {
                    rupal_render::markup::markup_value(&indentation(&self.theme).repeat(term.depth))
                } else {
                    Value::str("")
                },
            );
            if parent_fields {
                for (k, class, v) in [
                    ("tid", "term-id", Value::Int(term.tid)),
                    (
                        "parent",
                        "term-parent",
                        Value::Int(term.parents.first().copied().unwrap_or(0)),
                    ),
                    (
                        "depth",
                        "term-depth",
                        Value::Int(i64::try_from(term.depth).unwrap_or(0)),
                    ),
                ] {
                    let value_key = if k == "tid" {
                        "#value"
                    } else {
                        "#default_value"
                    };
                    cell.insert(
                        k,
                        Value::Array(arr(&[
                            ("#type", Value::str("hidden")),
                            (value_key, v),
                            (
                                "#attributes",
                                Value::Array(arr(&[("class", list(&[class]))])),
                            ),
                        ])),
                    );
                }
            }
            row.insert("term", Value::Array(cell));
            row.insert(
                "status",
                Value::Array(arr(&[
                    ("#type", Value::str("item")),
                    (
                        "#markup",
                        if term.status {
                            t("Published", &[])
                        } else {
                            t("Unpublished", &[])
                        },
                    ),
                ])),
            );
            let ops = self.operations(term);
            row.insert(
                "operations",
                Value::Array(arr(&[
                    ("#type", Value::str("operations")),
                    ("#links", Value::Array(ops)),
                ])),
            );
            if self.reset_access {
                row.insert(
                    "weight",
                    Value::Array(arr(&[
                        ("#type", Value::str("weight")),
                        ("#delta", Value::Int(self.delta)),
                        ("#title", t("Weight for added term", &[])),
                        ("#title_display", Value::str("invisible")),
                        ("#default_value", Value::Int(term.weight)),
                        (
                            "#attributes",
                            Value::Array(arr(&[("class", list(&["term-weight"]))])),
                        ),
                    ])),
                );
            } else {
                row.insert("weight", Value::Null);
            }
            let mut classes: Vec<&str> = Vec::new();
            if parent_fields {
                classes.push("draggable");
            }
            let pos = i64::try_from(row_position).unwrap_or(0);
            if pos < self.back_step || pos >= self.page_entries - self.forward_step {
                classes.push("taxonomy-term-preview");
            }
            if row_position != 0 && row_position + 1 != count {
                if pos == self.back_step - 1 || pos == self.page_entries - self.forward_step - 1 {
                    classes.push("taxonomy-term-divider-top");
                } else if pos == self.back_step || pos == self.page_entries - self.forward_step {
                    classes.push("taxonomy-term-divider-bottom");
                }
            }
            row.insert(
                "#attributes",
                Value::Array(arr(&[("class", list(&classes))])),
            );
            row.insert("#term", Value::Int(term.tid));
            table.insert(r.key.as_str(), Value::Array(row));
        }
        if self.reset_access {
            let mut drag = PhpArray::new();
            if parent_fields {
                drag.push(Value::Array(arr(&[
                    ("action", Value::str("match")),
                    ("relationship", Value::str("parent")),
                    ("group", Value::str("term-parent")),
                    ("subgroup", Value::str("term-parent")),
                    ("source", Value::str("term-id")),
                    ("hidden", Value::Bool(false)),
                ])));
                drag.push(Value::Array(arr(&[
                    ("action", Value::str("depth")),
                    ("relationship", Value::str("group")),
                    ("group", Value::str("term-depth")),
                    ("hidden", Value::Bool(false)),
                ])));
                let attached = php::arr_mut(&mut table, "#attached");
                php::push(attached, "library", Value::str("taxonomy/drupal.taxonomy"));
                let settings = php::arr_mut(attached, "drupalSettings");
                settings.insert(
                    "taxonomy",
                    Value::Array(arr(&[
                        ("backStep", Value::Int(self.back_step)),
                        ("forwardStep", Value::Int(self.forward_step)),
                    ])),
                );
            }
            drag.push(Value::Array(arr(&[
                ("action", Value::str("order")),
                ("relationship", Value::str("sibling")),
                ("group", Value::str("term-weight")),
            ])));
            table.insert("#tabledrag", Value::Array(drag));
        }
        set(&mut form, "terms", Value::Array(table));
        if self.reset_access && self.tree.len() > 1 {
            let mut actions = arr(&[
                ("#type", Value::str("actions")),
                ("#tree", Value::Bool(false)),
            ]);
            actions.insert(
                "submit",
                Value::Array(arr(&[
                    ("#type", Value::str("submit")),
                    ("#value", t("Save", &[])),
                    ("#button_type", Value::str("primary")),
                ])),
            );
            actions.insert(
                "reset_alphabetical",
                Value::Array(arr(&[
                    ("#type", Value::str("submit")),
                    ("#submit", list(&["::submitReset"])),
                    ("#value", t("Reset to alphabetical", &[])),
                ])),
            );
            set(&mut form, "actions", Value::Array(actions));
        }
        set(
            &mut form,
            "pager_pager",
            Value::Array(arr(&[("#type", Value::str("pager"))])),
        );
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let changed = self.changed_terms(state);
        if changed.is_empty() {
            return Ok(());
        }
        let conn = &self.services.conn;
        let t_def = rupal_entity::entity_type::entity_type("taxonomy_term")
            .ok_or_else(|| form_err("no taxonomy_term entity type"))?;
        let storage = rupal_entity::sql::SqlContentEntityStorage::new(conn, t_def)
            .await
            .map_err(form_err)?;
        let langcode = self.langcode.clone();
        let save_ctx = rupal_entity::save::SaveContext {
            time: self.services.time.as_ref(),
            current_user: i64::try_from(self.services.session.uid()).unwrap_or(0),
            default_langcode: &langcode,
        };
        for (tid, weight, parent) in changed {
            let Some(mut term) = storage.load_entity(tid).await.map_err(form_err)? else {
                continue;
            };
            if let Some(w) = weight {
                storage.set_php(&mut term, "weight", &Value::Int(w));
            }
            if let Some(p) = parent {
                let mut l = PhpArray::new();
                l.push(Value::Array(arr(&[("target_id", Value::Int(p))])));
                storage.set_php(&mut term, "parent", &Value::Array(l));
            }
            storage.save(&mut term, &save_ctx).await.map_err(form_err)?;
            crate::term::invalidate_term(&self.services, tid).await;
        }
        ctx.messenger.add_message(
            t("The configuration options have been saved.", &[]),
            "status",
        );
        Ok(())
    }

    async fn call_method(
        &self,
        method: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match method {
            "submitForm" => self.submit_form(form, state, ctx).await,
            "validateForm" => self.validate_form(form, state, ctx).await,
            "submitReset" => {
                state.set_redirect(
                    "entity.taxonomy_vocabulary.reset_form",
                    arr(&[("taxonomy_vocabulary", Value::str(&self.vocabulary.id()))]),
                );
                Ok(())
            }
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

impl OverviewTermsForm {
    /// `OverviewTerms::submitForm()`: (tid, new weight, new parent) of each
    /// changed term.
    fn changed_terms(&self, state: &FormState) -> Vec<(i64, Option<i64>, Option<i64>)> {
        let Some(first_tid) = self.first_tid else {
            return Vec::new();
        };
        let tree = &self.tree;
        if tree.is_empty() {
            return Vec::new();
        }
        // uasort() by weight (SortArray::sortByWeightElement, stable).
        let mut values: Vec<(String, PhpArray)> = match state.get_value("terms") {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|(k, v)| match v {
                    Value::Array(v) => Some((php::key_str(k), v.clone())),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        let weight_of = |v: &PhpArray| {
            v.get("weight")
                .map_or(0.0, |w| php::num(&php::to_str(w)).unwrap_or(0.0))
        };
        values.sort_by(|a, b| {
            weight_of(&a.1)
                .partial_cmp(&weight_of(&b.1))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut changed: Vec<(i64, Option<i64>, Option<i64>)> = Vec::new();
        let mut set_change = |tid: i64, w: Option<i64>, p: Option<i64>| {
            if let Some(c) = changed.iter_mut().find(|c| c.0 == tid) {
                if w.is_some() {
                    c.1 = w;
                }
                if p.is_some() {
                    c.2 = p;
                }
            } else {
                changed.push((tid, w, p));
            }
        };
        let mut weight: usize = 0;
        let mut term_weights: Vec<(i64, i64)> = Vec::new();
        while let Some(raw) = tree.get(weight) {
            if raw.tid == first_tid {
                break;
            }
            let w = i64::try_from(weight).unwrap_or(0);
            if raw.parents.first() == Some(&0) && raw.weight != w {
                term_weights.push((raw.tid, w));
            }
            weight += 1;
        }
        let mut level_weights: HashMap<i64, i64> = HashMap::new();
        for (key, v) in &values {
            let Some(row) = self.rows.iter().find(|r| &r.key == key) else {
                continue;
            };
            let term = &row.term;
            let term_values = php::arr(v, "term");
            let parent = term_values
                .get("parent")
                .map_or(0, rupal_typed_data::php::to_int);
            let w = i64::try_from(weight).unwrap_or(0);
            if parent == 0 && term.weight != w {
                set_change(term.tid, Some(w), None);
            } else if parent > 0 {
                let lw = level_weights
                    .entry(parent)
                    .and_modify(|x| *x += 1)
                    .or_insert(0);
                if *lw != term.weight {
                    set_change(term.tid, Some(*lw), None);
                }
            }
            if parent != term.parents.first().copied().unwrap_or(0) {
                set_change(term.tid, None, Some(parent));
            }
            weight += 1;
        }
        while weight < tree.len() {
            let raw = &tree[weight];
            let w = i64::try_from(weight).unwrap_or(0);
            if raw.parents.first() == Some(&0) && raw.weight != w {
                term_weights.push((raw.tid, w));
            }
            weight += 1;
        }
        for (tid, w) in term_weights {
            set_change(tid, Some(w), None);
        }
        changed
    }
}

/// `entity_form.taxonomy_vocabulary.overview`.
#[plugin(Controller, id = "entity_form.taxonomy_vocabulary.overview", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.taxonomy_vocabulary.overview"),
})]
#[derive(Debug)]
pub struct OverviewTermsController;

impl CreatePlugin<Controller> for OverviewTermsController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for OverviewTermsController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "the term overview needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let vocabulary = route_vocabulary(ctx)?;
            let vid = vocabulary.id();
            let conn = &request.services.conn;
            let data = TreeData::load(conn, &vid).await.map_err(setup)?;
            let tree = data.tree(0, None);
            let hierarchy = crate::tree::hierarchy(conn, &vid).await.map_err(setup)?;
            let page = request
                .query
                .get("page")
                .map_or(0, rupal_typed_data::php::to_int)
                .max(0);
            let page_increment = ctx
                .config
                .value("taxonomy.settings", &["terms_per_page_admin"])
                .map_or(100, rupal_typed_data::php::to_int)
                .max(1);
            let paged = page_rows(&tree, page, page_increment);
            let _ = paged.total;
            let account = &ctx.account;
            let admin = account.has_permission("administer taxonomy");
            let form = OverviewTermsForm {
                may_edit: admin || account.has_permission(&format!("edit terms in {vid}")),
                may_create: admin || account.has_permission(&format!("create terms in {vid}")),
                may_delete: admin || account.has_permission(&format!("delete terms in {vid}")),
                // VocabularyAccessControlHandler: `reset all weights`.
                reset_access: admin,
                first_tid: paged.rows.first().map(|r| r.term.tid),
                rows: paged.rows,
                delta: paged.delta,
                back_step: paged.back_step,
                forward_step: paged.forward_step,
                page_entries: paged.page_entries,
                hierarchy,
                tree,
                vocabulary,
                destination: ctx.request.destination.clone(),
                langcode: crate::default_langcode(ctx),
                theme: ctx.theme.clone(),
                services: request.services.clone(),
            };
            let _ = &form.theme;
            let fctx = rupal_page::form::form_context(ctx, request);
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}

/// One level of `indentation.html.twig` (default_admin's tree SVG; the
/// system template's `&nbsp;` div for other themes).
fn indentation(theme: &str) -> &'static str {
    if theme == "default_admin" {
        "<div class=\"js-indentation indentation\">\n  <svg\n    xmlns=\"http://www.w3.org/2000/svg\"\n    class=\"tree\"\n    width=\"25\"\n    height=\"25\"\n    viewBox=\"0 0 25 25\">\n    <path\n      class=\"tree__item tree__item-child-ltr tree__item-child-last-ltr tree__item-horizontal tree__item-horizontal-right\"\n      d=\"M12,12.5 H25\"\n      stroke=\"#888\"/>\n    <path\n      class=\"tree__item tree__item-child-rtl tree__item-child-last-rtl tree__item-horizontal tree__horizontal-left\"\n      d=\"M0,12.5 H13\"\n      stroke=\"#888\"/>\n    <path\n      class=\"tree__item tree__item-child-ltr tree__item-child-rtl tree__item-child-last-ltr tree__item-child-last-rtl tree__vertical tree__vertical-top\"\n      d=\"M12.5,12 v-99\"\n      stroke=\"#888\"/>\n    <path\n      class=\"tree__item tree__item-child-ltr tree__item-child-rtl tree__vertical tree__vertical-bottom\"\n      d=\"M12.5,12 v99\"\n      stroke=\"#888\"/>\n  </svg>\n</div>"
    } else {
        "<div class=\"js-indentation indentation\">&nbsp;</div>"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn term(tid: i64, depth: usize, parent: i64) -> TreeTerm {
        TreeTerm {
            tid,
            name: format!("t{tid}"),
            weight: 0,
            status: true,
            depth,
            parents: vec![parent],
        }
    }

    #[test]
    fn one_page_keys_and_delta() {
        let tree = vec![term(3, 0, 0), term(2, 0, 0), term(1, 1, 2)];
        let p = page_rows(&tree, 0, 100);
        let keys: Vec<&str> = p.rows.iter().map(|r| r.key.as_str()).collect();
        assert_eq!(keys, vec!["tid:3:0", "tid:2:0", "tid:1:0"]);
        assert_eq!(p.delta, 3);
        assert_eq!((p.back_step, p.forward_step, p.page_entries), (0, 0, 3));
    }
}
