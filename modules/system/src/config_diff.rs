//! `ConfigController::diff()` of the `config` module (`config.diff`,
//! `config.diff_collection`; the module has no crate of its own): the
//! differences between the active configuration and the sync directory of
//! one configuration object, as `ConfigManager::diff()` (both sides as YAML
//! lines, "File added"/"File removed" for a missing side) formatted by
//! `Drupal\Core\Diff\DiffFormatter` (a table of rows, context lines from
//! `system.diff`, word-level changes).

use rupal_component::diff::{Diff, DiffFormatter, DiffOpType, WordLevelDiff};
use rupal_component::html::escape;
use rupal_form::php::t;
use rupal_installer::config_importer::StorageData;
use rupal_page::admin_list::{self, arr};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

fn list(values: Vec<Value>) -> Value {
    let mut a = PhpArray::new();
    for v in values {
        a.push(v);
    }
    Value::Array(a)
}

fn cell(line: &str, class: &str) -> Value {
    Value::Array(arr(&[
        ("data", Value::Array(arr(&[("#markup", Value::str(line))]))),
        ("class", Value::str(class)),
    ]))
}

fn marker(m: &str) -> Value {
    Value::Array(arr(&[
        ("data", Value::str(m)),
        ("class", Value::str("diff-marker")),
    ]))
}

fn added(line: &str) -> [Value; 2] {
    [marker("+"), cell(line, "diff-context diff-addedline")]
}

fn deleted(line: &str) -> [Value; 2] {
    [marker("-"), cell(line, "diff-context diff-deletedline")]
}

fn context(line: &str) -> [Value; 2] {
    [Value::str(" "), cell(line, "diff-context")]
}

fn empty() -> [Value; 2] {
    [Value::str(" "), Value::str(" ")]
}

fn row(a: [Value; 2], b: [Value; 2]) -> Value {
    let [a0, a1] = a;
    let [b0, b1] = b;
    list(vec![a0, a1, b0, b1])
}

/// PHP truthiness of a string (`while ($line = array_shift($del))`).
fn truthy(s: &str) -> bool {
    !(s.is_empty() || s == "0")
}

/// `Drupal\Core\Diff\DiffFormatter::format()` without block headers
/// (`show_header = FALSE`): the table rows.
#[must_use]
pub fn table_rows(diff: &Diff, leading: usize, trailing: usize) -> PhpArray {
    let formatter = DiffFormatter {
        show_header: false,
        leading_context_lines: leading,
        trailing_context_lines: trailing,
    };
    let mut rows = PhpArray::new();
    for block in formatter.blocks(diff) {
        for edit in &block.edits {
            let orig = edit.orig.clone().unwrap_or_default();
            let closing = edit.closing.clone().unwrap_or_default();
            match edit.kind {
                DiffOpType::Copy => {
                    for l in &orig {
                        let l = escape(l);
                        rows.push(row(context(&l), context(&l)));
                    }
                }
                DiffOpType::Add => {
                    for l in &closing {
                        rows.push(row(empty(), added(&escape(l))));
                    }
                }
                DiffOpType::Delete => {
                    for l in &orig {
                        rows.push(row(deleted(&escape(l)), empty()));
                    }
                }
                DiffOpType::Change => {
                    let orig: Vec<String> = orig.iter().map(|l| escape(l)).collect();
                    let closing: Vec<String> = closing.iter().map(|l| escape(l)).collect();
                    let words = WordLevelDiff::new(&orig, &closing);
                    let del = words.orig();
                    let mut add = words.closing().into_iter();
                    // `while ($line = array_shift($del))`: an empty line ends
                    // the loop.
                    for line in del {
                        if !truthy(&line) {
                            break;
                        }
                        let right = add.next().map_or_else(empty, |a| added(&a));
                        rows.push(row(deleted(&line), right));
                    }
                    for line in add {
                        rows.push(row(empty(), added(&line)));
                    }
                }
            }
        }
    }
    rows
}

/// `ConfigManager::diff()`'s lines of one side: `Yaml::encode()` of the
/// object split at newlines; a missing object is `false` (`File added` on
/// the active side, `File removed` on the staged side).
fn lines(data: Option<&Value>, missing: &str) -> Result<Vec<String>, PageError> {
    match data {
        Some(v) => Ok(rupal_yaml::encode(v)
            .map_err(|e| PageError::Setup(format!("config diff: {e}")))?
            .split('\n')
            .map(str::to_owned)
            .collect()),
        None => Ok(vec![rupal_form::php::to_str(&t(missing, &[]))]),
    }
}

