//! `ProjectInfo::processInfoList()` over the module and theme lists
//! (`UpdateManager::getProjects()` before the store).
//!
//! Rupal's extension list is the declared core extensions
//! (`rupal_installer::extension::ExtensionList`):
//! modules outside `core/` are not listed. Nothing
//! is read from a Drupal root.

use std::os::unix::fs::MetadataExt;

use rupal_installer::extension::{Extension, ExtensionKind, ExtensionList};
use rupal_php_compat::{PhpArray, Value};

use crate::{Error, php_truthy, s, text};

/// `_info_file_ctime` of a declared extension: the change time of the
/// `rupal` binary that declares it (PHP: the
/// info file's). A newer binary marks the projects' release data for a new
/// fetch, as a changed info file does in PHP.
fn info_file_ctime() -> i64 {
    static CTIME: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *CTIME.get_or_init(|| {
        std::env::current_exe()
            .and_then(std::fs::metadata)
            .map_or(0, |m| m.ctime())
    })
}

/// The keys `ProjectInfo::filterProjectInfo()` keeps.
const INFO_KEYS: [&str; 8] = [
    "_info_file_ctime",
    "datestamp",
    "major",
    "name",
    "package",
    "project",
    "project status url",
    "version",
];

/// The info array as `InfoParser` returns it (`VERSION` replaced) plus the
/// keys `processInfoList()` adds.
fn info_of(e: &Extension) -> PhpArray {
    let mut info = e.info.clone();
    if info.get("version").map(text).as_deref() == Some("VERSION") {
        info.insert("version", s(rupal_http_client::DRUPAL_VERSION));
    }
    if info.get("project").is_none() {
        let core_module = matches!(
            rupal_extension::find(&e.name).map(|d| d.path),
            Some(rupal_extension::ExtensionPath::Core(p)) if p.starts_with("modules/")
        );
        let project = if core_module { "drupal" } else { "" };
        info.insert("project", s(project));
    }
    if info.get("_info_file_ctime").is_none() {
        info.insert("_info_file_ctime", Value::Int(info_file_ctime()));
    }
    if info.get("datestamp").is_none() {
        info.insert("datestamp", Value::Int(0));
    }
    info
}

