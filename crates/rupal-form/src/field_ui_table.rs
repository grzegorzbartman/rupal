//! The `field_ui_table` element (`Drupal\field_ui\Element\FieldUiTable`) of the
//! Field UI display forms, and `image_button` (`ImageButton`) of their
//! plugin settings buttons.
//!
//! `tablePreRender()` orders the rows per region (parent and weight of each
//! row, `reduceOrder()`) and gives each row its HTML ID;
//! `preRenderRegionRows()` turns the rows into `#rows` with the region title
//! and message rows; `Table::preRenderTable()` then adds the classes and
//! the tabledrag settings. Rows of a parent row (field groups) are ordered,
//! but their indentation is not rendered (no contrib field groups yet).

use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_render::ElementInfoManager;

use crate::php::{self, children, get, set, to_str};

/// `FieldUiTable::tablePreRender`.
pub const TABLE_PRE_RENDER: &str = "Drupal\\field_ui\\Element\\FieldUiTable::tablePreRender";
/// `FieldUiTable::preRenderRegionRows`.
pub const PRE_RENDER_REGION_ROWS: &str =
    "Drupal\\field_ui\\Element\\FieldUiTable::preRenderRegionRows";
/// `ImageButton::preRenderButton`.
pub const IMAGE_BUTTON_PRE_RENDER: &str =
    "Drupal\\Core\\Render\\Element\\ImageButton::preRenderButton";

/// Registers `field_ui_table` (after `table`) and `image_button` (after
/// `submit`).
pub fn register_info(info: &mut ElementInfoManager) {
    let mut t = info.get_info("table");
    t.remove("#defaults_loaded");
    let mut regions = PhpArray::new();
    regions.insert("", Value::Array(PhpArray::new()));
    t.insert("#regions", Value::Array(regions));
    t.insert("#theme", Value::str("field_ui_table"));
    let mut pre = PhpArray::new();
    pre.push(Value::str(TABLE_PRE_RENDER));
    pre.push(Value::str(PRE_RENDER_REGION_ROWS));
    if let Some(Value::Array(old)) = t.get("#pre_render") {
        for (_, v) in old.iter() {
            pre.push(v.clone());
        }
    }
    t.insert("#pre_render", Value::Array(pre));
    info.register("field_ui_table", t);

    let submit = info.get_info("submit");
    let mut b = PhpArray::new();
    b.insert("#return_value", Value::Bool(true));
    b.insert("#has_garbage_value", Value::Bool(true));
    b.insert("#src", Value::Null);
    b.insert("#theme_wrappers", php::list(&["input__image_button"]));
    for (k, v) in submit.iter() {
        if b.get(k.clone()).is_none()
            && !matches!(k, ArrayKey::Str(s) if s.as_slice() == b"#defaults_loaded")
        {
            b.insert(k.clone(), v.clone());
        }
    }
    b.insert(
        "#process",
        php::list(&[
            "Drupal\\Core\\Render\\Element\\ImageButton::processButton",
            "Drupal\\Core\\Render\\Element\\ImageButton::processAjaxForm",
        ]),
    );
    b.insert("#pre_render", php::list(&[IMAGE_BUTTON_PRE_RENDER]));
    b.insert(
        "#value_callback",
        Value::str("Drupal\\Core\\Render\\Element\\ImageButton::valueCallback"),
    );
    b.remove("#submit_button");
    info.register("image_button", b);
}

/// `ImageButton::preRenderButton()` (the file URL of `#src` is
/// `/<path>`).
pub fn image_button_pre_render(mut el: PhpArray) -> PhpArray {
    php::arr_mut(&mut el, "#attributes").insert("type", Value::str("image"));
    for (prop, attr) in [("#id", "id"), ("#name", "name"), ("#value", "value")] {
        if let Some(v) = get(&el, prop).cloned()
            && !matches!(v, Value::Null)
        {
            let attrs = php::arr_mut(&mut el, "#attributes");
            if attrs.get(attr).is_none() {
                attrs.insert(attr, v);
            }
        }
    }
    let src = php::str_of(&el, "#src");
    let src = if src.starts_with('/') || src.contains("://") {
        src
    } else {
        format!("/{src}")
    };
    php::arr_mut(&mut el, "#attributes").insert("src", Value::str(&src));
    if let Some(t) = get(&el, "#title").cloned()
        && !rupal_render::markup::php_empty(&t)
    {
        let attrs = php::arr_mut(&mut el, "#attributes");
        attrs.insert("alt", t.clone());
        attrs.insert("title", t);
    }
    let attrs = php::arr_mut(&mut el, "#attributes");
    php::push(attrs, "class", Value::str("image-button"));
    let bt = php::str_of(&el, "#button_type");
    let attrs = php::arr_mut(&mut el, "#attributes");
    if !bt.is_empty() {
        php::push(attrs, "class", Value::str(&format!("image-button--{bt}")));
    }
    php::push(attrs, "class", Value::str("js-form-submit"));
    php::push(attrs, "class", Value::str("form-submit"));
    if php::truthy(attrs, "disabled") {
        php::push(attrs, "class", Value::str("is-disabled"));
    }
    el
}

