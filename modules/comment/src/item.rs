//! The `comment` field type (`CommentItem`): the commenting status of the
//! host entity (0 hidden, 1 closed, 2 open). The other properties (`cid`,
//! `last_comment_*`, `comment_count`) are read from
//! `comment_entity_statistics` (`CommentStorage::mapFromStorageRecords()`).

use std::borrow::Cow;

use rupal_entity::plugin::{FieldItem, FieldType};
use rupal_entity::{
    ColumnKind, FieldError, FieldItemType, FieldTypeDefinition, FieldValue, RawItem,
};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError};

/// `CommentingStatus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CommentingStatus {
    /// 0: comments are hidden.
    #[default]
    Hidden,
    /// 1: existing comments are shown, no new ones.
    Closed,
    /// 2: open.
    Open,
}

impl CommentingStatus {
    /// From the stored integer (unknown values are hidden).
    #[must_use]
    pub fn from_int(v: i64) -> Self {
        match v {
            1 => Self::Closed,
            2 => Self::Open,
            _ => Self::Hidden,
        }
    }
}

/// One value of a `comment` field. Registered as the `comment` field type
/// plugin (`#[FieldType(id: "comment", ...)]`).
#[rupal_plugin::plugin(FieldType, id = "comment", definition = FIELD_TYPE)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CommentItem {
    /// `status`.
    pub status: CommentingStatus,
}

/// The definition of the `comment` field type plugin.
pub const FIELD_TYPE: FieldTypeDefinition = FieldTypeDefinition {
    label: Cow::Borrowed("Comments"),
    description: Cow::Borrowed("Enable and configure how comments look and behave"),
    default_widget: Some("comment_default"),
    default_formatter: Some("comment_default"),
    columns: &[("status", ColumnKind::Int)],
    main_property: "status",
    ..FieldTypeDefinition::DEFAULT
};

impl FieldItemType for CommentItem {
    const FIELD_TYPE: &'static str = "comment";

    fn from_raw(raw: &RawItem) -> Result<Self, FieldError> {
        let status = match raw.get("status") {
            None | Some(FieldValue::Null) => 0,
            Some(FieldValue::Int(n)) => *n,
            Some(FieldValue::Str(s)) => s.trim().parse().unwrap_or(0),
            Some(FieldValue::Bytes(_)) => {
                return Err(FieldError::Property {
                    property: "status".to_owned(),
                    expected: "an integer",
                });
            }
        };
        Ok(Self {
            status: CommentingStatus::from_int(status),
        })
    }

    fn to_raw(&self) -> RawItem {
        let v = match self.status {
            CommentingStatus::Hidden => 0,
            CommentingStatus::Closed => 1,
            CommentingStatus::Open => 2,
        };
        RawItem::from([("status".to_owned(), FieldValue::Int(v))])
    }
}

impl CreatePlugin<FieldType> for CommentItem {
    fn create(args: CreateArgs<'_, FieldType>) -> Result<Self, PluginError> {
        Self::from_raw(&args.configuration).map_err(|e| PluginError::Configuration {
            plugin_id: args.plugin_id.to_string(),
            message: e.to_string(),
        })
    }
}

impl FieldItem for CommentItem {
    fn is_empty(&self) -> bool {
        // CommentItem::isEmpty(): never empty (the status is always set).
        false
    }

    fn to_raw(&self) -> RawItem {
        FieldItemType::to_raw(self)
    }
}
