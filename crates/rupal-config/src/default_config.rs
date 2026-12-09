//! Rupal's default config of extensions.
//!
//! Each extension ships its default config in its crate: one YAML document
//! `default_config/<extension>.yml` in the config data format, with the
//! keys `install` (PHP's `config/install`) and `optional` (`config/optional`),
//! each a mapping of config name => data, in PHP's file order (file names
//! with `.yml`, sorted). A profile can add a third key `rupal`: Rupal's own
//! additions to the profile (no PHP counterpart, installed after the profile when `site:install` uses Rupal's
//! defaults ([`Collection::Rupal`]). The crate registers it with
//! [`default_config!`](crate::default_config):
//!
//! ```ignore
//! rupal_config::default_config!("node", include_str!("../default_config/node.yml"));
//! ```
//!
//! The registrations are `inventory` items: a binary must link the crate
//! (`rupal_kernel::link_modules!`). Core and the core extensions without a
//! crate of their own (the `minimal` profile, `text`, `path`,
//! `default_admin`) register theirs in `rupal-config`; so does `syslog`,
//! whose crate has the logger only.
//!
//! The installer adds `_core.default_config_hash` from this data as PHP does
//! (`Crypt::hashBase64(serialize($data))`).

use std::collections::BTreeMap;
use std::sync::OnceLock;

use rupal_php_compat::{PhpArray, Value};

/// The default config of one extension.
#[derive(Debug)]
pub struct DefaultConfig {
    /// The extension (`core` for core's own default config).
    pub extension: &'static str,
    /// The YAML document (`install:` and `optional:` mappings).
    pub source: &'static str,
}

crate::__private::inventory::collect!(DefaultConfig);

/// Registers the default config of an extension:
/// `default_config!("node", include_str!("../default_config/node.yml"));`.
#[macro_export]
macro_rules! default_config {
    ($extension:literal, $source:expr) => {
        $crate::__private::inventory::submit! {
            $crate::default_config::DefaultConfig {
                extension: $extension,
                source: $source,
            }
        }
    };
}

/// The collections of an extension's default config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Collection {
    /// `config/install`: installed with the extension.
    Install,
    /// `config/optional`: installed when its dependencies are met.
    Optional,
    /// Rupal's own additions to a profile (key `rupal`, no PHP counterpart): installed after the profile by `site:install` with
    /// Rupal's defaults, never with `--drupal-defaults`.
    Rupal,
}

impl Collection {
    /// The collections in document order.
    pub const ALL: [Self; 3] = [Self::Install, Self::Optional, Self::Rupal];

    fn key(self) -> &'static str {
        match self {
            Self::Install => "install",
            Self::Optional => "optional",
            Self::Rupal => "rupal",
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Install => 0,
            Self::Optional => 1,
            Self::Rupal => 2,
        }
    }
}

/// An error in a registered default config document.
#[derive(Debug, thiserror::Error)]
pub enum DefaultConfigError {
    /// The document does not decode.
    #[error("default config of {extension}: {message}")]
    Yaml {
        /// The extension.
        extension: String,
        /// The parser message.
        message: String,
    },
    /// Two crates register the default config of one extension.
    #[error("default config of {0} is registered twice")]
    Duplicate(String),
    /// A core extension with default config has no registration in this
    /// binary: its crate is not linked (`rupal_kernel::link_modules!`).
    #[error("default config of {0} is not registered: link its crate")]
    NotLinked(String),
    /// A config object is not a mapping.
    #[error("default config of {extension}: {name} is not a mapping")]
    NotMapping {
        /// The extension.
        extension: String,
        /// The config name.
        name: String,
    },
}

/// The decoded default config of every registered extension.
type Decoded = BTreeMap<String, [Vec<(String, PhpArray)>; 3]>;

fn decoded() -> Result<&'static Decoded, DefaultConfigError> {
    static DECODED: OnceLock<Result<Decoded, String>> = OnceLock::new();
    DECODED
        .get_or_init(|| decode_all().map_err(|e| e.to_string()))
        .as_ref()
        .map_err(|e| DefaultConfigError::Yaml {
            extension: "*".to_owned(),
            message: e.clone(),
        })
}

fn decode_all() -> Result<Decoded, DefaultConfigError> {
    let mut out = Decoded::new();
    for d in crate::__private::inventory::iter::<DefaultConfig> {
        if out.contains_key(d.extension) {
            return Err(DefaultConfigError::Duplicate(d.extension.to_owned()));
        }
        out.insert(
            d.extension.to_owned(),
            decode_document(d.extension, d.source)?,
        );
    }
    Ok(out)
}

