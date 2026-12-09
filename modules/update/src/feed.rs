//! The Rupal release feed as a publisher writes it: one `<release>` element of the drupal.org release history
//! format for a new Rupal version, a feed document around it, and the check
//! that the update module reads the document back (the same parser,
//! `ProjectRelease` validation and calculator as a site's fetch).
//!
//! `scripts/release.sh` and `.github/workflows/release.yml` call it through
//! the example `release_feed` (`docs/guides/release.md`).

use rupal_kernel::version::{VersionKind, version_kind};
use rupal_php_compat::{PhpArray, Value};

use crate::calculator::{
    ServerProjectInfo, UpdateProject, process_project_info, update_project_status,
};
use crate::version::{ExtensionVersion, ProjectRelease};
use crate::{CURRENT, xml::parse_xml};

/// The `short_name` of the Rupal project in the feed.
pub const PROJECT: &str = "rupal";

/// The release types of the drupal.org vocabulary that a Rupal release uses.
pub const RELEASE_TYPES: &[&str] = &["New features", "Bug fixes", "Security update"];

/// One downloadable file of a release (`<files><file>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedFile {
    /// The download URL.
    pub url: String,
    /// `tar.gz`, `zip`, ...
    pub archive_type: String,
    /// Size in bytes.
    pub size: u64,
    /// Unix time of the file.
    pub filedate: i64,
}

/// One Rupal release (`<release>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedRelease {
    /// The Rupal version (the version grammar of `rupal_kernel::version`, not `-dev`).
    pub version: String,
    /// Unix time of the release.
    pub date: i64,
    /// The release page (the release notes).
    pub release_link: String,
    /// The files; the first one is the `download_link`.
    pub files: Vec<FeedFile>,
    /// `Release type` terms, from [`RELEASE_TYPES`].
    pub release_types: Vec<String>,
}

/// Why a release or a feed document is not valid.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FeedError {
    /// The version does not follow the version grammar, or is `-dev`.
    #[error("`{0}` is not a Rupal release version (MAJOR.MINOR.PATCH[-alphaN|-betaN|-rcN])")]
    Version(String),
    /// A release type outside [`RELEASE_TYPES`].
    #[error("unknown release type `{0}`")]
    ReleaseType(String),
    /// A release without files.
    #[error("release {0} has no files")]
    NoFiles(String),
    /// `parse_xml()` returned nothing (invalid XML or no `short_name`).
    #[error("the update module cannot parse the document")]
    Parse,
    /// The `short_name` is not `rupal`.
    #[error("short_name is `{0}`, not `rupal`")]
    ShortName(String),
    /// The document has no release.
    #[error("the document has no release")]
    NoReleases,
    /// `ProjectRelease::createFromArray()` refuses a release.
    #[error("release `{0}`: malformed release data")]
    Malformed(String),
    /// The calculator does not report a release as current when it is
    /// installed.
    #[error("release `{version}`: installed, the calculator reports status {status}, not CURRENT")]
    NotCurrent {
        /// The version.
        version: String,
        /// The status.
        status: i64,
    },
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

fn element(name: &str, text: &str) -> String {
    format!("<{name}>{}</{name}>", escape(text))
}

/// The supported branch of a version: `0.1.0-rc1` → `0.1.`.
#[must_use]
pub fn branch_of(version: &str) -> String {
    let mut parts = version.split('.');
    let major = parts.next().unwrap_or_default();
    let minor = parts.next().unwrap_or_default();
    format!("{major}.{minor}.")
}

impl FeedRelease {
    /// Checks the version, the release types and the files.
    pub fn check(&self) -> Result<(), FeedError> {
        if version_kind(&self.version) != Some(VersionKind::Release) {
            return Err(FeedError::Version(self.version.clone()));
        }
        if let Some(t) = self
            .release_types
            .iter()
            .find(|t| !RELEASE_TYPES.contains(&t.as_str()))
        {
            return Err(FeedError::ReleaseType(t.clone()));
        }
        if self.files.is_empty() {
            return Err(FeedError::NoFiles(self.version.clone()));
        }
        Ok(())
    }

