//! `rupal-parity`: the parity harness.
//!
//! Commands:
//! - `capture`: run scenarios against one target and write normalized snapshots.
//! - `compare`: compare two snapshot directories and print the differences.
//!
//! Each captured page has three files: `<stem>.json` (method, path, status,
//! content type), `<stem>.html` (the normalized body of the second request)
//! and `<stem>.headers` (the cache headers of the first and the second
//! request: `X-Drupal-Cache`, `X-Drupal-Dynamic-Cache`, `Cache-Control`,
//! `Expires`, `Content-Type`, `Vary`, presence of `ETag`/`Last-Modified`;
//! module `headers`). A difference in any of them fails `compare`.
//!
//! With `--status-only` (both commands), only the HTTP status, the `Allow`
//! header and Rupal's `X-Rupal-Not-Implemented` marker are captured and
//! compared (parity v1 of the HTTP layer, docs/guides/http.md).

mod headers;
mod normalize;
mod status;

use status::{Login, capture_status, compare_status};

use anyhow::{Context, Result, anyhow, bail};
use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Parser)]
#[command(
    name = "rupal-parity",
    about = "Parity harness for PHP Drupal and Rupal"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run all scenarios against one target. Write normalized snapshots.
    Capture {
        /// Base URL of the target, for example http://rupal-ref.ddev.site
        #[arg(long)]
        base_url: String,
        /// Folders with scenario YAML files (repeat the option for more).
        #[arg(long, default_value = "parity/scenarios")]
        scenarios: Vec<PathBuf>,
        /// Output folder for snapshots.
        #[arg(long)]
        out: PathBuf,
        /// Password of the user `admin`.
        #[arg(long, default_value = "admin")]
        admin_pass: String,
        /// Capture only status, `Allow` and the Rupal not-implemented marker.
        /// Any method is allowed (`DELETE /x`, `OPTIONS /x`).
        #[arg(long)]
        status_only: bool,
        /// How `user: admin` logs in: `form` (the PHP login form; logs out
        /// with the logout confirm form at the end) or `rupal-debug`
        /// (`rupal serve --debug-login`: `/_rupal/debug/login?name=admin`).
        #[arg(long, default_value = "form")]
        login: String,
        /// Skip the scenarios with `paired: true` (they are captured with
        /// `--pair-base-url`).
        #[arg(long)]
        skip_paired: bool,
        /// Capture only the scenarios with `paired: true`, each page on
        /// `--base-url` and at once on this second site (written to
        /// `--pair-out`).
        #[arg(long, requires = "pair_out")]
        pair_base_url: Option<String>,
        /// Output folder of the `--pair-base-url` snapshots.
        #[arg(long, requires = "pair_base_url")]
        pair_out: Option<PathBuf>,
    },
    /// Compare two snapshot folders. Exit code 1 if they differ.
    Compare {
        left: PathBuf,
        right: PathBuf,
        /// File with accepted differences.
        #[arg(long, default_value = "parity/allowed-differences.yml")]
        allowed: PathBuf,
        /// Compare `--status-only` captures: status and `Allow`; a 501 with
        /// the Rupal marker on the right counts as "not implemented".
        #[arg(long)]
        status_only: bool,
        /// Print one line per snapshot with the number of differing lines
        /// (full-page parity, docs/guides/page.md) instead of the diffs.
        #[arg(long)]
        stat: bool,
    },
}

/// One scenario file: a user and a list of requests.
#[derive(Debug, Deserialize)]
struct Scenario {
    name: String,
    /// `anonymous` or `admin`.
    #[serde(default = "default_user")]
    user: String,
    requests: Vec<String>,
    /// Capture each page on both sites back to back (`capture
    /// --pair-base-url`); a plain capture skips the scenario with
    /// `--skip-paired`.
    #[serde(default)]
    paired: bool,
}

fn default_user() -> String {
    "anonymous".to_string()
}

/// Metadata stored next to each snapshot.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
struct Meta {
    method: String,
    path: String,
    status: u16,
    content_type: String,
}

/// Accepted differences: snapshot file names (relative paths) to skip, with a reason.
#[derive(Debug, Default, Deserialize)]
struct Allowed {
    #[serde(default)]
    skip: Vec<AllowedItem>,
}

