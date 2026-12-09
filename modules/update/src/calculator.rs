//! `UpdateProject`, `UpdateServerProjectInfo` and `UpdateCalculator`: the
//! update status of one project from its release history.
//!
//! The project arrays keep PHP's keys and key order (`UpdateProject::toArray()`),
//! so the `update_project_data` row is PHP's. Translated strings (`reason`,
//! the `extra` labels) are stored as strings; PHP stores the `extra` labels as
//! `TranslatableMarkup` objects.

use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::version::{ExtensionVersion, ProjectRelease, php_number};
use crate::{
    CURRENT, FETCH_PENDING, NOT_CHECKED, NOT_CURRENT, NOT_FETCHED, NOT_SECURE, NOT_SUPPORTED,
    REVOKED, UNKNOWN, php_truthy, s, tr,
};

/// `UpdateProject`: the properties in PHP's declaration order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UpdateProject {
    pub name: String,
    pub info: PhpArray,
    pub includes: Option<Value>,
    pub project_type: Option<String>,
    pub disabled: Option<Value>,
    pub existing_major: Option<Value>,
    pub status: Option<i64>,
    pub extra: Vec<PhpArray>,
    pub title: Option<String>,
    pub link: Option<String>,
    pub reason: Option<String>,
    pub project_status: Option<Value>,
    pub existing_version: String,
    pub fetch_status: Option<i64>,
    pub recommended: Option<String>,
    pub also: PhpArray,
    pub releases: PhpArray,
    pub latest_version: Option<String>,
    pub dev_version: Option<String>,
    pub install_type: Option<String>,
    pub latest_dev: Option<String>,
    pub datestamp: Option<Value>,
    pub security_updates: Vec<Value>,
}

fn opt_str(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(b) => Some(String::from_utf8_lossy(b).into_owned()),
        Value::Int(i) => Some(i.to_string()),
        Value::Bool(true) => Some("1".into()),
        Value::Bool(false) => Some(String::new()),
        _ => None,
    }
}

fn opt_int(v: &Value) -> Option<i64> {
    match v {
        Value::Int(i) => Some(*i),
        Value::String(b) => Some(php_number(&String::from_utf8_lossy(b))),
        Value::Bool(b) => Some(i64::from(*b)),
        _ => None,
    }
}

impl UpdateProject {
    /// `UpdateProject::createFromArray()`.
    #[must_use]
    pub fn from_array(data: &PhpArray) -> Self {
        let mut p = Self::default();
        for (k, v) in data.iter() {
            let key = String::from_utf8_lossy(&k.to_php_string()).into_owned();
            match key.as_str() {
                "fetch_status" => p.fetch_status = opt_int(v),
                "install_type" => p.install_type = opt_str(v),
                "latest_dev" => p.latest_dev = opt_str(v),
                "latest_version" => p.latest_version = opt_str(v),
                "project_type" => p.project_type = opt_str(v),
                "existing_major" => p.existing_major = Some(v.clone()),
                "project_status" => p.project_status = Some(v.clone()),
                "existing_version" => p.existing_version = opt_str(v).unwrap_or_default(),
                "security updates" => {
                    p.security_updates = v
                        .as_array()
                        .map(|a| a.iter().map(|(_, x)| x.clone()).collect())
                        .unwrap_or_default();
                }
                _ if !php_truthy(v) => {}
                "name" => p.name = opt_str(v).unwrap_or_default(),
                "info" => p.info = v.as_array().cloned().unwrap_or_default(),
                "includes" => p.includes = Some(v.clone()),
                "disabled" => p.disabled = Some(v.clone()),
                "status" => p.status = opt_int(v),
                "extra" => {
                    p.extra = v
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|(_, x)| x.as_array().cloned())
                                .collect()
                        })
                        .unwrap_or_default();
                }
                "title" => p.title = opt_str(v),
                "link" => p.link = opt_str(v),
                "reason" => p.reason = opt_str(v),
                "recommended" => p.recommended = opt_str(v),
                "also" => p.also = v.as_array().cloned().unwrap_or_default(),
                "releases" => p.releases = v.as_array().cloned().unwrap_or_default(),
                "devVersion" => p.dev_version = opt_str(v),
                "datestamp" => p.datestamp = Some(v.clone()),
                _ => {}
            }
        }
        p
    }

    /// `UpdateProject::toArray()`: the truthy properties in declaration
    /// order (`devVersion` keeps its camel case key, like PHP), then
    /// `existing_version`.
    #[must_use]
    pub fn to_array(&self) -> PhpArray {
        let mut a = PhpArray::new();
        let mut put = |k: &str, v: Value| {
            if php_truthy(&v) {
                a.insert(k, v);
            }
        };
        put("name", s(&self.name));
        put("info", Value::Array(self.info.clone()));
        put("includes", self.includes.clone().unwrap_or(Value::Null));
        put(
            "project_type",
            self.project_type.as_deref().map_or(Value::Null, s),
        );
        put("disabled", self.disabled.clone().unwrap_or(Value::Null));
        put(
            "existing_major",
            self.existing_major.clone().unwrap_or(Value::Null),
        );
        put("status", self.status.map_or(Value::Null, Value::Int));
        let mut extra = PhpArray::new();
        for e in &self.extra {
            extra.push(Value::Array(e.clone()));
        }
        put("extra", Value::Array(extra));
        put("title", self.title.as_deref().map_or(Value::Null, s));
        put("link", self.link.as_deref().map_or(Value::Null, s));
        put("reason", self.reason.as_deref().map_or(Value::Null, s));
        put(
            "project_status",
            self.project_status.clone().unwrap_or(Value::Null),
        );
        put(
            "fetch_status",
            self.fetch_status.map_or(Value::Null, Value::Int),
        );
        put(
            "recommended",
            self.recommended.as_deref().map_or(Value::Null, s),
        );
        put("also", Value::Array(self.also.clone()));
        put("releases", Value::Array(self.releases.clone()));
        put(
            "latest_version",
            self.latest_version.as_deref().map_or(Value::Null, s),
        );
        put(
            "devVersion",
            self.dev_version.as_deref().map_or(Value::Null, s),
        );
        put(
            "install_type",
            self.install_type.as_deref().map_or(Value::Null, s),
        );
        put(
            "latest_dev",
            self.latest_dev.as_deref().map_or(Value::Null, s),
        );
        put("datestamp", self.datestamp.clone().unwrap_or(Value::Null));
        let mut sec = PhpArray::new();
        for r in &self.security_updates {
            sec.push(r.clone());
        }
        put("security updates", Value::Array(sec));
        a.insert("existing_version", s(&self.existing_version));
        a
    }

    fn datestamp_int(&self) -> i64 {
        self.datestamp.as_ref().and_then(opt_int).unwrap_or(0)
    }
}

