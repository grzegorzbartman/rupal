//! `TableSort` (`core/lib/Drupal/Core/Utility/TableSort.php`): the sort of a
//! table whose header cells name a `field`, read from `?order=` (the header
//! label) and `?sort=` (`asc`/`desc`), and the sortable header cells.
//!
//! PHP sorts in `ThemePreprocess::preprocessTable()`; Rupal's table
//! preprocess does not (`rupal_theme::preprocess::preprocess_table`), so a
//! controller calls [`context`] for the query (`orderByHeader()`,
//! `tableSort()`) and [`header`] for the `#header` of its table.

use rupal_php_compat::{PhpArray, Value};

use crate::PageContext;
use crate::admin_list::{arr, list};

/// `TableSort::getContextFromRequest()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableSortContext {
    /// `name`: the label (`data`) of the sorted column (`''`: none).
    pub name: String,
    /// `sql`: the `field` of the sorted column (`''`: none).
    pub sql: String,
    /// `sort`: `asc` or `desc`.
    pub sort: &'static str,
}

impl TableSortContext {
    /// The SQL direction (`ASC`, `DESC`).
    #[must_use]
    pub fn direction(&self) -> &'static str {
        if self.sort == "desc" { "DESC" } else { "ASC" }
    }
}

fn text(v: Option<&Value>) -> Option<String> {
    v.map(rupal_form::php::to_str)
}

/// `TableSort::getOrder()` + `getSort()` for a `#header` and the query of
/// the request.
#[must_use]
pub fn context(header: &PhpArray, query: &[(String, String)]) -> TableSortContext {
    let get = |k: &str| query.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let order = get("order").unwrap_or_default();
    let cells: Vec<&PhpArray> = header
        .iter()
        .filter_map(|(_, c)| match c {
            Value::Array(a) => Some(a),
            _ => None,
        })
        .collect();
    let mut default: Option<&PhpArray> = None;
    for cell in &cells {
        if text(cell.get("data")).is_some_and(|d| d == order) {
            default = Some(cell);
            break;
        }
        if default.is_none() && text(cell.get("sort")).is_some_and(|s| s == "asc" || s == "desc") {
            default = Some(cell);
        }
    }
    if default.is_none() {
        default = cells.iter().copied().find(|c| c.get("field").is_some());
    }
    let name = default
        .and_then(|c| text(c.get("data")))
        .unwrap_or_default();
    let sql = default
        .and_then(|c| text(c.get("field")))
        .unwrap_or_default();
    let sort = match get("sort") {
        Some(s) if s.eq_ignore_ascii_case("desc") => "desc",
        Some(_) => "asc",
        None => cells
            .iter()
            .find(|c| text(c.get("data")).is_some_and(|d| d == name) && c.get("sort").is_some())
            .and_then(|c| text(c.get("sort")))
            .map_or("asc", |s| if s == "desc" { "desc" } else { "asc" }),
    };
    TableSortContext { name, sql, sort }
}