#[derive(Debug, Deserialize)]
struct AllowedItem {
    file: String,
    #[allow(dead_code)]
    reason: String,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Capture {
            base_url,
            scenarios,
            out,
            admin_pass,
            status_only,
            login,
            skip_paired,
            pair_base_url,
            pair_out,
        } => {
            let login = match login.as_str() {
                "form" => Login::Form(admin_pass),
                "rupal-debug" => Login::RupalDebug,
                other => bail!("unknown --login {other}: use form or rupal-debug"),
            };
            if status_only {
                capture_status(&base_url, &scenarios, &out, &login)
            } else {
                let mut all = Vec::new();
                for dir in &scenarios {
                    all.extend(load_scenarios(dir)?);
                }
                if let (Some(pair_base), Some(pair_out)) = (pair_base_url, pair_out) {
                    all.retain(|s| s.paired);
                    capture_paired(&base_url, &pair_base, all, &out, &pair_out, &login)
                } else {
                    if skip_paired {
                        all.retain(|s| !s.paired);
                    }
                    capture(&base_url, all, &out, &login)
                }
            }
        }
        Command::Compare {
            left,
            right,
            allowed: _,
            status_only: true,
            stat: _,
        } => {
            let report = compare_status(&left, &right)?;
            if report.different > 0 {
                bail!("{} request(s) differ", report.different);
            }
            Ok(())
        }
        Command::Compare {
            left,
            right,
            allowed,
            status_only: false,
            stat,
        } => {
            let diffs = compare(&left, &right, &allowed, stat)?;
            if diffs > 0 {
                bail!("{diffs} snapshot(s) differ");
            }
            println!("No differences.");
            Ok(())
        }
    }
}

