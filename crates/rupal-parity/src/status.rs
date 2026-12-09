//! Status-only parity (v1 of the HTTP layer): status code, `Allow` header,
//! and Rupal's `X-Rupal-Not-Implemented` marker per request.

use super::{Scenario, client, load_scenarios, login, slug};
use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// How `user: admin` scenarios log in.
#[derive(Debug, Clone)]
pub enum Login {
    /// The PHP login form with this password; the logout confirm form at the end.
    Form(String),
    /// `rupal serve --debug-login`: `/_rupal/debug/login?name=admin`, then
    /// `/_rupal/debug/logout`.
    RupalDebug,
}

/// One captured request.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StatusMeta {
    /// `GET`, `POST`, ...
    pub method: String,
    /// Path and query.
    pub path: String,
    /// HTTP status.
    pub status: u16,
    /// The `Allow` header.
    #[serde(default)]
    pub allow: Option<String>,
    /// The `Location` header (redirects).
    #[serde(default)]
    pub location: Option<String>,
    /// `X-Rupal-Not-Implemented` (Rupal only).
    #[serde(default)]
    pub not_implemented: Option<String>,
    /// `X-Rupal-Not-Implemented-Reason` (Rupal only).
    #[serde(default)]
    pub not_implemented_reason: Option<String>,
}

fn header(resp: &reqwest::blocking::Response, name: &str) -> Option<String> {
    resp.headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
}

/// Logs out of PHP Drupal with the logout confirm form (the session row is
/// deleted). Drupal 12 `/user/logout` needs a CSRF token.
pub(crate) fn form_logout(client: &reqwest::blocking::Client, base: &str) -> Result<()> {
    let page = client
        .get(format!("{base}/user/logout/confirm"))
        .send()?
        .text()?;
    let doc = scraper::Html::parse_document(&page);
    let field = |name: &str| -> Result<String> {
        let sel = scraper::Selector::parse(&format!(r#"input[name="{name}"]"#))
            .map_err(|e| anyhow!("selector: {e}"))?;
        doc.select(&sel)
            .next()
            .and_then(|e| e.value().attr("value"))
            .map(str::to_owned)
            .ok_or_else(|| anyhow!("no {name} on /user/logout/confirm"))
    };
    let resp = client
        .post(format!("{base}/user/logout/confirm"))
        .form(&[
            ("form_build_id", field("form_build_id")?.as_str()),
            ("form_token", field("form_token")?.as_str()),
            ("form_id", field("form_id")?.as_str()),
            ("op", "Log out"),
        ])
        .send()?;
    if !resp.status().is_redirection() {
        bail!("logout failed: HTTP {}", resp.status());
    }
    Ok(())
}

/// Runs all scenarios and writes `<scenario>/<nn>-<slug>.status.json`.
pub fn capture_status(base: &str, dirs: &[PathBuf], out: &Path, how: &Login) -> Result<()> {
    let base = base.trim_end_matches('/');
    let mut scenarios: Vec<Scenario> = Vec::new();
    for dir in dirs {
        scenarios.extend(load_scenarios(dir)?);
    }
    for scenario in scenarios {
        let client = client()?;
        let admin = scenario.user == "admin";
        if admin {
            match how {
                Login::Form(pass) => login(&client, base, pass)?,
                Login::RupalDebug => {
                    let r = client
                        .get(format!("{base}/_rupal/debug/login?name=admin"))
                        .send()?;
                    if !r.status().is_success() {
                        bail!(
                            "debug login failed: HTTP {} (start rupal serve with --debug-login)",
                            r.status()
                        );
                    }
                }
            }
        }
        let dir = out.join(&scenario.name);
        fs::create_dir_all(&dir)?;
        for (i, req) in scenario.requests.iter().enumerate() {
            let (method, path) = req
                .split_once(' ')
                .ok_or_else(|| anyhow!("bad request line: {req}"))?;
            let m = reqwest::Method::from_bytes(method.as_bytes())
                .with_context(|| format!("method of {req}"))?;
            let resp = client.request(m, format!("{base}{path}")).send()?;
            let meta = StatusMeta {
                method: method.to_owned(),
                path: path.to_owned(),
                status: resp.status().as_u16(),
                allow: header(&resp, "allow"),
                location: header(&resp, "location"),
                not_implemented: header(&resp, "x-rupal-not-implemented"),
                not_implemented_reason: header(&resp, "x-rupal-not-implemented-reason"),
            };
            let stem = format!(
                "{:02}-{}-{}",
                i + 1,
                method.to_ascii_lowercase(),
                slug(path)
            );
            fs::write(
                dir.join(format!("{stem}.status.json")),
                serde_json::to_string_pretty(&meta)? + "\n",
            )?;
            println!(
                "{} {method} {path} -> {}{}",
                scenario.name,
                meta.status,
                meta.not_implemented
                    .as_deref()
                    .map(|r| format!(" (not implemented: {r})"))
                    .unwrap_or_default()
            );
        }
        if admin {
            match how {
                Login::Form(_) => form_logout(&client, base)?,
                Login::RupalDebug => {
                    client.get(format!("{base}/_rupal/debug/logout")).send()?;
                }
            }
        }
    }
    Ok(())
}

/// Counts of a status comparison.
#[derive(Debug, Default)]
pub struct StatusReport {
    /// Same status and `Allow`.
    pub equal: usize,
    /// Right side answered 501 with the Rupal marker.
    pub not_implemented: usize,
    /// Anything else.
    pub different: usize,
}

fn status_files(root: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(root).with_context(|| format!("read {}", root.display()))? {
        let dir = entry?.path();
        if !dir.is_dir() {
            continue;
        }
        for f in fs::read_dir(&dir)? {
            let p = f?.path();
            if p.to_string_lossy().ends_with(".status.json")
                && let Ok(rel) = p.strip_prefix(root)
            {
                out.push(rel.to_path_buf());
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Compares two `--status-only` captures (left: PHP, right: Rupal) and
/// prints one line per request and the counts.
pub fn compare_status(left: &Path, right: &Path) -> Result<StatusReport> {
    let mut names = status_files(left)?;
    for f in status_files(right)? {
        if !names.contains(&f) {
            names.push(f);
        }
    }
    names.sort();
    let read = |p: PathBuf| -> Option<StatusMeta> {
        serde_json::from_str(&fs::read_to_string(p).ok()?).ok()
    };
    let mut report = StatusReport::default();
    for name in names {
        let key = name.to_string_lossy().into_owned();
        let (Some(a), Some(b)) = (read(left.join(&name)), read(right.join(&name))) else {
            report.different += 1;
            println!("DIFF     {key}: missing on one side");
            continue;
        };
        let line = format!("{} {}", a.method, a.path);
        if a.status == b.status && a.allow == b.allow {
            report.equal += 1;
            println!("EQUAL    {:<55} {}", line, a.status);
        } else if b.status == 501 && b.not_implemented.is_some() {
            report.not_implemented += 1;
            println!(
                "501      {:<55} PHP {} / Rupal 501 {} ({})",
                line,
                a.status,
                b.not_implemented.as_deref().unwrap_or_default(),
                b.not_implemented_reason.as_deref().unwrap_or_default()
            );
        } else {
            report.different += 1;
            println!(
                "DIFF     {:<55} PHP {} {:?} / Rupal {} {:?}",
                line, a.status, a.allow, b.status, b.allow
            );
        }
    }
    println!(
        "\n{} equal, {} 501 not implemented, {} different",
        report.equal, report.not_implemented, report.different
    );
    Ok(report)
}