/// `ThemePreprocess::preprocessTable()`'s `TableSort::header()` call for
/// every cell of a `#header`: a cell with `field` gets a link to the
/// current page (`?sort=`, `?order=`, the other query parameters kept)
/// titled "sort by …"; the sorted column also gets `aria-sort`, the class
/// `is-active` and the `tablesort_indicator`. `field`, `sort` and
/// `initial_click_sort` are removed; other keys stay attributes, as in PHP.
#[must_use]
pub fn header(ctx: &PageContext, header: &PhpArray, ts: &TableSortContext) -> PhpArray {
    let mut out = PhpArray::new();
    for (key, cell) in header.iter() {
        let Value::Array(c) = cell else {
            out.insert(key.clone(), cell.clone());
            continue;
        };
        if c.get("field").is_none() {
            out.insert(key.clone(), cell.clone());
            continue;
        }
        let mut attrs = c.clone();
        let label = text(attrs.remove("data").as_ref()).unwrap_or_default();
        let initial = text(attrs.get("initial_click_sort")).unwrap_or_else(|| "asc".into());
        attrs.remove("field");
        attrs.remove("sort");
        attrs.remove("initial_click_sort");
        let (next, indicator) = if label == ts.name {
            attrs.insert(
                "aria-sort",
                Value::str(if ts.sort == "asc" {
                    "ascending"
                } else {
                    "descending"
                }),
            );
            let mut classes = match attrs.get("class") {
                Some(Value::Array(a)) => a.clone(),
                _ => PhpArray::new(),
            };
            classes.push(Value::str("is-active"));
            attrs.insert("class", Value::Array(classes));
            let next = if ts.sort == "asc" { "desc" } else { "asc" };
            (next.to_owned(), Some(next))
        } else {
            (initial, None)
        };
        // getQueryParameters(): the query without `sort`, `order` (and `q`).
        let mut q = PhpArray::new();
        for (k, v) in ctx
            .request
            .query
            .iter()
            .filter(|(k, _)| k != "sort" && k != "order" && k != "q")
        {
            q.insert(k.as_str(), Value::str(v));
        }
        q.insert("sort", Value::str(&next));
        q.insert("order", Value::str(&label));
        let options = arr(&[
            (
                "attributes",
                Value::Array(arr(&[
                    (
                        "title",
                        rupal_form::php::t("sort by @s", &[("@s", Value::str(&label))]),
                    ),
                    ("rel", Value::str("nofollow")),
                ])),
            ),
            ("query", Value::Array(q)),
        ]);
        // `<current>`: the route of the request with its raw parameters.
        let mut params = PhpArray::new();
        for (k, v) in &ctx.request.raw_parameters {
            params.insert(k.as_str(), Value::str(v));
        }
        let url = rupal_routing::Url::from_route(&ctx.request.route, params, options);
        let escaped = Value::Array(arr(&[(
            "#markup",
            Value::str(&rupal_component::html::escape(&label)),
        )]));
        let title = match indicator {
            Some(style) => Value::Array(arr(&[
                ("label", escaped),
                (
                    "indicator",
                    Value::Array(arr(&[
                        ("#theme", Value::str("tablesort_indicator")),
                        ("#style", Value::str(style)),
                    ])),
                ),
            ])),
            None => escaped,
        };
        attrs.insert(
            "data",
            Value::Array(arr(&[
                ("#type", Value::str("link")),
                ("#title", title),
                ("#url", rupal_theme::values::url_value(&url)),
            ])),
        );
        out.insert(key.clone(), Value::Array(attrs));
    }
    out
}

/// The library that `preprocessTablesortIndicator()` attaches (a table
/// with a sorted column).
#[must_use]
pub fn attached() -> Value {
    Value::Array(arr(&[(
        "library",
        list(&[rupal_template::library_map::core::DRUPAL_TABLESORT]),
    )]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(pairs: &[(&str, &str)]) -> Value {
        let mut a = PhpArray::new();
        for (k, v) in pairs {
            a.insert(*k, Value::str(v));
        }
        Value::Array(a)
    }

    fn user_header() -> PhpArray {
        // UserListBuilder::buildHeader().
        let mut h = PhpArray::new();
        h.insert("username", cell(&[("data", "Username"), ("field", "name")]));
        h.insert("status", cell(&[("data", "Status"), ("field", "status")]));
        h.insert("roles", cell(&[("data", "Roles")]));
        h.insert(
            "created",
            cell(&[
                ("data", "Member for"),
                ("field", "created"),
                ("sort", "desc"),
            ]),
        );
        h.insert(
            "access",
            cell(&[("data", "Last access"), ("field", "access")]),
        );
        h.insert("operations", Value::str("Operations"));
        h
    }

    fn q(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    #[test]
    fn default_is_the_cell_with_a_sort() {
        let ts = context(&user_header(), &[]);
        assert_eq!(ts.name, "Member for");
        assert_eq!(ts.sql, "created");
        assert_eq!(ts.sort, "desc");
    }

    #[test]
    fn order_from_the_query_and_sort_defaults_to_asc() {
        let ts = context(&user_header(), &q(&[("order", "Username")]));
        assert_eq!(
            (ts.name.as_str(), ts.sql.as_str(), ts.sort),
            ("Username", "name", "asc")
        );
        let ts = context(&user_header(), &q(&[("order", "Status"), ("sort", "DESC")]));
        assert_eq!((ts.sql.as_str(), ts.direction()), ("status", "DESC"));
        // An unknown label: the default column; any sort but desc is asc.
        let ts = context(&user_header(), &q(&[("order", "x"), ("sort", "up")]));
        assert_eq!((ts.sql.as_str(), ts.sort), ("created", "asc"));
    }

    #[test]
    fn without_a_sort_key_the_first_field_cell() {
        let mut h = PhpArray::new();
        h.insert("a", Value::str(""));
        h.insert("b", cell(&[("data", "Type"), ("field", "w.type")]));
        let ts = context(&h, &[]);
        assert_eq!(
            (ts.name.as_str(), ts.sql.as_str(), ts.sort),
            ("Type", "w.type", "asc")
        );
    }
}