fn filter_info(info: &PhpArray) -> PhpArray {
    let mut out = PhpArray::new();
    for (k, v) in info.iter() {
        if INFO_KEYS.iter().any(|x| k.to_php_string() == x.as_bytes()) {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

fn int(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Int(i)) => *i,
        Some(other) => crate::version::php_number(&text(other)),
        None => 0,
    }
}

/// `ProjectInfo::processInfoList()`.
fn process_info_list(
    projects: &mut PhpArray,
    list: &[&Extension],
    project_type: &str,
    status: bool,
) {
    for e in list {
        if e.info.is_empty() {
            continue;
        }
        let hidden = e.info.get("hidden").is_some_and(php_truthy);
        if hidden && !status {
            continue;
        }
        if hidden && e.info.get("package").map(text).as_deref() == Some("Testing") {
            continue;
        }
        let info = info_of(e);
        let name = info.get("project").map(text).unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let label = info.get("name").cloned().unwrap_or(Value::Null);
        let mut display = if name == "drupal" {
            "core".to_owned()
        } else {
            project_type.to_owned()
        };
        if !status {
            display.push_str("-uninstalled");
        }
        match projects.get_mut(name.as_str()) {
            None => {
                let mut includes = PhpArray::new();
                includes.insert(e.name.as_str(), label);
                let mut p = PhpArray::new();
                p.insert("name", s(&name));
                p.insert("info", Value::Array(filter_info(&info)));
                p.insert(
                    "datestamp",
                    info.get("datestamp").cloned().unwrap_or(Value::Int(0)),
                );
                p.insert("includes", Value::Array(includes));
                p.insert("project_type", s(&display));
                p.insert("project_status", Value::Bool(status));
                projects.insert(name.as_str(), Value::Array(p));
            }
            Some(Value::Array(p)) if p.get("project_type").map(text) == Some(display) => {
                if let Some(Value::Array(inc)) = p.get_mut("includes") {
                    inc.insert(e.name.as_str(), label);
                }
                let ctime = int(info.get("_info_file_ctime"));
                if let Some(Value::Array(pi)) = p.get_mut("info") {
                    let max = int(pi.get("_info_file_ctime")).max(ctime);
                    pi.insert("_info_file_ctime", Value::Int(max));
                }
                let stamp = int(p.get("datestamp")).max(int(info.get("datestamp")));
                p.insert("datestamp", Value::Int(stamp));
            }
            Some(Value::Array(p)) if !status => match p.entry("disabled") {
                Value::Array(d) => {
                    d.insert(e.name.as_str(), label);
                }
                slot => {
                    let mut d = PhpArray::new();
                    d.insert(e.name.as_str(), label);
                    *slot = Value::Array(d);
                }
            },
            Some(_) => {}
        }
    }
}

/// The version of Rupal that the release feed compares (the workspace
/// version of the crates).
pub const RUPAL_VERSION: &str = rupal_kernel::version::RUPAL_VERSION;

/// The project `rupal` of the Rupal release feed:
/// a core project whose `project status url` is the feed, so that
/// `UpdateFetcher::getFetchBaseUrl()` fetches `<feed>/rupal/current` while
/// Drupal core and its modules stay on `update.settings:fetch.url`.
pub fn add_rupal_project(projects: &mut PhpArray, feed: &str) {
    let mut info = PhpArray::new();
    info.insert("_info_file_ctime", Value::Int(0));
    info.insert("datestamp", Value::Int(0));
    info.insert("name", s("Rupal"));
    info.insert("project", s("rupal"));
    info.insert("project status url", s(feed.trim_end_matches('/')));
    info.insert("version", s(RUPAL_VERSION));
    let mut includes = PhpArray::new();
    includes.insert("rupal", s("Rupal"));
    let mut p = PhpArray::new();
    p.insert("name", s("rupal"));
    p.insert("info", Value::Array(info));
    p.insert("datestamp", Value::Int(0));
    p.insert("includes", Value::Array(includes));
    p.insert("project_type", s("core"));
    p.insert("project_status", Value::Bool(true));
    projects.insert("rupal", Value::Array(p));
}

/// `ThemeExtensionList::getPathNames()` after a reset (`recalculatePathNames()`):
/// the info file of each discovered theme, by machine name (the
/// `system.theme.files` state).
///
/// # Errors
///
/// None today (kept for the callers).
pub fn theme_path_names() -> Result<PhpArray, Error> {
    let list = ExtensionList::declared();
    let mut names = PhpArray::new();
    for e in list.of_kind(ExtensionKind::Theme) {
        names.insert(
            rupal_php_compat::ArrayKey::from(e.name.as_str()),
            Value::str(&e.info_path),
        );
    }
    Ok(names)
}

/// The projects of the site: enabled modules and installed themes, then,
/// with `check.disabled_extensions`, the uninstalled ones.
///
/// # Errors
///
/// None today (kept for the callers).
pub fn get_projects(
    modules: &[String],
    themes: &[String],
    check_disabled: bool,
) -> Result<PhpArray, Error> {
    let list = ExtensionList::declared();
    let pick = |kind: ExtensionKind, enabled: &[String], status: bool| -> Vec<&Extension> {
        list.of_kind(kind)
            .filter(|e| enabled.contains(&e.name) == status)
            .collect()
    };
    let mut projects = PhpArray::new();
    process_info_list(
        &mut projects,
        &pick(ExtensionKind::Module, modules, true),
        "module",
        true,
    );
    process_info_list(
        &mut projects,
        &pick(ExtensionKind::Theme, themes, true),
        "theme",
        true,
    );
    if check_disabled {
        process_info_list(
            &mut projects,
            &pick(ExtensionKind::Module, modules, false),
            "module",
            false,
        );
        process_info_list(
            &mut projects,
            &pick(ExtensionKind::Theme, themes, false),
            "theme",
            false,
        );
    }
    Ok(projects)
}
