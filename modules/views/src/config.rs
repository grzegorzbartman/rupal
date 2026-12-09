//! A `views.view.*` config object (`View` config entity) and its displays.

use rupal_php_compat::{PhpArray, Value};

use crate::ViewsError;

/// The `View` config entity as the executable reads it.
#[derive(Debug, Clone)]
pub struct ViewConfig {
    /// `id`.
    pub id: String,
    /// `label`.
    pub label: String,
    /// `status`.
    pub status: bool,
    /// `base_table`.
    pub base_table: String,
    /// `base_field`.
    pub base_field: String,
    /// `tag` (comma separated).
    pub tag: String,
    /// The displays (`display.<id>`), in config order.
    displays: Vec<(String, PhpArray)>,
}

fn text(a: &PhpArray, key: &str) -> String {
    a.get(key)
        .and_then(rupal_typed_data::php::to_string)
        .unwrap_or_default()
}

impl ViewConfig {
    /// Parses the config data of `views.view.<id>`.
    ///
    /// # Errors
    ///
    /// Missing `id`, `base_table` or `display.default`.
    pub fn from_php(data: &PhpArray) -> Result<Self, ViewsError> {
        let id = text(data, "id");
        let base_table = text(data, "base_table");
        if id.is_empty() || base_table.is_empty() {
            return Err(ViewsError::Config("no id or base_table".into()));
        }
        let mut displays = Vec::new();
        if let Some(Value::Array(d)) = data.get("display") {
            for (k, v) in d.iter() {
                if let Value::Array(display) = v {
                    displays.push((
                        String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                        display.clone(),
                    ));
                }
            }
        }
        if !displays.iter().any(|(k, _)| k == "default") {
            return Err(ViewsError::Config(format!(
                "view {id} has no default display"
            )));
        }
        Ok(Self {
            label: text(data, "label"),
            status: data
                .get("status")
                .is_some_and(rupal_typed_data::php::to_bool),
            base_field: text(data, "base_field"),
            tag: text(data, "tag"),
            id,
            base_table,
            displays,
        })
    }

    /// Parses YAML (a config file or a `drush cget` export).
    ///
    /// # Errors
    ///
    /// Invalid YAML or config.
    pub fn from_yaml(yaml: &str) -> Result<Self, ViewsError> {
        match rupal_yaml::decode(yaml.as_bytes()) {
            Ok(Value::Array(a)) => Self::from_php(&a),
            Ok(_) => Err(ViewsError::Config("YAML is not a map".into())),
            Err(e) => Err(ViewsError::Config(e.to_string())),
        }
    }

    /// The display IDs in config order.
    pub fn display_ids(&self) -> impl Iterator<Item = &str> {
        self.displays.iter().map(|(k, _)| k.as_str())
    }

    /// A display with the default display behind it.
    pub fn display(&self, id: &str) -> Option<DisplayConfig<'_>> {
        let own = self
            .displays
            .iter()
            .find(|(k, _)| k == id)
            .map(|(_, d)| d)?;
        let default = self
            .displays
            .iter()
            .find(|(k, _)| k == "default")
            .map(|(_, d)| d)?;
        Some(DisplayConfig {
            id: id.to_owned(),
            own,
            default,
        })
    }
}

/// One display of a view.
#[derive(Debug, Clone)]
pub struct DisplayConfig<'a> {
    /// The display ID (`page_1`).
    pub id: String,
    own: &'a PhpArray,
    default: &'a PhpArray,
}

fn options(display: &PhpArray) -> Option<&PhpArray> {
    match display.get("display_options") {
        Some(Value::Array(o)) => Some(o),
        _ => None,
    }
}

impl DisplayConfig<'_> {
    /// `display_plugin` (`page`, `block`, `feed`, `default`).
    pub fn plugin(&self) -> String {
        text(self.own, "display_plugin")
    }

    /// `getOption($key)`: the display's own value when the display stores
    /// one, else the default display's (`isDefaulted()`). A display stores
    /// an option only when it overrides it (`defaults.<key>: false`, or a
    /// display plugin whose `defineOptions()` overrides it, like `feed`).
    pub fn option(&self, key: &str) -> Option<&Value> {
        if self.id != "default"
            && let Some(v) = options(self.own).and_then(|o| o.get(key))
        {
            return Some(v);
        }
        // DisplayPluginBase::defineOptions() of a display without a pager
        // (`usesPager()` FALSE: feed, attachment, entity_reference): the
        // pager is its own, `some` with PagerPluginBase's 10 items.
        if key == "pager"
            && matches!(
                self.plugin().as_str(),
                "feed" | "attachment" | "entity_reference" | "rest_export"
            )
        {
            return Some(own_pager());
        }
        // RestExport::defineOptions(): style and row are never defaults,
        // `serializer` and `data_entity`.
        if self.plugin() == "rest_export" {
            match key {
                "style" => return Some(rest_export_plugin("serializer")),
                "row" => return Some(rest_export_plugin("data_entity")),
                _ => {}
            }
        }
        options(self.default).and_then(|o| o.get(key))
    }

    /// An option that is an array (empty when missing).
    pub fn option_array(&self, key: &str) -> PhpArray {
        match self.option(key) {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        }
    }

    /// `cache_metadata` of the display.
    pub fn cache_metadata(&self) -> PhpArray {
        match self.own.get("cache_metadata") {
            Some(Value::Array(a)) => a.clone(),
            _ => PhpArray::new(),
        }
    }

    /// `isEnabled()`: `display_options.enabled` (TRUE when missing).
    pub fn is_enabled(&self) -> bool {
        options(self.own)
            .and_then(|o| o.get("enabled"))
            .is_none_or(rupal_typed_data::php::to_bool)
    }
}

/// The pager of a display without a pager (`some`, 10 items).
fn own_pager() -> &'static Value {
    static PAGER: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    PAGER.get_or_init(|| {
        let mut options = PhpArray::new();
        options.insert("items_per_page", Value::Int(10));
        options.insert("offset", Value::Int(0));
        let mut pager = PhpArray::new();
        pager.insert("type", Value::str("some"));
        pager.insert("options", Value::Array(options));
        Value::Array(pager)
    })
}

/// The `style` or `row` of a `rest_export` display that stores none.
fn rest_export_plugin(type_id: &'static str) -> &'static Value {
    static STYLE: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    static ROW: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    let cell = if type_id == "serializer" {
        &STYLE
    } else {
        &ROW
    };
    cell.get_or_init(|| {
        let mut plugin = PhpArray::new();
        plugin.insert("type", Value::str(type_id));
        Value::Array(plugin)
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn options_fall_back_to_the_default_display() {
        let view = ViewConfig::from_yaml(include_str!(
            "../tests/fixtures/views.view.promoted_content.yml"
        ))
        .unwrap();
        assert_eq!(view.base_table, "node_field_data");
        let page = view.display("page_1").unwrap();
        assert_eq!(page.plugin(), "page");
        assert_eq!(page.option("path").and_then(Value::as_str), Some("node"));
        // The pager comes from the default display; the feed overrides it.
        let pager = page.option_array("pager");
        assert_eq!(pager.get("type").and_then(Value::as_str), Some("full"));
        let feed = view.display("feed_1").unwrap();
        assert_eq!(
            feed.option_array("pager")
                .get("type")
                .and_then(Value::as_str),
            Some("some")
        );
    }
}