/// `UpdateServerProjectInfo::createFromArray()`.
#[derive(Debug, Clone, Default)]
pub struct ServerProjectInfo {
    pub status: Option<String>,
    pub supported_branches: Vec<String>,
    pub releases: PhpArray,
    pub title: String,
    pub link: String,
    pub fetch_status: Option<i64>,
}

impl ServerProjectInfo {
    #[must_use]
    pub fn from_array(data: &PhpArray) -> Self {
        let branches = data
            .get("supported_branches")
            .and_then(opt_str)
            .unwrap_or_default();
        Self {
            status: data.get("project_status").and_then(opt_str),
            supported_branches: if branches.is_empty() {
                Vec::new()
            } else {
                branches.split(',').map(str::to_owned).collect()
            },
            releases: data
                .get("releases")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
            title: data.get("title").and_then(opt_str).unwrap_or_default(),
            link: data.get("link").and_then(opt_str).unwrap_or_default(),
            fetch_status: data.get("fetch_status").and_then(opt_int),
        }
    }
}

/// `UpdateCalculator::processProjectInfo()`: `existing_version`,
/// `existing_major` and `install_type` of every project.
pub fn process_project_info(projects: &mut PhpArray) {
    for (_, project) in projects.iter_mut() {
        let Value::Array(p) = project else { continue };
        let version = p
            .get("info")
            .and_then(Value::as_array)
            .and_then(|i| i.get("version"))
            .and_then(opt_str);
        let (existing, major, install_type) = match version {
            Some(v) => {
                let install = if v.contains("dev") || v.contains("HEAD") {
                    "dev"
                } else {
                    "official"
                };
                let major = major_of(&v).map_or(Value::Int(-1), |m| s(&m));
                (v, major, install)
            }
            None => (tr("Unknown", &[]), Value::Int(-1), "unknown"),
        };
        p.insert("existing_version", s(&existing));
        p.insert("existing_major", major);
        p.insert("install_type", s(install_type));
    }
}