async fn diff_page(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let source_name = ctx
        .request
        .raw_parameter("source_name")
        .ok_or(PageError::NotFound)?
        .to_owned();
    let target_name = ctx
        .request
        .raw_parameter("target_name")
        .filter(|s| !s.is_empty())
        .map_or_else(|| source_name.clone(), str::to_owned);
    let collection = ctx
        .request
        .raw_parameter("collection")
        .unwrap_or_default()
        .to_owned();
    let setup = |e: &dyn std::fmt::Display| PageError::Setup(format!("config diff: {e}"));
    let active = StorageData::active(&request.services.conn)
        .await
        .map_err(|e| setup(&e))?;
    let root = crate::config_import::app_root(ctx);
    let sync = match crate::config_import::sync_directory(&request.services, &root) {
        Some(dir) => {
            StorageData::files(&rupal_config::FileStorage::new(dir)).map_err(|e| setup(&e))?
        }
        None => StorageData::default(),
    };
    let from = lines(active.read(&collection, &source_name), "File added")?;
    let to = lines(sync.read(&collection, &target_name), "File removed")?;
    let diff = Diff::new(&from, &to);
    let settings = rupal_config::DatabaseStorage::cached(&request.services.conn)
        .read("", "system.diff")
        .await
        .map_err(|e| setup(&e))?;
    let context_lines = |key: &str| {
        settings
            .as_ref()
            .and_then(|s| s.get("context"))
            .and_then(|c| c.get(key))
            .map(rupal_form::php::to_str)
            .and_then(|v| v.trim().parse::<usize>().ok())
            .unwrap_or(2)
    };
    let rows = table_rows(
        &diff,
        context_lines("lines_leading"),
        context_lines("lines_trailing"),
    );
    let header = list(vec![
        Value::Array(arr(&[
            ("data", t("Active", &[])),
            ("colspan", Value::str("2")),
        ])),
        Value::Array(arr(&[
            ("data", t("Staged", &[])),
            ("colspan", Value::str("2")),
        ])),
    ]);
    let Value::Array(header) = header else {
        return Err(PageError::Setup("config diff header".into()));
    };
    let mut table = admin_list::table(ctx, header, rows, Value::str(""));
    table.insert(
        "#attributes",
        Value::Array(arr(&[("class", list(vec![Value::str("diff")]))])),
    );
    let back = admin_list::route_url("config.sync", &[], None);
    let mut build = PhpArray::new();
    build.insert(
        "#title",
        t(
            "View changes of @config_file",
            &[("@config_file", Value::str(&source_name))],
        ),
    );
    build.insert("diff", Value::Array(table));
    build.insert(
        "back",
        Value::Array(arr(&[
            ("#type", Value::str("link")),
            (
                "#attributes",
                Value::Array(arr(&[("class", list(vec![Value::str("dialog-cancel")]))])),
            ),
            (
                "#title",
                Value::str("Back to 'Synchronize configuration' page."),
            ),
            ("#url", rupal_theme::values::url_value(&back)),
        ])),
    );
    admin_list::page(&build)
}

rupal_page::request_controller!(
    /// `ConfigController::diff` (`config.diff`, `config.diff_collection`).
    ConfigDiffController,
    "Drupal\\config\\Controller\\ConfigController.diff",
    |ctx, request| { diff_page(ctx, request).await }
);

#[cfg(test)]
mod tests {
    use super::*;

    fn json(v: &Value) -> serde_json::Value {
        match v {
            Value::Array(a) => {
                let sequential = a.iter().enumerate().all(|(i, (k, _))| {
                    *k == rupal_php_compat::ArrayKey::Int(i64::try_from(i).unwrap())
                });
                if sequential {
                    serde_json::Value::Array(a.iter().map(|(_, v)| json(v)).collect())
                } else {
                    serde_json::Value::Object(
                        a.iter()
                            .map(|(k, v)| {
                                (
                                    String::from_utf8_lossy(&k.to_php_string()).into_owned(),
                                    json(v),
                                )
                            })
                            .collect(),
                    )
                }
            }
            v => serde_json::Value::String(rupal_form::php::to_str(v)),
        }
    }

    /// The rows of PHP's `diff.formatter` (`show_header = FALSE`, context
    /// 2 and 2) for the same cases (`DiffFormatter::format()` on Drupal
    /// 12.0.0-rc1 through `drush php:script`,
    /// `tests/fixtures/config_diff_rows.json`): context lines, word-level
    /// changes, an added file, an empty line that ends PHP's
    /// `while ($line = array_shift($del))`.
    #[test]
    fn rows_equal_php_diff_formatter() {
        let cases: [(&[&str], &[&str]); 4] = [
            (
                &[
                    "uuid: x",
                    "name: Drupal",
                    "mail: a@b.c",
                    "page:",
                    "  403: ''",
                    "",
                ],
                &[
                    "uuid: x",
                    "name: Rupal",
                    "mail: a@b.c",
                    "page:",
                    "  403: ''",
                    "",
                ],
            ),
            (&["File added"], &["name: x", ""]),
            (
                &["a", "b", "c", "d", "e", "f", "g", "h", "i"],
                &["a", "B", "c", "d", "e", "f", "g", "h2", "i", "j"],
            ),
            (&["x: 1", "", "y: 2"], &["x: 2", "z: 3", "y: 3"]),
        ];
        let golden: serde_json::Value =
            serde_json::from_str(include_str!("../tests/fixtures/config_diff_rows.json")).unwrap();
        for (i, (from, to)) in cases.iter().enumerate() {
            let rows = table_rows(&Diff::new(from, to), 2, 2);
            assert_eq!(json(&Value::Array(rows)), golden[i], "case {i}");
        }
    }
}
