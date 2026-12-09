//! The plugin definitions of `menu_link_content` entities:
//! `MenuLinkContent::getPluginDefinition()` (one entity, used by the
//! entity's `postSave()` in `rupal-module-menu-link-content`) and
//! `MenuLinkContentDeriver::getDerivativeDefinitions()` (the entities with
//! `rediscover = 1`, the links of `MenuLinkManager::rebuild()`).
//!
//! The URL of the link is `Url::fromUri($uri, $options)` of the `link` field
//! item (`LinkItem::getUrl()`); `internal:` paths go through the path
//! validator, which the caller gives as a closure (the route table).

use rupal_php_compat::{PhpArray, Value};

use crate::MenuError;
use crate::links::MenuLinkDefinition;
use crate::title::Title;

/// `MenuLinkContent` plugin class (`menu_tree.class`).
pub const PLUGIN_CLASS: &str = "Drupal\\menu_link_content\\Plugin\\Menu\\MenuLinkContent";
/// `form_class` of the plugin definition.
pub const FORM_CLASS: &str = "\\Drupal\\menu_link_content\\Form\\MenuLinkContentForm";
/// The provider of the definitions (`menu_tree.provider`).
pub const PROVIDER: &str = "menu_link_content";

/// The fields of a `menu_link_content` entity that its plugin definition
/// reads (the default translation).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MenuLinkContentFields {
    /// The entity ID.
    pub id: i64,
    /// The UUID (the derivative ID: `menu_link_content:<uuid>`).
    pub uuid: String,
    /// `menu_name`.
    pub menu_name: String,
    /// `link.uri`.
    pub uri: String,
    /// `link.options` (unserialized).
    pub link_options: PhpArray,
    /// `title`.
    pub title: String,
    /// `description`; `None` when the field is empty (NULL).
    pub description: Option<String>,
    /// `weight`.
    pub weight: i64,
    /// `enabled`.
    pub enabled: bool,
    /// `expanded`.
    pub expanded: bool,
    /// `parent` (a plugin ID or `''`).
    pub parent: String,
}

/// The path validator of `Url::fromUri('internal:...')`
/// (`PathValidator::getUrlIfValidWithoutAccessCheck()`): the route name
/// and the raw parameters of a path (with its leading slash), `None` when
/// no route matches.
pub type PathMatcher<'a> = &'a (dyn Fn(&str) -> Option<(String, PhpArray)> + Sync);

/// The URL parts of `Url::fromUri()`: `(route name, route parameters, url,
/// options)`; an unrouted URL has an empty route name.
fn url_from_uri(
    uri: &str,
    options: &PhpArray,
    match_path: PathMatcher<'_>,
) -> (String, PhpArray, String, PhpArray) {
    let mut options = options.clone();
    if options
        .get("fragment")
        .is_some_and(|f| f.as_str() == Some(""))
    {
        options.remove("fragment");
    }
    let Some((scheme, rest)) = uri.split_once(':') else {
        return (String::new(), PhpArray::new(), uri.to_owned(), options);
    };
    // parse_url(): `#fragment`, then `?query`.
    let (rest, fragment) = rest.split_once('#').unwrap_or((rest, ""));
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let mut uri_options = options.clone();
    if !fragment.is_empty() && uri_options.get("fragment").is_none() {
        uri_options.insert("fragment", Value::str(fragment));
    }
    if !query.is_empty() {
        let parsed = rupal_component::php::parse_str(query.as_bytes());
        let merged = match uri_options.get("query") {
            Some(Value::Array(existing)) => {
                let mut q = existing.clone();
                for (k, v) in parsed.iter() {
                    if q.get(k.clone()).is_none() {
                        q.insert(k.clone(), v.clone());
                    }
                }
                q
            }
            _ => parsed,
        };
        uri_options.insert("query", Value::Array(merged));
    }
    match scheme {
        "entity" => {
            let (entity_type, id) = path.split_once('/').unwrap_or((path, ""));
            let mut params = PhpArray::new();
            params.insert(entity_type, Value::str(id));
            (
                format!("entity.{entity_type}.canonical"),
                params,
                String::new(),
                uri_options,
            )
        }
        "route" => {
            let (route, params) = path.split_once(';').unwrap_or((path, ""));
            let params = if params.is_empty() {
                PhpArray::new()
            } else {
                rupal_component::php::parse_str(params.as_bytes())
            };
            (route.to_owned(), params, String::new(), uri_options)
        }
        "internal" => {
            // fromInternalUri(): `<none>`, `<front>`, else the path
            // validator, else `base:<path>`.
            let special = match path {
                "" => Some("<none>"),
                "/" => Some("<front>"),
                _ => None,
            };
            if let Some(route) = special {
                return (
                    route.to_owned(),
                    PhpArray::new(),
                    String::new(),
                    uri_options,
                );
            }
            let stripped = path.strip_prefix('/').unwrap_or(path);
            match match_path(&format!("/{stripped}")) {
                // PathValidator::getUrl(): `['query' => $request->query->all()]`.
                Some((route, params)) => {
                    if uri_options.get("query").is_none() {
                        uri_options.insert("query", Value::Array(PhpArray::new()));
                    }
                    (route, params, String::new(), uri_options)
                }
                None => (
                    String::new(),
                    PhpArray::new(),
                    format!("base:{stripped}"),
                    uri_options,
                ),
            }
        }
        // `base:` and external URIs: the URI as it is, the options of the
        // link; an external one gets `external`.
        _ => {
            if scheme != "base" {
                options.insert("external", Value::Bool(true));
            }
            (String::new(), PhpArray::new(), uri.to_owned(), options)
        }
    }
}