/// A node of the region tree: name, weight, children.
#[derive(Debug, Default)]
struct Node {
    name: String,
    weight: f64,
    children: Vec<Node>,
}

/// `FieldUiTable::reduceOrder()`: depth first, children by weight (stable).
fn reduce_order(node: &mut Node, out: &mut Vec<String>) {
    if !node.name.is_empty() {
        out.push(node.name.clone());
    }
    node.children.sort_by(|a, b| {
        a.weight
            .partial_cmp(&b.weight)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for c in &mut node.children {
        reduce_order(c, out);
    }
}

fn insert_at(root: &mut Node, path: &[String], node: Node) {
    let mut cur = root;
    for key in path {
        let pos = cur.children.iter().position(|c| &c.name == key);
        cur = match pos {
            Some(i) => &mut cur.children[i],
            None => {
                cur.children.push(Node {
                    name: key.clone(),
                    ..Node::default()
                });
                let last = cur.children.len() - 1;
                &mut cur.children[last]
            }
        };
    }
    cur.children.push(node);
}

fn value_at<'a>(row: &'a PhpArray, path: &[&str]) -> Option<&'a Value> {
    let (last, init) = path.split_last()?;
    let mut cur = row;
    for k in init {
        cur = match cur.get(*k) {
            Some(Value::Array(a)) => a,
            _ => return None,
        };
    }
    cur.get(*last)
}

/// `FieldUiTable::tablePreRender()` with a tabledrag counter of its own
/// (tests and renderers without a request).
pub fn table_pre_render(el: PhpArray) -> PhpArray {
    table_pre_render_with(el, &crate::admin_elements::TabledragCounter::default())
}

/// `FieldUiTable::tablePreRender()` with the request's tabledrag counter.
/// Like PHP it attaches the `#tabledrag` settings itself, and
/// `Table::preRenderTable()` attaches them again after it: the
/// `drupalSettings.tableDrag` groups have each entry twice (keys 0-2 and
/// 3-5 for the three groups of the display overview).
pub fn table_pre_render_with(
    mut el: PhpArray,
    counter: &crate::admin_elements::TabledragCounter,
) -> PhpArray {
    let regions = php::arr(&el, "#regions");
    let region_names: Vec<String> = regions.iter().map(|(k, _)| php::key_str(k)).collect();
    let mut trees: Vec<(String, Node)> = region_names
        .iter()
        .map(|r| (r.clone(), Node::default()))
        .collect();
    let mut parents: Vec<(String, Vec<String>)> = Vec::new();
    let mut list: Vec<ArrayKey> = children(&el, false);
    let mut js_settings = PhpArray::new();
    while !list.is_empty() {
        let before = list.len();
        let mut rest = Vec::new();
        for key in list {
            let name = php::key_str(&key);
            let Some(Value::Array(row)) = el.get(key.clone()) else {
                continue;
            };
            let parent = value_at(row, &["parent_wrapper", "parent", "#value"])
                .map(to_str)
                .unwrap_or_default();
            let known = parents
                .iter()
                .find(|(n, _)| *n == parent)
                .map(|(_, p)| p.clone());
            if !parent.is_empty() && known.is_none() {
                rest.push(key);
                continue;
            }
            let path = match known {
                Some(mut p) if !parent.is_empty() => {
                    p.push(parent.clone());
                    p
                }
                _ => Vec::new(),
            };
            parents.push((name.clone(), path.clone()));
            let mut region = value_at(row, &["region", "#value"])
                .map(to_str)
                .unwrap_or_default();
            if !region_names.contains(&region) {
                region = if region_names.iter().any(|r| r == "hidden") {
                    "hidden".to_owned()
                } else {
                    region_names.first().cloned().unwrap_or_default()
                };
            }
            let weight = value_at(row, &["weight", "#value"])
                .map(|w| to_str(w).trim().parse::<f64>().unwrap_or(0.0))
                .unwrap_or(0.0);
            if let Some((_, tree)) = trees.iter_mut().find(|(r, _)| *r == region) {
                insert_at(
                    tree,
                    &path,
                    Node {
                        name: name.clone(),
                        weight,
                        children: Vec::new(),
                    },
                );
            }
            let id = rupal_component::html::get_class(&name);
            let row_type = php::str_of(row, "#row_type");
            let js = php::arr(row, "#js_settings");
            let has_js = row.contains_key("#js_settings");
            if let Some(Value::Array(row)) = el.get_mut(key) {
                php::arr_mut(row, "#attributes").insert("id", Value::str(&id));
                if has_js {
                    let mut s = js;
                    for (k, v) in [
                        ("rowHandler", Value::str(&row_type)),
                        ("name", Value::str(&name)),
                        ("region", Value::str(&region)),
                    ] {
                        if s.get(k).is_none() {
                            s.insert(k, v);
                        }
                    }
                    set(row, "#js_settings", Value::Array(s.clone()));
                    js_settings.insert(id.as_str(), Value::Array(s));
                }
            }
        }
        if rest.len() == before {
            // Unknown parents: PHP loops forever; stop here.
            break;
        }
        list = rest;
    }
    let mut regions = regions;
    for (name, mut tree) in trees {
        let mut order = Vec::new();
        reduce_order(&mut tree, &mut order);
        let mut l = PhpArray::new();
        for n in order {
            l.push(Value::str(&n));
        }
        if let Some(Value::Array(r)) = regions.get_mut(name.as_str()) {
            r.insert("rows_order", Value::Array(l));
        }
    }
    el.insert("#regions", Value::Array(regions));
    let settings = php::arr_mut(php::arr_mut(&mut el, "#attached"), "drupalSettings");
    settings.insert("fieldUIRowsData", Value::Array(js_settings));
    let tabledrag = php::arr(&el, "#tabledrag");
    if !tabledrag.is_empty()
        && let Some(table_id) = php::get(&php::arr(&el, "#attributes"), "id").map(php::to_str)
    {
        for (_, options) in tabledrag.iter() {
            let Value::Array(o) = options else { continue };
            crate::admin_elements::attach_tabledrag(&mut el, o, &table_id, counter);
        }
    }
    el
}