    /// The `<release>` element, on one line like the fixture of the update
    /// module (`tests/fixtures/release-history/rupal/rupal.xml`).
    pub fn to_xml(&self) -> Result<String, FeedError> {
        self.check()?;
        let mut s = String::from("<release>");
        s.push_str(&element("name", &format!("{PROJECT} {}", self.version)));
        s.push_str(&element("version", &self.version));
        s.push_str(&element("tag", &format!("v{}", self.version)));
        s.push_str(&element("status", "published"));
        s.push_str(&element("release_link", &self.release_link));
        if let Some(first) = self.files.first() {
            s.push_str(&element("download_link", &first.url));
        }
        s.push_str(&element("date", &self.date.to_string()));
        s.push_str("<files>");
        for f in &self.files {
            s.push_str("<file>");
            s.push_str(&element("url", &f.url));
            s.push_str(&element("archive_type", &f.archive_type));
            s.push_str(&element("size", &f.size.to_string()));
            s.push_str(&element("filedate", &f.filedate.to_string()));
            s.push_str("</file>");
        }
        s.push_str("</files>");
        if !self.release_types.is_empty() {
            s.push_str("<terms>");
            for t in &self.release_types {
                s.push_str("<term>");
                s.push_str(&element("name", "Release type"));
                s.push_str(&element("value", t));
                s.push_str("</term>");
            }
            s.push_str("</terms>");
        }
        s.push_str("</release>");
        Ok(s)
    }
}

/// A feed document (`<feed>/rupal/current`) with these `<release>`
/// elements, newest first. `link` is the project page.
#[must_use]
pub fn feed_document(link: &str, supported_branches: &[String], releases: &[String]) -> String {
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    s.push_str("<project xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n");
    s.push_str(&element("title", "Rupal"));
    s.push('\n');
    s.push_str(&element("short_name", PROJECT));
    s.push('\n');
    s.push_str("<dc:creator>Rupal</dc:creator>\n");
    s.push_str(&element("type", "project_core"));
    s.push('\n');
    s.push_str(&element(
        "supported_branches",
        &supported_branches.join(","),
    ));
    s.push('\n');
    s.push_str(&element("project_status", "published"));
    s.push('\n');
    s.push_str(&element("link", link));
    s.push('\n');
    s.push_str("<terms><term><name>Projects</name><value>Rupal</value></term><term><name>Maintenance status</name><value>Actively maintained</value></term></terms>\n");
    s.push_str("<releases>\n");
    for r in releases {
        s.push_str(r);
        s.push('\n');
    }
    s.push_str("</releases>\n</project>\n");
    s
}

