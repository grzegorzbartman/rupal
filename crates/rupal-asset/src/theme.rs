//! The active theme's library settings (`ThemeInitialization::getActiveTheme()`).

use rupal_php_compat::{ArrayKey, PhpArray, Value};

/// A theme and its parsed `*.info.yml`.
#[derive(Debug, Clone)]
pub struct ThemeInfo {
    /// Machine name.
    pub name: String,
    /// Path relative to the app root.
    pub path: String,
    /// The theme's info.
    pub info: PhpArray,
}

impl ThemeInfo {
    /// The declared theme `name`: its path and info.
    #[must_use]
    pub fn declared(name: &str) -> Option<Self> {
        let theme = rupal_extension::find(name)?;
        Some(Self {
            name: name.to_owned(),
            path: theme.drupal_path(),
            info: theme.info_array(),
        })
    }

    fn info_array(&self, key: &str) -> Option<&PhpArray> {
        match self.info.get(key) {
            Some(Value::Array(a)) if !a.is_empty() => Some(a),
            _ => None,
        }
    }
}

/// The library part of `Drupal\Core\Theme\ActiveTheme`.
#[derive(Debug, Clone, Default)]
pub struct ActiveTheme {
    /// Theme name.
    pub name: String,
    /// Theme path.
    pub path: String,
    /// `libraries-override` per theme path: base themes first (farthest
    /// first), then the theme.
    pub libraries_override: Vec<(String, PhpArray)>,
    /// `libraries-extend`: library ID to the list of extending libraries
    /// (base themes first, values appended with `array_merge()`).
    pub libraries_extend: PhpArray,
    /// `libraries` of the base themes and the theme.
    pub libraries: Vec<String>,
}

impl ActiveTheme {
    /// `ThemeInitialization::getActiveTheme($theme, $base_themes)`.
    /// `base_themes` is nearest first (as `getActiveThemeByName()` builds it).
    pub fn new(theme: &ThemeInfo, base_themes: &[ThemeInfo]) -> Self {
        let mut overrides: Vec<(String, PhpArray)> = Vec::new();
        let mut add_override = |t: &ThemeInfo| {
            if let Some(o) = t.info_array("libraries-override") {
                match overrides.iter_mut().find(|(p, _)| *p == t.path) {
                    Some((_, existing)) => {
                        for (k, v) in o.iter() {
                            existing.insert(k.clone(), v.clone());
                        }
                    }
                    None => overrides.push((t.path.clone(), o.clone())),
                }
            }
        };
        for base in base_themes.iter().rev() {
            add_override(base);
        }
        add_override(theme);

        let mut extend = PhpArray::new();
        for t in base_themes.iter().chain(std::iter::once(theme)) {
            if let Some(e) = t.info_array("libraries-extend") {
                for (library, list) in e.iter() {
                    let merged = match (extend.get(library.clone()), list) {
                        (Some(Value::Array(old)), Value::Array(new)) => {
                            Value::Array(array_merge(old, new))
                        }
                        _ => list.clone(),
                    };
                    extend.insert(library.clone(), merged);
                }
            }
        }

        let mut libraries = Vec::new();
        for t in base_themes.iter().chain(std::iter::once(theme)) {
            if let Some(Value::Array(l)) = t.info.get("libraries") {
                libraries.extend(l.iter().filter_map(|(_, v)| v.as_str().map(str::to_owned)));
            }
        }

        Self {
            name: theme.name.clone(),
            path: theme.path.clone(),
            libraries_override: overrides,
            libraries_extend: extend,
            libraries,
        }
    }
}

/// PHP `array_merge()` of two arrays: integer keys renumbered, string keys
/// overwritten.
pub(crate) fn array_merge(a: &PhpArray, b: &PhpArray) -> PhpArray {
    let mut out = PhpArray::new();
    for (k, v) in a.iter().chain(b.iter()) {
        match k {
            ArrayKey::Int(_) => {
                out.push(v.clone());
            }
            ArrayKey::Str(_) => out.insert(k.clone(), v.clone()),
        }
    }
    out
}
