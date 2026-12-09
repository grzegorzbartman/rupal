//! `UpdateRequirements::runtime()` and `UpdateMessageTrait`.
//!
//! The status report (`system.status`) gets `update_core` and
//! `update_contrib` through `rupal_page::requirements::RuntimeRequirements`.
//! Not ported: `coverage_core`
//! (`ProjectSecurityData`, `ProjectSecurityRequirement`).

use rupal_php_compat::Value;

use crate::manager::UpdateManager;
use crate::{
    CURRENT, Error, FETCH_PENDING, NOT_CHECKED, NOT_CURRENT, NOT_FETCHED, NOT_SECURE,
    NOT_SUPPORTED, REVOKED, UNKNOWN, text, tr,
};

/// `RequirementSeverity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// `Info` (no severity key: "Up to date").
    Info,
    /// `Warning`.
    Warning,
    /// `Error`.
    Error,
}

/// One requirement of `hook_runtime_requirements()`.
#[derive(Debug, Clone, PartialEq)]
pub struct Requirement {
    /// `title`.
    pub title: String,
    /// `value`: the label (PHP: a link to `update.status`).
    pub label: String,
    /// `severity`.
    pub severity: Severity,
    /// `reason`: the project status.
    pub reason: Option<i64>,
    /// `description`: the message parts (markup).
    pub description: Vec<String>,
}

/// `UpdateMessageTrait::getText()`; `report_url` is the URL of
/// `update.status` when the user may see it.
#[must_use]
pub fn get_text(msg_type: &str, reason: i64, report_url: Option<&str>) -> Option<String> {
    let core = msg_type == "core";
    let pick = |a: &str, b: &str| Some(tr(if core { a } else { b }, &[]));
    match reason {
        NOT_SECURE => pick(
            "There is a security update available for your version of Drupal. To ensure the security of your server, you should update immediately!",
            "There are security updates available for one or more of your modules or themes. To ensure the security of your server, you should update immediately!",
        ),
        REVOKED => pick(
            "Your version of Drupal has been revoked and is no longer available for download. Upgrading is strongly recommended!",
            "The installed version of at least one of your modules or themes has been revoked and is no longer available for download. Upgrading or uninstalling is strongly recommended!",
        ),
        NOT_SUPPORTED => pick(
            "Your version of Drupal is no longer supported. Upgrading is strongly recommended!",
            "The installed version of at least one of your modules or themes is no longer supported. Upgrading or uninstalling is strongly recommended. See the project homepage for more details.",
        ),
        NOT_CURRENT => pick(
            "There are updates available for your version of Drupal. To ensure the proper functioning of your site, you should update as soon as possible.",
            "There are updates available for one or more of your modules or themes. To ensure the proper functioning of your site, you should update as soon as possible.",
        ),
        UNKNOWN | NOT_CHECKED | NOT_FETCHED | FETCH_PENDING => Some(match report_url {
            Some(url) => tr(
                if core {
                    "There was a problem checking <a href=\":update-report\">available updates</a> for Drupal."
                } else {
                    "There was a problem checking <a href=\":update-report\">available updates</a> for your modules or themes."
                },
                &[(":update-report", Value::str(url))],
            ),
            None => tr(
                "There was a problem checking available updates for Drupal.",
                &[],
            ),
        }),
        _ => None,
    }
}

fn status_of(project: &rupal_php_compat::PhpArray) -> i64 {
    match project.get("status") {
        Some(Value::Int(i)) => *i,
        Some(v) => crate::version::php_number(&text(v)),
        None => 0,
    }
}

/// `requirementCheck($project, $type)`.
fn requirement_check(
    project: &rupal_php_compat::PhpArray,
    kind: &str,
    report_url: Option<&str>,
) -> Requirement {
    let title = if kind == "core" {
        tr("Drupal core update status", &[])
    } else {
        tr("Module and theme update status", &[])
    };
    let status = status_of(project);
    let mut req = Requirement {
        title,
        label: String::new(),
        severity: Severity::Info,
        reason: None,
        description: Vec::new(),
    };
    if status != CURRENT {
        req.reason = Some(status);
        req.severity = Severity::Error;
        req.description
            .push(get_text(kind, status, report_url).unwrap_or_default());
        if ![UNKNOWN, NOT_CHECKED, NOT_FETCHED, FETCH_PENDING].contains(&status)
            && let Some(url) = report_url
        {
            req.description.push(format!(
                " {}",
                tr(
                    "See the <a href=\":available_updates\">available updates</a> page for more information.",
                    &[(":available_updates", Value::str(url))],
                )
            ));
        }
    }
    let mut label = match status {
        NOT_SECURE => tr("Not secure!", &[]),
        REVOKED => tr("Revoked!", &[]),
        NOT_SUPPORTED => tr("Unsupported release", &[]),
        NOT_CURRENT => {
            req.severity = Severity::Warning;
            tr("Out of date", &[])
        }
        UNKNOWN | NOT_CHECKED | NOT_FETCHED | FETCH_PENDING => {
            req.severity = Severity::Warning;
            project
                .get("reason")
                .map(text)
                .unwrap_or_else(|| tr("Can not determine status", &[]))
        }
        _ => tr("Up to date", &[]),
    };
    if status != CURRENT
        && kind == "core"
        && let Some(r) = project.get("recommended")
    {
        label.push(' ');
        label.push_str(&tr(
            "(version @version available)",
            &[("@version", r.clone())],
        ));
    }
    req.label = label;
    req
}