/// `preg_match('/^(\d+\.x-)?(\d+)\..*$/')`: the major of a version string.
fn major_of(v: &str) -> Option<String> {
    let rest = match v.find(".x-") {
        Some(pos) if pos > 0 && v[..pos].bytes().all(|b| b.is_ascii_digit()) => &v[pos + 3..],
        _ => v,
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() || !rest[digits.len()..].starts_with('.') || rest.contains('\n') {
        // Without the `\d+.x-` prefix the plain form is tried too.
        if rest != v {
            let d: String = v.chars().take_while(char::is_ascii_digit).collect();
            if !d.is_empty() && v[d.len()..].starts_with('.') {
                return Some(d);
            }
        }
        return None;
    }
    Some(digits)
}

/// A key as PHP prints it.
#[must_use]
pub fn key_string(k: &ArrayKey) -> String {
    String::from_utf8_lossy(&k.to_php_string()).into_owned()
}

fn release_extra(data: &PhpArray, key: &str, label: &str, text: &str) -> PhpArray {
    let mut e = PhpArray::new();
    if !key.is_empty() {
        let mut class = PhpArray::new();
        class.push(s(key));
        e.insert("class", Value::Array(class));
    }
    e.insert("label", s(label));
    e.insert("data", s(text));
    let _ = data;
    e
}

/// `UpdateCalculator::updateProjectStatus()`.
#[must_use]
pub fn update_project_status(mut p: UpdateProject, available: &ServerProjectInfo) -> UpdateProject {
    if p.title.is_none() {
        p.title = Some(available.title.clone());
    }
    if p.link.is_none() {
        p.link = Some(available.link.clone());
    }
    let empty = PhpArray::new();
    match available.status.as_deref() {
        Some("insecure") => {
            p.status = Some(NOT_SECURE);
            p.extra.push(release_extra(&empty, "", &tr("Project not secure", &[]), &tr("This project has been labeled insecure by the Drupal security team, and is no longer available for download. Immediately uninstalling everything included by this project is strongly recommended!", &[])));
        }
        Some("unpublished" | "revoked") => {
            p.status = Some(REVOKED);
            p.extra.push(release_extra(&empty, "", &tr("Project revoked", &[]), &tr("This project has been revoked, and is no longer available for download. Uninstalling everything included by this project is strongly recommended!", &[])));
        }
        Some("unsupported") => {
            p.status = Some(NOT_SUPPORTED);
            p.extra.push(release_extra(&empty, "", &tr("Project not supported", &[]), &tr("This project is no longer supported, and is no longer available for download. Uninstalling everything included by this project is strongly recommended!", &[])));
        }
        Some("not-fetched") => {
            p.status = Some(NOT_FETCHED);
            p.reason = Some(tr("Failed to get available update data.", &[]));
        }
        _ => {}
    }
    if p.status.is_some_and(|st| st != 0) {
        p.project_status = available.status.clone().map(|x| s(&x));
        return p;
    }
    if p.existing_version.is_empty() {
        p.status = Some(UNKNOWN);
        p.reason = Some(tr("Empty version", &[]));
        return p;
    }
    let Some(existing) = ExtensionVersion::from_version_string(&p.existing_version) else {
        p.status = Some(UNKNOWN);
        p.reason = Some(tr(
            "Invalid version: @existingVersion",
            &[("@existingVersion", s(&p.existing_version))],
        ));
        return p;
    };
    let existing_major = existing.major_number();
    let branches = &available.supported_branches;
    let in_supported = |v: &str| branches.iter().any(|b| v.starts_with(b.as_str()));
    let mut target_major = if in_supported(&p.existing_version) {
        existing_major
    } else if !branches.is_empty() {
        p.status = Some(NOT_SUPPORTED);
        branches
            .iter()
            .find_map(|b| ExtensionVersion::from_support_branch(b))
            .map_or(existing_major, |v| v.major_number())
    } else {
        existing_major
    };
    target_major = target_major.max(existing_major);
    if available.fetch_status == Some(FETCH_PENDING) {
        p.status = Some(FETCH_PENDING);
        p.reason = Some(tr("No available update data", &[]));
        p.fetch_status = available.fetch_status;
        return p;
    }
    if available.releases.is_empty() {
        p.status = Some(UNKNOWN);
        p.reason = Some(tr("No available releases found", &[]));
        return p;
    }
    let mut recommended_without_extra = String::new();
    let mut recommended_release: Option<PhpArray> = None;
    let mut release_is_supported = false;
    for (k, info) in available.releases.iter() {
        let version = key_string(k);
        let Some(release_info) = info.as_array() else {
            continue;
        };
        // An invalid release is logged by PHP (`Invalid project format`);
        // Rupal skips it.
        let Some(release) = ProjectRelease::from_array(release_info) else {
            continue;
        };
        let Some(rv) = ExtensionVersion::from_version_string(release.version()) else {
            continue;
        };
        release_is_supported = in_supported(release.version()) && !release.is_unsupported();
        let is_existing = matches!(k, ArrayKey::Str(_)) && p.existing_version == version;
        if is_existing {
            if release.is_insecure() {
                p.status = Some(NOT_SECURE);
            } else if !release.is_published() {
                p.status = Some(REVOKED);
                p.extra.push(release_extra(&empty, "release-revoked", &tr("Release revoked", &[]), &tr("Your currently installed release has been revoked, and is no longer available for download. Uninstalling everything included in this release or upgrading is strongly recommended!", &[])));
            } else if !release_is_supported {
                p.status = Some(NOT_SUPPORTED);
                let text = if p.recommended.is_none() && p.also.is_empty() {
                    tr(
                        "Your currently installed release is now unsupported, is no longer available for download and no update is available. Uninstalling everything included in this release is strongly recommended!",
                        &[],
                    )
                } else {
                    tr(
                        "Your currently installed release is now unsupported, and is no longer available for download. Uninstalling everything included in this release or upgrading is strongly recommended!",
                        &[],
                    )
                };
                p.extra.push(release_extra(
                    &empty,
                    "release-not-supported",
                    &tr("Release not supported", &[]),
                    &text,
                ));
            }
        } else if !release.is_published()
            || !release_is_supported
            || release.is_insecure()
            || (release.date().is_none() && rv.extra.as_deref() == Some("dev"))
        {
            continue;
        }
        let release_major = rv.major_number();
        if release_major > target_major {
            let mk = ArrayKey::php(rv.major.as_bytes());
            if p.also.get(mk.clone()).is_none() {
                p.also.insert(mk, s(&version));
                p.releases.insert(k.clone(), info.clone());
            }
            continue;
        }
        if p.latest_version.is_none() && release_major == target_major {
            p.latest_version = Some(version.clone());
            p.releases.insert(k.clone(), info.clone());
        }
        if p.dev_version.is_none()
            && release_major == target_major
            && rv.extra.as_deref() == Some("dev")
        {
            p.dev_version = Some(version.clone());
            p.releases.insert(k.clone(), info.clone());
        }
        let without_extra = match &rv.extra {
            Some(e) => release.version().replace(&format!("-{e}"), ""),
            None => release.version().to_owned(),
        };
        if p.recommended.is_none() && release_major == target_major && release_is_supported {
            if recommended_without_extra != without_extra {
                recommended_without_extra = without_extra;
                recommended_release = Some(release_info.clone());
            }
            if rv.extra.is_none()
                && let Some(r) = &recommended_release
            {
                let rversion = r.get("version").and_then(opt_str).unwrap_or_default();
                p.recommended = Some(rversion.clone());
                p.releases
                    .insert(ArrayKey::php(rversion.as_bytes()), Value::Array(r.clone()));
            }
        }
        if is_existing {
            break;
        }
        if p.install_type.as_deref() == Some("dev") {
            let stamp = p.datestamp_int();
            if stamp == 0 {
                continue;
            }
            if let Some(d) = release.date()
                && d != 0
                && stamp + 100 > d
            {
                continue;
            }
        }
        if release.is_security_release() {
            p.security_updates.push(info.clone());
        }
    }
    if p.recommended.is_none() && p.latest_version.is_some() && release_is_supported {
        p.recommended = p.latest_version.clone();
    }
    if p.status.is_some() {
        return p;
    }
    if p.recommended.is_none() {
        p.status = Some(UNKNOWN);
        p.reason = Some(tr("No available releases found", &[]));
        return p;
    }
    let release_date = |v: &str| {
        available
            .releases
            .get(ArrayKey::php(v.as_bytes()))
            .and_then(Value::as_array)
            .and_then(|r| r.get("date"))
            .and_then(opt_int)
            .unwrap_or(0)
    };
    if p.install_type.as_deref() == Some("dev") {
        let latest = p.latest_version.clone().unwrap_or_default();
        p.latest_dev = match &p.dev_version {
            Some(dev) if release_date(dev) > release_date(&latest) => Some(dev.clone()),
            _ => Some(latest),
        };
    }
    match p.install_type.as_deref() {
        Some("official") => {
            p.status = Some(
                if Some(&p.existing_version) == p.recommended.as_ref()
                    || Some(&p.existing_version) == p.latest_version.as_ref()
                {
                    CURRENT
                } else {
                    NOT_CURRENT
                },
            );
        }
        Some("dev") => {
            let latest = release_date(p.latest_dev.as_deref().unwrap_or_default());
            let stamp = p.datestamp_int();
            if stamp == 0 {
                p.status = Some(NOT_CHECKED);
                p.reason = Some(tr("Unknown release date", &[]));
            } else if stamp + 100 > latest {
                p.status = Some(CURRENT);
            } else {
                p.status = Some(NOT_CURRENT);
            }
        }
        _ => {
            p.status = Some(UNKNOWN);
            p.reason = Some(tr("Invalid info", &[]));
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn majors() {
        assert_eq!(major_of("12.0.0-rc1").as_deref(), Some("12"));
        assert_eq!(major_of("8.x-1.3").as_deref(), Some("1"));
        assert_eq!(major_of("dev"), None);
    }
}