fn text(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Reads a feed document the way a site does and returns its release
/// versions: `UpdateProcessor::parseXml()`, the `short_name`, each release
/// through `ProjectRelease::createFromArray()` and `ExtensionVersion`, and
/// the calculator: a site with that version installed reports it CURRENT.
pub fn validate_document(raw: &str) -> Result<Vec<String>, FeedError> {
    let available = parse_xml(raw).ok_or(FeedError::Parse)?;
    let short_name = text(available.get("short_name"));
    if short_name != PROJECT {
        return Err(FeedError::ShortName(short_name));
    }
    let releases = available
        .get("releases")
        .and_then(Value::as_array)
        .filter(|r| !r.is_empty())
        .ok_or(FeedError::NoReleases)?;
    let mut versions = Vec::new();
    for (_, release) in releases.iter() {
        let data = release.as_array().cloned().unwrap_or_default();
        let version = text(data.get("version"));
        ProjectRelease::from_array(&data).ok_or_else(|| FeedError::Malformed(version.clone()))?;
        if ExtensionVersion::from_version_string(&version).is_none()
            || version_kind(&version) != Some(VersionKind::Release)
        {
            return Err(FeedError::Version(version));
        }
        versions.push(version);
    }
    let server = ServerProjectInfo::from_array(&available);
    for version in &versions {
        let mut projects = PhpArray::new();
        crate::projects::add_rupal_project(&mut projects, "http://feed.invalid");
        if let Some(Value::Array(p)) = projects.get_mut(PROJECT)
            && let Some(Value::Array(info)) = p.get_mut("info")
        {
            info.insert("version", Value::str(version));
        }
        process_project_info(&mut projects);
        let project = projects
            .get(PROJECT)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let done = update_project_status(UpdateProject::from_array(&project), &server).to_array();
        // Only the newest release of its branch is current; older ones are
        // NOT_CURRENT, which is also a valid reading.
        let status = match done.get("status") {
            Some(Value::Int(i)) => *i,
            _ => 0,
        };
        if version == &versions[0] && status != CURRENT {
            return Err(FeedError::NotCurrent {
                version: version.clone(),
                status,
            });
        }
    }
    Ok(versions)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    fn release(version: &str) -> FeedRelease {
        FeedRelease {
            version: version.to_owned(),
            date: 1_796_400_000,
            release_link: format!("https://example.invalid/releases/v{version}"),
            files: vec![FeedFile {
                url: format!("https://example.invalid/rupal-{version}-x86_64.tar.gz?a=1&b=2"),
                archive_type: "tar.gz".to_owned(),
                size: 12_345,
                filedate: 1_796_400_000,
            }],
            release_types: vec!["New features".to_owned()],
        }
    }

    #[test]
    fn generated_document_reads_back() {
        for v in ["0.1.0", "0.1.0-alpha1", "1.0.0-rc2"] {
            let entry = release(v).to_xml().unwrap();
            let doc = feed_document("https://example.invalid", &[branch_of(v)], &[entry]);
            assert_eq!(validate_document(&doc).unwrap(), [v]);
        }
    }

    #[test]
    fn newer_release_on_top_of_the_fixture() {
        let fixture = include_str!("../tests/fixtures/release-history/rupal/rupal.xml");
        let entry = release("0.2.0").to_xml().unwrap();
        let doc = fixture.replacen("<releases>\n", &format!("<releases>\n{entry}\n"), 1);
        let doc = doc.replace("0.0.,0.1.", "0.0.,0.1.,0.2.");
        assert_eq!(
            validate_document(&doc).unwrap(),
            ["0.2.0", "0.1.0", "0.0.1"]
        );
    }

    #[test]
    fn refusals() {
        assert_eq!(
            release("0.1.0-dev.1").to_xml(),
            Err(FeedError::Version("0.1.0-dev.1".into()))
        );
        assert_eq!(
            release("0.2.0-dev").to_xml(),
            Err(FeedError::Version("0.2.0-dev".into()))
        );
        let mut r = release("0.1.0");
        r.release_types = vec!["Whatever".into()];
        assert!(matches!(r.to_xml(), Err(FeedError::ReleaseType(_))));
        r = release("0.1.0");
        r.files.clear();
        assert!(matches!(r.to_xml(), Err(FeedError::NoFiles(_))));
        assert_eq!(validate_document("<x/>"), Err(FeedError::Parse));
        let doc = feed_document("https://example.invalid", &[], &[]);
        assert_eq!(validate_document(&doc), Err(FeedError::NoReleases));
        let bad = feed_document(
            "https://example.invalid",
            &["0.1.".into()],
            &["<release><version>0.1.0</version></release>".into()],
        );
        assert_eq!(
            validate_document(&bad),
            Err(FeedError::Malformed("0.1.0".into()))
        );
    }

    #[test]
    fn escapes_text() {
        let entry = release("0.1.0").to_xml().unwrap();
        assert!(entry.contains("?a=1&amp;b=2"));
        assert_eq!(branch_of("12.3.4-rc1"), "12.3.");
    }
}