/// `UpdateRequirements::runtime()`: `update_core` and `update_contrib`.
///
/// # Errors
///
/// A store error.
pub async fn runtime(
    manager: &mut UpdateManager,
    report_url: Option<&str>,
) -> Result<Vec<(&'static str, Requirement)>, Error> {
    let available = manager.get_available(false).await?;
    if available.is_empty() {
        // A site on Rupal's themes checks no Drupal core; its row is "Rupal update status".
        if !manager.checks_drupal_core() {
            return Ok(Vec::new());
        }
        return Ok(vec![(
            "update_core",
            Requirement {
                title: tr("Drupal core update status", &[]),
                label: tr("No update data available", &[]),
                severity: Severity::Warning,
                reason: Some(UNKNOWN),
                description: Vec::new(),
            },
        )]);
    }
    let data = manager.calculate_project_data(&available).await?;
    let mut out = Vec::new();
    let empty = rupal_php_compat::PhpArray::new();
    let drupal = data
        .get("drupal")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    if manager.checks_drupal_core() {
        out.push(("update_core", requirement_check(drupal, "core", report_url)));
    }
    let mut others: Vec<&rupal_php_compat::PhpArray> = data
        .iter()
        .filter(|(k, _)| k.to_php_string() != b"drupal")
        .filter_map(|(_, v)| v.as_array())
        .collect();
    if !others.is_empty() {
        // uasort(): the lowest positive status first, the fetch states
        // (negative) after them.
        let rank = |p: &rupal_php_compat::PhpArray| {
            let s = status_of(p);
            if s > 0 { s } else { -10 * s }
        };
        others.sort_by_key(|p| rank(p));
        out.push((
            "update_contrib",
            requirement_check(others[0], "contrib", report_url),
        ));
    }
    Ok(out)
}

/// A [`Requirement`] as a row of the status report; the value links to the
/// available updates report when the user may see it.
fn report_row(
    req: Requirement,
    report_url: Option<&str>,
) -> rupal_page::requirements::RuntimeRequirement {
    let value = match report_url {
        Some(url) => format!(
            "<a href=\"{}\">{}</a>",
            rupal_component::html::escape(url),
            rupal_component::html::escape(&req.label)
        ),
        None => rupal_component::html::escape(&req.label),
    };
    let severity = match req.severity {
        Severity::Info => None,
        Severity::Warning => Some(rupal_page::requirements::Severity::Warning),
        Severity::Error => Some(rupal_page::requirements::Severity::Error),
    };
    let description = req.description.concat();
    rupal_page::requirements::RuntimeRequirement {
        title: req.title,
        value: Some(rupal_page::requirements::markup(value)),
        description: (!description.is_empty())
            .then(|| rupal_page::requirements::markup(description)),
        severity,
        weight: None,
    }
}

/// `UpdateRequirements::runtime()` on the status report (`system.status`). `update_core` (Drupal core) only on
/// the legacy Drupal-theme path: a site on Rupal's themes runs no Drupal
/// code. `rupal_update` is Rupal's own
/// release: checked against
/// `$settings['rupal_release_feed_url']`, "Not
/// checked" (a warning) without that setting.
fn status_report<'a>(
    ctx: &'a rupal_page::PageContext,
    request: &'a std::sync::Arc<rupal_page::ControllerRequest>,
) -> rupal_page::requirements::RequirementsFuture<'a> {
    Box::pin(async move {
        let mut manager = UpdateManager::new(crate::report::page_env(ctx, request)).await?;
        let report_url = ctx
            .account
            .has_permission("view update notifications")
            .then(|| ctx.url_path("/admin/reports/updates"));
        let status = runtime(&mut manager, report_url.as_deref()).await?;
        let mut out = Vec::new();
        for (key, req) in status {
            let row = report_row(req, report_url.as_deref());
            out.push((key.to_owned(), row));
        }
        let rupal = match manager.env().release_feed.clone() {
            Some(_) => {
                let available = manager.get_available(false).await?;
                let data = manager.calculate_project_data(&available).await?;
                data.get(crate::feed::PROJECT).and_then(Value::as_array).map(|p| {
                    let mut req = requirement_check(p, "core", report_url.as_deref());
                    req.title = tr("Rupal update status", &[]);
                    req.description = if req.severity == Severity::Info {
                        Vec::new()
                    } else {
                        vec![tr(
                            "There is a newer Rupal release, or Rupal's release feed could not be checked. See the available updates page for more information.",
                            &[],
                        )]
                    };
                    report_row(req, report_url.as_deref())
                })
            }
            None => None,
        };
        out.push((
            "rupal_update".to_owned(),
            rupal.unwrap_or_else(|| {
                rupal_page::requirements::RuntimeRequirement::new(
                    tr("Rupal update status", &[]),
                    tr("Not checked", &[]),
                    rupal_page::requirements::Severity::Warning,
                )
                .describe(tr(
                    "Rupal's own releases are checked when the setting %setting names Rupal's release feed.",
                    &[("%setting", Value::str("rupal_release_feed_url"))],
                ))
            }),
        ));
        Ok(out)
    })
}

inventory::submit! {
    rupal_page::requirements::RuntimeRequirements { module: "update", check: status_report }
}