/// Decodes one default config document: `[install, optional, rupal]`.
///
/// # Errors
///
/// The document is not YAML or an object is not a mapping.
pub fn decode_document(
    extension: &str,
    source: &str,
) -> Result<[Vec<(String, PhpArray)>; 3], DefaultConfigError> {
    let doc = rupal_yaml::decode(source.as_bytes()).map_err(|e| DefaultConfigError::Yaml {
        extension: extension.to_owned(),
        message: e.to_string(),
    })?;
    let mut parts: [Vec<(String, PhpArray)>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for c in Collection::ALL {
        let i = c.index();
        let Some(Value::Array(objects)) = doc.get(c.key()) else {
            continue;
        };
        for (k, v) in objects.iter() {
            let name = String::from_utf8_lossy(&k.to_php_string()).into_owned();
            let data = match v {
                Value::Array(a) => a.clone(),
                Value::Null => PhpArray::new(),
                _ => {
                    return Err(DefaultConfigError::NotMapping {
                        extension: extension.to_owned(),
                        name,
                    });
                }
            };
            parts[i].push((name, data));
        }
    }
    Ok(parts)
}

/// The default config of `extension` in one collection: `(name, data)` in
/// PHP's file order. Empty for an extension without default config.
///
/// # Errors
///
/// A registered document does not decode or is registered twice; a core
/// extension of [`DEFAULT_CONFIG_EXTENSIONS`] is not linked.
pub fn objects(
    extension: &str,
    collection: Collection,
) -> Result<Vec<(String, PhpArray)>, DefaultConfigError> {
    let i = collection.index();
    match decoded()?.get(extension) {
        Some(parts) => Ok(parts[i].clone()),
        None if DEFAULT_CONFIG_EXTENSIONS.contains(&extension) => {
            Err(DefaultConfigError::NotLinked(extension.to_owned()))
        }
        None => Ok(Vec::new()),
    }
}

/// Whether a crate registered default config for `extension`.
///
/// # Errors
///
/// A registered document does not decode or is registered twice.
pub fn has(extension: &str) -> Result<bool, DefaultConfigError> {
    Ok(decoded()?.contains_key(extension))
}

/// The extensions with registered default config (sorted).
///
/// # Errors
///
/// A registered document does not decode or is registered twice.
pub fn extensions() -> Result<Vec<String>, DefaultConfigError> {
    Ok(decoded()?.keys().cloned().collect())
}

/// The core extensions that ship default config (the folders with a
/// `config/install` or `config/optional` in Drupal 12.0.0-rc1, without the
/// out-of-scope `package_manager`; `demo_umami` is Rupal's demo profile).
/// [`objects()`] fails for one of them when its crate is not linked.
pub const DEFAULT_CONFIG_EXTENSIONS: &[&str] = &[
    "core",
    "announcements_feed",
    "automated_cron",
    "block_content",
    "comment",
    "content_moderation",
    "dblog",
    "field_ui",
    "file",
    "filter",
    "image",
    "jsonapi",
    "language",
    "locale",
    "media",
    "media_library",
    "menu_ui",
    "navigation",
    "node",
    "path",
    "rest",
    "syslog",
    "system",
    "taxonomy",
    "text",
    "update",
    "user",
    "views",
    "minimal",
    "standard",
    "demo_umami",
    "default_admin",
];

// Core and the core extensions without a crate of their own.
crate::default_config!("core", include_str!("../default_config/core.yml"));
crate::default_config!(
    "default_admin",
    include_str!("../default_config/default_admin.yml")
);
crate::default_config!("minimal", include_str!("../default_config/minimal.yml"));
crate::default_config!("path", include_str!("../default_config/path.yml"));
crate::default_config!("syslog", include_str!("../default_config/syslog.yml"));
crate::default_config!("text", include_str!("../default_config/text.yml"));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_keeps_order_and_empty_objects() {
        let parts = decode_document(
            "x",
            "install:\n  x.b: { a: 1 }\n  x.a: {  }\noptional:\n  views.view.x:\n    id: x\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let names: Vec<&str> = parts[0].iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["x.b", "x.a"]);
        assert!(parts[0][1].1.is_empty());
        assert_eq!(parts[1][0].1.get("id"), Some(&Value::str("x")));
        assert!(parts[2].is_empty());
        let parts = decode_document(
            "p",
            "install: {}\nrupal:\n  node.type.page:\n    type: page\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(parts[2][0].0, "node.type.page");
    }
}