/// `MenuLinkContent::getPluginDefinition()`. The ID is
/// `menu_link_content:<uuid>`.
pub fn plugin_definition(
    fields: &MenuLinkContentFields,
    match_path: PathMatcher<'_>,
) -> MenuLinkDefinition {
    let mut d = MenuLinkDefinition::new(&format!("{PROVIDER}:{}", fields.uuid));
    d.class = PLUGIN_CLASS.into();
    d.menu_name.clone_from(&fields.menu_name);
    let (route, params, url, options) = url_from_uri(&fields.uri, &fields.link_options, match_path);
    d.route_name = route;
    d.route_parameters = params;
    d.url = url;
    d.options = options;
    d.title = Title::Plain(fields.title.clone());
    d.description = Title::Plain(fields.description.clone().unwrap_or_default());
    d.weight = fields.weight;
    d.metadata
        .insert("entity_id", Value::str(&fields.id.to_string()));
    d.form_class = FORM_CLASS.into();
    d.enabled = fields.enabled;
    d.expanded = fields.expanded;
    d.provider = PROVIDER.into();
    d.parent.clone_from(&fields.parent);
    d
}

/// `MenuLinkContentDeriver::getDerivativeDefinitions()`: the plugin
/// definitions of the entities with `rediscover = 1`, in entity ID order,
/// with the UUID as the (derivative) ID.
///
/// # Errors
///
/// [`MenuError::Database`] for a query error; [`MenuError::Data`] for link
/// options that do not unserialize.
pub async fn rediscovered_definitions(
    conn: &rupal_database::Connection,
    match_path: PathMatcher<'_>,
) -> Result<Vec<MenuLinkDefinition>, MenuError> {
    let rows = conn
        .fetch_all(
            "SELECT [b].[uuid] AS [uuid], [d].* FROM {menu_link_content_data} [d] \
             INNER JOIN {menu_link_content} [b] ON [b].[id] = [d].[id] \
             WHERE [d].[rediscover] = 1 AND [d].[default_langcode] = 1 ORDER BY [d].[id]",
            &rupal_database::Args::default(),
        )
        .await
        .map_err(|e| MenuError::Database(e.to_string()))?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let s = |c: &str| r.get(c).and_then(rupal_database::Value::to_php_string);
        let i = |c: &str| r.get_i64(c).unwrap_or(0);
        let link_options = match r.get("link__options") {
            Some(rupal_database::Value::Bytes(b)) => unserialize_options(b)?,
            Some(rupal_database::Value::Str(t)) => unserialize_options(t.as_bytes())?,
            _ => PhpArray::new(),
        };
        let fields = MenuLinkContentFields {
            id: i("id"),
            uuid: s("uuid").unwrap_or_default(),
            menu_name: s("menu_name").unwrap_or_default(),
            uri: s("link__uri").unwrap_or_default(),
            link_options,
            title: s("title").unwrap_or_default(),
            description: s("description"),
            weight: i("weight"),
            enabled: i("enabled") != 0,
            expanded: i("expanded") != 0,
            parent: s("parent").unwrap_or_default(),
        };
        let mut d = plugin_definition(&fields, match_path);
        d.id = fields.uuid;
        out.push(d);
    }
    Ok(out)
}