/// `FieldUiTable::preRenderRegionRows()`.
pub fn pre_render_region_rows(mut el: PhpArray) -> PhpArray {
    let mut columns = 0i64;
    for (_, h) in php::arr(&el, "#header").iter() {
        columns += match h {
            Value::Array(a) => a.get("colspan").and_then(Value::as_int).unwrap_or(1),
            _ => 1,
        };
    }
    let mut rows = PhpArray::new();
    for k in children(&el, false) {
        if let Some(v) = el.remove(k.clone()) {
            rows.insert(k, v);
        }
    }
    let mut out = php::arr(&el, "#rows");
    for (region_key, region) in php::arr(&el, "#regions").iter() {
        let Value::Array(region) = region else {
            continue;
        };
        let class = rupal_component::html::get_class(&php::key_str(region_key));
        let message_row = |data: Value, classes: Vec<String>| {
            let mut cell = PhpArray::new();
            cell.insert("data", data);
            cell.insert("colspan", Value::Int(columns));
            let mut d = PhpArray::new();
            d.push(Value::Array(cell));
            let mut r = PhpArray::new();
            r.insert("class", php::list(&classes));
            r.insert("no_striping", Value::Bool(true));
            r.insert("data", Value::Array(d));
            Value::Array(r)
        };
        if let Some(title) = region.get("title")
            && rupal_render::markup::php_empty(region.get("invisible").unwrap_or(&Value::Null))
        {
            out.push(message_row(
                title.clone(),
                vec!["region-title".into(), format!("region-{class}-title")],
            ));
        }
        let order = php::arr(region, "rows_order");
        if let Some(message) = region.get("message") {
            let state = if order.is_empty() {
                "region-empty"
            } else {
                "region-populated"
            };
            out.push(message_row(
                message.clone(),
                vec![
                    "region-message".into(),
                    format!("region-{class}-message"),
                    state.into(),
                ],
            ));
        }
        for (_, name) in order.iter() {
            let Some(Value::Array(element)) = rows.get(to_str(name).as_str()) else {
                continue;
            };
            let mut row = PhpArray::new();
            row.insert("data", Value::Array(PhpArray::new()));
            if let Some(Value::Array(attrs)) = element.get("#attributes") {
                for (k, v) in attrs.iter() {
                    if row.get(k.clone()).is_none() {
                        row.insert(k.clone(), v.clone());
                    }
                }
            }
            let mut data = PhpArray::new();
            for ck in children(element, false) {
                let Some(Value::Array(child)) = element.get(ck) else {
                    continue;
                };
                if php::str_of(child, "#type") == "value" {
                    continue;
                }
                let mut cell = PhpArray::new();
                cell.insert("data", Value::Array(child.clone()));
                if let Some(Value::Array(ca)) = child.get("#cell_attributes") {
                    for (k, v) in ca.iter() {
                        if cell.get(k.clone()).is_none() {
                            cell.insert(k.clone(), v.clone());
                        }
                    }
                }
                data.push(Value::Array(cell));
            }
            row.insert("data", Value::Array(data));
            out.push(Value::Array(row));
        }
    }
    el.insert("#rows", Value::Array(out));
    el
}
