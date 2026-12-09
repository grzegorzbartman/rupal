//! The config object `core.extension`: the enabled modules and themes.

use serde::Deserialize;
use std::collections::BTreeMap;

/// An error in `core.extension` data.
#[derive(Debug, thiserror::Error)]
pub enum ExtensionError {
    /// The YAML does not parse or does not have the `core.extension` shape.
    #[error("core.extension: {0}")]
    Yaml(#[from] serde_norway::Error),
    /// The PHP data does not have the `core.extension` shape.
    #[error("core.extension: {0}")]
    Shape(String),
    /// An extension name is not a machine name.
    #[error("core.extension: invalid extension name {0:?}")]
    InvalidName(String),
}

/// The parsed `core.extension` config object.
///
/// ```yaml
/// module:
///   node: 0
///   views: 10
///   standard: 1000
/// theme:
///   olivero: 0
/// profile: standard
/// ```
///
/// Modules are kept in Drupal `ModuleWeight::sort()` order: weight, then name.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CoreExtension {
    modules: Vec<(String, i64)>,
    themes: Vec<(String, i64)>,
    profile: Option<String>,
}

#[derive(Deserialize)]
struct RawCoreExtension {
    #[serde(default)]
    module: Option<BTreeMap<String, i64>>,
    #[serde(default)]
    theme: Option<BTreeMap<String, i64>>,
    #[serde(default)]
    profile: Option<String>,
}

impl CoreExtension {
    /// Reads the config object from PHP data: the `config` table stores
    /// `core.extension` as PHP `serialize()` data. Decode it with
    /// `rupal_php_compat::unserialize` first.
    ///
    /// # Errors
    ///
    /// Returns an error if the data does not have the `core.extension` shape.
    pub fn from_php(value: &rupal_php_compat::Value) -> Result<Self, ExtensionError> {
        use rupal_php_compat::{ArrayKey, Value};
        let Value::Array(root) = value else {
            return Err(ExtensionError::Shape("not an array".to_string()));
        };
        let list = |key: &str| -> Result<Vec<(String, i64)>, ExtensionError> {
            match root.get(ArrayKey::str(key)) {
                None | Some(Value::Null) => Ok(Vec::new()),
                Some(Value::Array(a)) => a
                    .iter()
                    .map(|(k, v)| {
                        let name = String::from_utf8_lossy(&k.to_php_string()).into_owned();
                        if !rupal_hook::is_machine_name(&name) {
                            return Err(ExtensionError::InvalidName(name));
                        }
                        match v {
                            Value::Int(w) => Ok((name, *w)),
                            _ => Err(ExtensionError::Shape(format!(
                                "{key}.{name}: weight is not an int"
                            ))),
                        }
                    })
                    .collect(),
                Some(_) => Err(ExtensionError::Shape(format!("{key} is not an array"))),
            }
        };
        let mut modules = list("module")?;
        let mut themes = list("theme")?;
        module_weight_sort(&mut modules);
        module_weight_sort(&mut themes);
        let profile = root
            .get(ArrayKey::str("profile"))
            .and_then(Value::as_str)
            .map(str::to_string);
        Ok(Self {
            modules,
            themes,
            profile,
        })
    }

    /// Parses the YAML of the config object (the format of
    /// `core/config/install/core.extension.yml` and of config export files).
    ///
    /// # Errors
    ///
    /// Returns an error if the YAML is not valid or a name is not a machine name.
    pub fn from_yaml(yaml: &str) -> Result<Self, ExtensionError> {
        let raw: RawCoreExtension = serde_norway::from_str(yaml)?;
        let mut modules: Vec<(String, i64)> = raw.module.unwrap_or_default().into_iter().collect();
        let mut themes: Vec<(String, i64)> = raw.theme.unwrap_or_default().into_iter().collect();
        for (name, _) in modules.iter().chain(themes.iter()) {
            if !rupal_hook::is_machine_name(name) {
                return Err(ExtensionError::InvalidName(name.clone()));
            }
        }
        module_weight_sort(&mut modules);
        module_weight_sort(&mut themes);
        Ok(Self {
            modules,
            themes,
            profile: raw.profile,
        })
    }

    /// Writes the config object as YAML, modules in weight order (as Drupal saves it).
    ///
    /// # Errors
    ///
    /// Returns an error if serialization fails.
    pub fn to_yaml(&self) -> Result<String, ExtensionError> {
        let mut root = serde_norway::Mapping::new();
        let map = |list: &[(String, i64)]| {
            let mut m = serde_norway::Mapping::new();
            for (name, weight) in list {
                m.insert(name.clone().into(), (*weight).into());
            }
            serde_norway::Value::Mapping(m)
        };
        root.insert("module".into(), map(&self.modules));
        root.insert("theme".into(), map(&self.themes));
        root.insert(
            "profile".into(),
            self.profile
                .clone()
                .map_or(serde_norway::Value::Null, Into::into),
        );
        Ok(serde_norway::to_string(&root)?)
    }

    /// The enabled modules with weights, in weight order.
    #[must_use]
    pub fn modules(&self) -> &[(String, i64)] {
        &self.modules
    }

    /// The installed themes with weights.
    #[must_use]
    pub fn themes(&self) -> &[(String, i64)] {
        &self.themes
    }

    /// The install profile.
    #[must_use]
    pub fn profile(&self) -> Option<&str> {
        self.profile.as_deref()
    }

    /// True if the module is enabled.
    #[must_use]
    pub fn has_module(&self, name: &str) -> bool {
        self.modules.iter().any(|(n, _)| n == name)
    }

    /// Adds a module (or changes its weight) and keeps the weight order.
    pub fn set_module(&mut self, name: &str, weight: i64) {
        match self.modules.iter_mut().find(|(n, _)| n == name) {
            Some(entry) => entry.1 = weight,
            None => self.modules.push((name.to_owned(), weight)),
        }
        module_weight_sort(&mut self.modules);
    }

    /// Removes a module. Returns true if it was enabled.
    pub fn remove_module(&mut self, name: &str) -> bool {
        let before = self.modules.len();
        self.modules.retain(|(n, _)| n != name);
        self.modules.len() != before
    }
}

/// Sorts extensions like Drupal `ModuleWeight::sort()`.
///
/// Drupal sorts by the string `[0 if weight < 0 else 1][19-digit abs(weight)][name]`.
/// So negative weights sort by their absolute value: `-1` comes before `-10`.
/// This is a Drupal quirk; Rupal keeps it for parity.
pub fn module_weight_sort(list: &mut [(String, i64)]) {
    list.sort_by(|(an, aw), (bn, bw)| {
        let key = |w: i64| (w >= 0, w.unsigned_abs());
        key(*aw)
            .cmp(&key(*bw))
            .then_with(|| an.as_bytes().cmp(bn.as_bytes()))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weight_sort_matches_drupal_quirk() {
        let mut list = vec![
            ("b".to_owned(), 0),
            ("a".to_owned(), 0),
            ("v".to_owned(), 10),
            ("m10".to_owned(), -10),
            ("m1".to_owned(), -1),
            ("p".to_owned(), 1000),
        ];
        module_weight_sort(&mut list);
        let names: Vec<_> = list.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["m1", "m10", "a", "b", "v", "p"]);
    }
}