/// The plugin definitions of `menu_link_content` revisions (the default
/// translation), in revision ID order: what
/// `WorkspacesMenuTreeStorage::loadLinks()` reads of the revisions that the
/// active workspace tracks (`loadMultipleRevisions()`,
/// `getPluginDefinition()`). The fields
/// that are not revisionable (`menu_name`, `weight`, `expanded`, `parent`)
/// come from the data table; `loadLinks()` does not use them.
///
/// # Errors
///
/// [`MenuError::Database`] for a query error; [`MenuError::Data`] for link
/// options that do not unserialize.
pub async fn revision_definitions(
    conn: &rupal_database::Connection,
    revision_ids: &[i64],
    match_path: PathMatcher<'_>,
) -> Result<Vec<MenuLinkDefinition>, MenuError> {
    if revision_ids.is_empty() {
        return Ok(Vec::new());
    }
    let list: Vec<String> = revision_ids.iter().map(i64::to_string).collect();
    let rows = conn
        .fetch_all(
            &format!(
                "SELECT [b].[uuid] AS [uuid], [r].[id] AS [id], [r].[title] AS [title], \
                 [r].[description] AS [description], [r].[enabled] AS [enabled], \
                 [r].[link__uri] AS [link__uri], [r].[link__options] AS [link__options], \
                 [d].[menu_name] AS [menu_name], [d].[weight] AS [weight], \
                 [d].[expanded] AS [expanded], [d].[parent] AS [parent] \
                 FROM {{menu_link_content_field_revision}} [r] \
                 INNER JOIN {{menu_link_content}} [b] ON [b].[id] = [r].[id] \
                 INNER JOIN {{menu_link_content_data}} [d] ON [d].[id] = [r].[id] AND [d].[default_langcode] = 1 \
                 WHERE [r].[revision_id] IN ({}) AND [r].[default_langcode] = 1 ORDER BY [r].[revision_id]",
                list.join(", ")
            ),
            &rupal_database::Args::default(),
        )
        .await
        .map_err(|e| MenuError::Database(e.to_string()))?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let s = |c: &str| r.get(c).and_then(rupal_database::Value::to_php_string);
        let i = |c: &str| r.get_i64(c).unwrap_or(0);
        let link_options = match r.get("link__options") {
            Some(rupal_database::Value::Bytes(b)) => unserialize_options(b)?,
            Some(rupal_database::Value::Str(t)) => unserialize_options(t.as_bytes())?,
            _ => PhpArray::new(),
        };
        let fields = MenuLinkContentFields {
            id: i("id"),
            uuid: s("uuid").unwrap_or_default(),
            menu_name: s("menu_name").unwrap_or_default(),
            uri: s("link__uri").unwrap_or_default(),
            link_options,
            title: s("title").unwrap_or_default(),
            description: s("description"),
            weight: i("weight"),
            enabled: i("enabled") != 0,
            expanded: i("expanded") != 0,
            parent: s("parent").unwrap_or_default(),
        };
        out.push(plugin_definition(&fields, match_path));
    }
    Ok(out)
}

fn unserialize_options(bytes: &[u8]) -> Result<PhpArray, MenuError> {
    match rupal_php_compat::unserialize(bytes) {
        Ok(Value::Array(a)) => Ok(a),
        Ok(_) => Ok(PhpArray::new()),
        Err(e) => Err(MenuError::Data(format!(
            "menu_link_content_data.link__options: {e}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matcher(path: &str) -> Option<(String, PhpArray)> {
        match path {
            "/node/add" => {
                let mut p = PhpArray::new();
                p.insert("entity_type_id", Value::str("node"));
                Some(("node.add_page".into(), p))
            }
            "/user/login" => Some(("user.login".into(), PhpArray::new())),
            _ => None,
        }
    }

    fn def(uri: &str, options: PhpArray) -> MenuLinkDefinition {
        plugin_definition(
            &MenuLinkContentFields {
                id: 1,
                uuid: "u".into(),
                uri: uri.into(),
                link_options: options,
                ..MenuLinkContentFields::default()
            },
            &matcher,
        )
    }

    fn ser(a: &PhpArray) -> String {
        String::from_utf8(rupal_php_compat::serialize(&Value::Array(a.clone()))).unwrap_or_default()
    }

    #[test]
    fn urls_of_the_link_schemes_as_php_stores_them() {
        // Values of PHP's menu_tree rows (tests/fixtures/menu_rebuild).
        let d = def("internal:/node/add", PhpArray::new());
        assert_eq!(d.route_name, "node.add_page");
        assert_eq!(ser(&d.options), "a:1:{s:5:\"query\";a:0:{}}");
        let mut attrs = PhpArray::new();
        let mut target = PhpArray::new();
        target.insert("target", Value::str("_blank"));
        attrs.insert("attributes", Value::Array(target));
        let d = def("internal:/user/login", attrs);
        assert_eq!(
            ser(&d.options),
            "a:2:{s:10:\"attributes\";a:1:{s:6:\"target\";s:6:\"_blank\";}s:5:\"query\";a:0:{}}"
        );
        let d = def("internal:/node?type=article", PhpArray::new());
        assert_eq!((d.route_name.as_str(), d.url.as_str()), ("", "base:node"));
        assert_eq!(
            ser(&d.options),
            "a:1:{s:5:\"query\";a:1:{s:4:\"type\";s:7:\"article\";}}"
        );
        let d = def("internal:/", PhpArray::new());
        assert_eq!(
            (d.route_name.as_str(), ser(&d.options).as_str()),
            ("<front>", "a:0:{}")
        );
        let d = def("entity:node/1", PhpArray::new());
        assert_eq!(d.route_name, "entity.node.canonical");
        assert_eq!(ser(&d.route_parameters), "a:1:{s:4:\"node\";s:1:\"1\";}");
        assert_eq!(ser(&d.options), "a:0:{}");
        let d = def("route:<nolink>", PhpArray::new());
        assert_eq!(
            (d.route_name.as_str(), ser(&d.options).as_str()),
            ("<nolink>", "a:0:{}")
        );
        let d = def("https://example.com/x", PhpArray::new());
        assert_eq!(d.url, "https://example.com/x");
        assert_eq!(ser(&d.options), "a:1:{s:8:\"external\";b:1;}");
    }
}
