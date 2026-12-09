//! Rupal port of the Drupal core module `workflows` (`docs/guides/modules/workflows.md`).
//!
//! - [`Workflow`]: the `workflows.workflow.*` config entity read into typed
//!   states and transitions (`WorkflowTypeBase::getStates()`,
//!   `getTransitions()`: sorted by weight, then label).
//! - [`list`]: `WorkflowListBuilder` (`entity.workflow.collection`).
//!
//! The `workflow` config entity type is in rupal-config
//! (`entity::core_types`); its access (`WorkflowAccessControlHandler`, the
//! `_workflow_access` check) is in rupal-http (`pipeline.rs`).
// The release build (profile `dist`) computes the layout
// of the async form state machines in `forms.rs` deeper than the default limit
// of 128 ("queries overflow the depth limit"); debug builds do not.
#![recursion_limit = "256"]

rupal_hook::module!("workflows");

pub mod entity_types_form;
pub mod form;
pub mod forms;
pub mod list;

use rupal_php_compat::{PhpArray, Value};

/// A public item that keeps this crate linked (`link_modules!`).
pub const MODULE: &str = "workflows";

/// A workflow state (`State`).
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    /// The state ID.
    pub id: String,
    /// `label`.
    pub label: String,
    /// `weight`.
    pub weight: i64,
    /// `published` (content_moderation).
    pub published: bool,
    /// `default_revision` (content_moderation).
    pub default_revision: bool,
}

/// A workflow transition (`Transition`).
#[derive(Debug, Clone, PartialEq)]
pub struct Transition {
    /// The transition ID.
    pub id: String,
    /// `label`.
    pub label: String,
    /// `from` (state IDs, config order).
    pub from: Vec<String>,
    /// `to`.
    pub to: String,
    /// `weight`.
    pub weight: i64,
}

/// A `workflows.workflow.<id>` config entity.
#[derive(Debug, Clone)]
pub struct Workflow {
    /// The workflow ID.
    pub id: String,
    /// `label`.
    pub label: String,
    /// `type` (the workflow type plugin ID).
    pub type_id: String,
    /// `type_settings` as stored.
    pub type_settings: PhpArray,
}

fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => String::from_utf8_lossy(s).into_owned(),
        Some(Value::Int(i)) => i.to_string(),
        Some(Value::Float(f)) => f.to_string(),
        Some(Value::Bool(true)) => "1".into(),
        _ => String::new(),
    }
}

fn int(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Int(i)) => *i,
        Some(Value::Float(f)) => *f as i64,
        Some(Value::String(s)) => String::from_utf8_lossy(s).trim().parse().unwrap_or(0),
        Some(Value::Bool(b)) => i64::from(*b),
        _ => 0,
    }
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::Int(i)) => *i != 0,
        Some(Value::String(s)) => !s.is_empty() && s.as_slice() != b"0",
        _ => false,
    }
}

fn key_text(k: &rupal_php_compat::ArrayKey) -> String {
    String::from_utf8_lossy(&k.to_php_string()).into_owned()
}

impl Workflow {
    /// Reads a workflow from its config data.
    #[must_use]
    pub fn from_config(data: &PhpArray) -> Self {
        Self {
            id: text(data.get("id")),
            label: text(data.get("label")),
            type_id: text(data.get("type")),
            type_settings: match data.get("type_settings") {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            },
        }
    }

    /// `WorkflowTypeBase::getStates()`: sorted by weight, then label
    /// (`labelWeightMultisort()`).
    #[must_use]
    pub fn states(&self) -> Vec<State> {
        let mut states: Vec<State> = match self.type_settings.get("states") {
            Some(Value::Array(a)) => a
                .iter()
                .map(|(k, v)| State {
                    id: key_text(k),
                    label: text(v.get("label")),
                    weight: int(v.get("weight")),
                    published: truthy(v.get("published")),
                    default_revision: truthy(v.get("default_revision")),
                })
                .collect(),
            _ => Vec::new(),
        };
        states.sort_by(|a, b| a.weight.cmp(&b.weight).then_with(|| a.label.cmp(&b.label)));
        states
    }

    /// A state by ID.
    #[must_use]
    pub fn state(&self, id: &str) -> Option<State> {
        self.states().into_iter().find(|s| s.id == id)
    }

