//! rest's Views plugins: the
//! output of the `serializer` style with `data_entity` rows
//! (`Serializer::render()`, `DataEntityRow::render()`).
//!
//! The display (`RestExport`: route, content type, cacheability) is in
//! `rupal-module-views` (`routes.rs`, `controller.rs`); it calls
//! [`serialize_entities`] with the result rows of the view.

use rupal_module_jsonapi::resource::{Entity, Env};
use rupal_php_compat::{PhpArray, Value};

use crate::resource::Format;

/// `RestExport::$mimeType`: `$request->getMimeType($content_type)` as the
/// response sends it (`text/xml` gets Symfony's `charset=utf-8`).
#[must_use]
pub fn mime_type(format: Format) -> &'static str {
    match format {
        Format::Json => "application/json",
        Format::Xml => rupal_module_serialization::xml::CONTENT_TYPE,
    }
}

/// The formats of `serializer.format_providers` (serialization's `json`
/// and `xml` encoders, in their service order): the route's `_format`
/// when the style has no `formats` (`RestExport::getFormatOptions()`).
pub const FORMATS: [&str; 2] = ["json", "xml"];

/// Why [`serialize_entities`] failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SerializeError {
    /// A part Rupal does not port (a row in another translation).
    NotPorted(String),
    /// A database or normalization error, a bundle without a resource
    /// type, or a value the XML encoder cannot write (PHP's 500).
    Failed(String),
}

/// `$this->serializer->serialize($rows, $content_type)` of the entities of
/// the result rows `(id, row langcode)`, in order: each one through
/// serialization's `ContentEntityNormalizer` like `/node/{id}?_format=json`,
/// without the cacheability of the normalizer (the style passes no
/// `cacheability` context). An ID that no longer loads is skipped
/// (`$row->_entity` is never NULL in PHP: the row loader drops it).
///
/// # Errors
///
/// [`SerializeError::NotPorted`] for a row in another language than the
/// entity's default one (`getEntityTranslationByRelationship()`);
/// [`SerializeError::Failed`] otherwise.
pub async fn serialize_entities(
    env: &mut Env<'_>,
    entity_type: &str,
    rows: &[(i64, Option<String>)],
    format: Format,
) -> Result<String, SerializeError> {
    let Some(t) = rupal_entity::entity_type::entity_type(entity_type) else {
        return Err(SerializeError::Failed(format!(
            "unknown entity type {entity_type}"
        )));
    };
    let mut out = PhpArray::new();
    for (id, langcode) in rows {
        let Some(Entity::Content(e)) = env
            .load_content(entity_type, *id)
            .await
            .map_err(SerializeError::Failed)?
        else {
            continue;
        };
        if let Some(lc) = langcode {
            let default = e.get_value("langcode", "value").and_then(|v| match v {
                rupal_database::Value::Bytes(b) => Some(String::from_utf8_lossy(b).into_owned()),
                other => other.to_php_string(),
            });
            if default.as_deref() != Some(lc.as_str()) {
                return Err(SerializeError::NotPorted(format!(
                    "views rest_export of a {entity_type} translation ({lc})"
                )));
            }
        }
        let rt = env.repo.get_by(t.id, &e.bundle()).cloned().ok_or_else(|| {
            SerializeError::Failed(format!("no resource type of {entity_type} {}", e.bundle()))
        })?;
        out.push(
            crate::normalize::normalize(env, &rt, &e)
                .await
                .map_err(SerializeError::Failed)?,
        );
    }
    let out = Value::Array(out);
    match format {
        Format::Json => Ok(rupal_page::json::encode(&out)),
        Format::Xml => {
            rupal_module_serialization::xml::encode(&out).map_err(|e| SerializeError::Failed(e.0))
        }
    }
}