fn client() -> Result<reqwest::blocking::Client> {
    // `RUPAL_PARITY_HOST`: the `Host` header of every request, for a
    // sites-subdir scratch site reached through the web container port
    // (the multilingual scratch site).
    let mut headers = reqwest::header::HeaderMap::new();
    if let Ok(host) = std::env::var("RUPAL_PARITY_HOST") {
        headers.insert(
            reqwest::header::HOST,
            reqwest::header::HeaderValue::from_str(&host).context("RUPAL_PARITY_HOST")?,
        );
    }
    // The reference site is local. Do not send requests to the egress proxy.
    reqwest::blocking::Client::builder()
        .default_headers(headers)
        .cookie_store(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .context("build HTTP client")
}

fn load_scenarios(dir: &Path) -> Result<Vec<Scenario>> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .with_context(|| format!("read {}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "yml"))
        .collect();
    files.sort();
    files
        .iter()
        .map(|f| {
            let text = fs::read_to_string(f).with_context(|| format!("read {}", f.display()))?;
            serde_norway::from_str(&text).with_context(|| format!("parse {}", f.display()))
        })
        .collect()
}

/// Logs in as `admin` with the user login form.
fn login(client: &reqwest::blocking::Client, base: &str, pass: &str) -> Result<()> {
    let page = client.get(format!("{base}/user/login")).send()?.text()?;
    let doc = scraper::Html::parse_document(&page);
    let selector = scraper::Selector::parse(r#"form#user-login-form input[name="form_build_id"]"#)
        .map_err(|e| anyhow!("selector: {e}"))?;
    let build_id = doc
        .select(&selector)
        .next()
        .and_then(|e| e.value().attr("value"))
        .ok_or_else(|| anyhow!("no form_build_id on /user/login"))?
        .to_string();
    let resp = client
        .post(format!("{base}/user/login"))
        .form(&[
            ("name", "admin"),
            ("pass", pass),
            ("form_build_id", build_id.as_str()),
            ("form_id", "user_login_form"),
            ("op", "Log in"),
        ])
        .send()?;
    if resp.status().as_u16() != 303 {
        bail!("login failed: HTTP {}", resp.status());
    }
    Ok(())
}

fn slug(path: &str) -> String {
    let s: String = path
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let s = s.trim_matches('_').to_string();
    if s.is_empty() { "front".to_string() } else { s }
}

/// Logs `client` in as admin (`how`).
fn admin_login(client: &reqwest::blocking::Client, base: &str, how: &Login) -> Result<()> {
    match how {
        Login::Form(pass) => login(client, base, pass),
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
            Ok(())
        }
    }
}

/// Logs `client` out: removes the session row from the reference site.
fn admin_logout(client: &reqwest::blocking::Client, base: &str, how: &Login) -> Result<()> {
    match how {
        Login::Form(_) => status::form_logout(client, base),
        Login::RupalDebug => {
            client.get(format!("{base}/_rupal/debug/logout")).send()?;
            Ok(())
        }
    }
}

/// The first (warm-up) request of a page: its cache header lines.
fn warm_up(client: &reqwest::blocking::Client, base: &str, req: &str) -> Result<Vec<String>> {
    // Warm-up: Drupal renders blocks as BigPipe placeholders on a cold
    // render cache and inline on a warm one. Snapshots
    // use the warm state. The cache headers of this first request are
    // kept: the page cache and the dynamic page cache MISS here.
    if let Some(("GET", path)) = req.split_once(' ') {
        let resp = client.get(format!("{base}{path}")).send()?;
        let lines = headers::header_lines("first", resp.status().as_u16(), resp.headers());
        let _ = resp.bytes()?;
        Ok(lines)
    } else {
        Ok(Vec::new())
    }
}

/// The second request of a page, written to `dir` as `<stem>.json`,
/// `<stem>.html` and `<stem>.headers`.
fn capture_page(
    client: &reqwest::blocking::Client,
    base: &str,
    req: &str,
    stem_number: usize,
    first_headers: Vec<String>,
    dir: &Path,
    scenario: &str,
) -> Result<()> {
    let (method, path) = req
        .split_once(' ')
        .ok_or_else(|| anyhow!("bad request line: {req}"))?;
    if method != "GET" {
        bail!("only GET is supported in v1: {req}");
    }
    let resp = client.get(format!("{base}{path}")).send()?;
    let status = resp.status().as_u16();
    let mut header_lines = first_headers;
    header_lines.extend(headers::header_lines("second", status, resp.headers()));
    let content_type = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    // Absolute URLs (canonical links) name the captured site: PHP and
    // Rupal run on different hosts.
    let body = resp.text()?.replace(base, "BASE_URL");
    let normalized = if content_type.starts_with("text/html") {
        normalize::normalize_html(&body)
    } else {
        body
    };
    let stem = format!("{:02}-{}", stem_number, slug(path));
    let meta = Meta {
        method: method.to_string(),
        path: path.to_string(),
        status,
        content_type,
    };
    fs::create_dir_all(dir)?;
    fs::write(
        dir.join(format!("{stem}.json")),
        serde_json::to_string_pretty(&meta)?,
    )?;
    fs::write(dir.join(format!("{stem}.html")), normalized)?;
    fs::write(
        dir.join(format!("{stem}.headers")),
        header_lines.join("\n") + "\n",
    )?;
    println!("{scenario} {base}{path} -> {status}");
    Ok(())
}

fn capture(base: &str, scenarios: Vec<Scenario>, out: &Path, how: &Login) -> Result<()> {
    let base = base.trim_end_matches('/');
    for scenario in scenarios {
        let client = client()?;
        if scenario.user == "admin" {
            admin_login(&client, base, how)?;
        }
        let mut first_headers = Vec::new();
        for req in &scenario.requests {
            first_headers.push(warm_up(&client, base, req)?);
        }
        let dir = out.join(&scenario.name);
        for (i, (req, first)) in scenario.requests.iter().zip(first_headers).enumerate() {
            capture_page(&client, base, req, i + 1, first, &dir, &scenario.name)?;
        }
        if scenario.user == "admin" {
            admin_logout(&client, base, how)?;
        }
    }
    Ok(())
}

/// Captures each page on both sites back to back (`paired: true`
/// scenarios): warm-up and capture on `base`, then at once on
/// `pair_base`. Pages that show changing rows of a shared table (the
/// `watchdog` pages) then see the same rows on
/// both sides; the plain capture runs all pages of one site first, minutes
/// before the other site.
fn capture_paired(
    base: &str,
    pair_base: &str,
    scenarios: Vec<Scenario>,
    out: &Path,
    pair_out: &Path,
    how: &Login,
) -> Result<()> {
    let base = base.trim_end_matches('/');
    let pair_base = pair_base.trim_end_matches('/');
    for scenario in scenarios {
        let left = client()?;
        let right = client()?;
        if scenario.user == "admin" {
            admin_login(&left, base, how)?;
            admin_login(&right, pair_base, how)?;
        }
        let dir = out.join(&scenario.name);
        let pair_dir = pair_out.join(&scenario.name);
        let mut result = Ok(());
        for (i, req) in scenario.requests.iter().enumerate() {
            let step = warm_up(&left, base, req)
                .and_then(|first| {
                    capture_page(&left, base, req, i + 1, first, &dir, &scenario.name)
                })
                .and_then(|()| warm_up(&right, pair_base, req))
                .and_then(|first| {
                    capture_page(
                        &right,
                        pair_base,
                        req,
                        i + 1,
                        first,
                        &pair_dir,
                        &scenario.name,
                    )
                });
            if let Err(e) = step {
                result = Err(e);
                break;
            }
        }
        if scenario.user == "admin" {
            admin_logout(&left, base, how)?;
            admin_logout(&right, pair_base, how)?;
        }
        result?;
    }
    Ok(())
}

fn files_under(root: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).with_context(|| format!("read {}", dir.display()))? {
            let path = entry?.path();
            if path.is_dir() {
                stack.push(path);
            } else if let Ok(rel) = path.strip_prefix(root) {
                out.push(rel.to_path_buf());
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Number of changed lines (`+` and `-`) of a line diff.
fn changed_lines(a: &str, b: &str) -> usize {
    similar::TextDiff::from_lines(a, b)
        .iter_all_changes()
        .filter(|c| c.tag() != similar::ChangeTag::Equal)
        .count()
}

fn compare(left: &Path, right: &Path, allowed_file: &Path, stat: bool) -> Result<usize> {
    let allowed: Allowed = match fs::read_to_string(allowed_file) {
        Ok(text) => serde_norway::from_str(&text).context("parse allowed differences")?,
        Err(_) => Allowed::default(),
    };
    let skip: Vec<&str> = allowed.skip.iter().map(|a| a.file.as_str()).collect();
    let mut names = files_under(left)?;
    for f in files_under(right)? {
        if !names.contains(&f) {
            names.push(f);
        }
    }
    names.sort();
    let mut diffs = 0;
    for name in names {
        let key = name.to_string_lossy().to_string();
        if skip.contains(&key.as_str()) {
            continue;
        }
        let a = fs::read_to_string(left.join(&name)).unwrap_or_default();
        let b = fs::read_to_string(right.join(&name)).unwrap_or_default();
        if stat {
            if key.ends_with(".headers") && a != b {
                // Cache headers: print the differing lines.
                println!("{:>6} {key}", changed_lines(&a, &b));
                for (l, r) in a.lines().zip(b.lines()).filter(|(l, r)| l != r) {
                    println!("         - {l}\n         + {r}");
                }
            }
            if key.ends_with(".html") {
                println!("{:>6} {key}", changed_lines(&a, &b));
            }
            if a != b {
                diffs += 1;
            }
            continue;
        }
        if a != b {
            diffs += 1;
            println!("DIFF {key}");
            let diff = similar::TextDiff::from_lines(&a, &b);
            for line in diff
                .unified_diff()
                .context_radius(2)
                .to_string()
                .lines()
                .take(40)
            {
                println!("  {line}");
            }
        }
    }
    Ok(diffs)
}

#[cfg(test)]
mod tests {
    use super::changed_lines;

    #[test]
    fn counts_added_and_removed_lines() {
        assert_eq!(changed_lines("a\nb\nc\n", "a\nb\nc\n"), 0);
        assert_eq!(changed_lines("a\nb\nc\n", "a\nx\nc\n"), 2);
        assert_eq!(changed_lines("a\n", "a\nb\nc\n"), 2);
    }
}