    /// `WorkflowTypeBase::getTransitions()`: sorted by weight, then label.
    #[must_use]
    pub fn transitions(&self) -> Vec<Transition> {
        let mut transitions: Vec<Transition> = match self.type_settings.get("transitions") {
            Some(Value::Array(a)) => a
                .iter()
                .map(|(k, v)| Transition {
                    id: key_text(k),
                    label: text(v.get("label")),
                    from: match v.get("from") {
                        Some(Value::Array(f)) => f.iter().map(|(_, s)| text(Some(s))).collect(),
                        _ => Vec::new(),
                    },
                    to: text(v.get("to")),
                    weight: int(v.get("weight")),
                })
                .collect(),
            _ => Vec::new(),
        };
        transitions.sort_by(|a, b| a.weight.cmp(&b.weight).then_with(|| a.label.cmp(&b.label)));
        transitions
    }

    /// A transition by ID.
    #[must_use]
    pub fn transition(&self, id: &str) -> Option<Transition> {
        self.transitions().into_iter().find(|t| t.id == id)
    }

    /// The label of the workflow type plugin (`WorkflowType` attribute).
    #[must_use]
    pub fn type_label(&self) -> &'static str {
        match self.type_id.as_str() {
            "content_moderation" => "Content moderation",
            _ => "",
        }
    }

    /// `WorkflowTypeInterface::getRequiredStates()` (content_moderation:
    /// draft and published).
    #[must_use]
    pub fn required_states(&self) -> &'static [&'static str] {
        match self.type_id.as_str() {
            "content_moderation" => &["draft", "published"],
            _ => &[],
        }
    }
}

/// The workflows of the page config (`workflows.workflow.*`), sorted like
/// `ConfigEntityBase::sort()` (no weight: by label).
#[must_use]
pub fn workflows(config: &rupal_page::PageConfig) -> Vec<Workflow> {
    let mut list: Vec<Workflow> = config
        .with_prefix("workflows.workflow.")
        .map(|(_, v)| Workflow::from_config(v))
        .collect();
    list.sort_by_key(|a| a.label.to_lowercase());
    list
}

pub(crate) fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

pub(crate) fn list(items: &[&str]) -> Value {
    let mut a = PhpArray::new();
    for i in items {
        a.push(Value::str(i));
    }
    Value::Array(a)
}

// Config schema and default config of the module.
mod config_schema;
pub mod help;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_and_transitions_sort_by_weight_then_label() {
        let yaml = br"
id: editorial
label: Editorial
type: content_moderation
type_settings:
  states:
    archived: { label: Archived, weight: 5, published: false, default_revision: true }
    draft: { label: Draft, weight: -5, published: false, default_revision: false }
    published: { label: Published, weight: 0, published: true, default_revision: true }
  transitions:
    archive: { label: Archive, from: [published], to: archived, weight: 2 }
    create_new_draft: { label: 'Create New Draft', from: [draft, published], to: draft, weight: 0 }
    publish: { label: Publish, from: [draft, published], to: published, weight: 1 }
";
        let Value::Array(data) = rupal_yaml::decode(yaml).unwrap() else {
            panic!("not a map");
        };
        let w = Workflow::from_config(&data);
        let ids: Vec<String> = w.states().into_iter().map(|s| s.id).collect();
        assert_eq!(ids, ["draft", "published", "archived"]);
        let ids: Vec<String> = w.transitions().into_iter().map(|t| t.id).collect();
        assert_eq!(ids, ["create_new_draft", "publish", "archive"]);
        assert_eq!(w.type_label(), "Content moderation");
        assert!(w.state("published").unwrap().published);
    }
}

/// content_moderation's `EntityOperations::entityUpdate()`: an updated
/// workflow of the `content_moderation` type (the content_moderation
/// module's registration; this crate has the `Workflow` value).
fn moderation_workflow_needs_router_rebuild(
    _: &str,
    old: Option<&rupal_php_compat::Value>,
    new: Option<&rupal_php_compat::Value>,
) -> bool {
    old.is_some()
        && new
            .and_then(|n| n.get("type"))
            .and_then(rupal_php_compat::Value::as_str)
            == Some("content_moderation")
}

inventory::submit! {
    rupal_page::hooks::RouterRebuildConfig {
        module: "content_moderation",
        prefixes: &["workflows.workflow."],
        needs: moderation_workflow_needs_router_rebuild,
    }
}
