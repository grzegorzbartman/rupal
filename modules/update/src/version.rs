//! `ExtensionVersion` (`Drupal\Core\Extension\ExtensionVersion`) and
//! `ProjectRelease` (`Drupal\update\ProjectRelease`).

use rupal_php_compat::{PhpArray, Value};

/// PHP `is_numeric()` of a string (leading and trailing whitespace, sign,
/// decimals, exponent).
#[must_use]
pub fn is_numeric(s: &str) -> bool {
    let t = s.trim_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    if t.is_empty()
        || t.chars()
            .any(|c| c.is_ascii_alphabetic() && c != 'e' && c != 'E')
    {
        return false;
    }
    let body = t.strip_prefix(['+', '-']).unwrap_or(t);
    body.starts_with(|c: char| c.is_ascii_digit() || c == '.') && t.parse::<f64>().is_ok()
}

/// `ExtensionVersion`: the major version, minor version and extra of a
/// version string (`8.x-1.2-beta1`, `12.0.0-rc1`, `12.0.x-dev`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionVersion {
    /// `getMajorVersion()`.
    pub major: String,
    /// `getMinorVersion()`.
    pub minor: Option<String>,
    /// `getVersionExtra()`.
    pub extra: Option<String>,
}

impl ExtensionVersion {
    /// `createFromVersionString()`: `None` where PHP throws
    /// `UnexpectedValueException`.
    #[must_use]
    pub fn from_version_string(version: &str) -> Option<Self> {
        let mut v = version.to_owned();
        if version.starts_with("8.x-") && version != "8.x-dev" {
            v = version.replacen("8.x-", "", 1);
        } else if let Some(pos) = version.find(".x-")
            && (pos == 1 || pos == 2)
            && version.split(".x-").nth(1).unwrap_or_default() != "dev"
        {
            return None;
        }
        let parts: Vec<&str> = v.split('.').collect();
        let count = parts.len();
        let major = parts.first().copied().unwrap_or_default();
        let last = parts.last().copied().unwrap_or_default();
        let split: Vec<&str> = last.split('-').collect();
        let extra = split.get(1).map(|s| (*s).to_owned());
        let first = split.first().copied().unwrap_or_default();
        if !(2..=3).contains(&count)
            || !is_numeric(major)
            || (count == 3 && !is_numeric(parts[1]))
            || (!is_numeric(first) && extra.as_deref() != Some("dev"))
        {
            return None;
        }
        Some(Self {
            major: major.to_owned(),
            minor: (count == 3).then(|| parts[1].to_owned()),
            extra,
        })
    }

    /// `createFromSupportBranch()` (`12.0.` → `12.0.0`).
    #[must_use]
    pub fn from_support_branch(branch: &str) -> Option<Self> {
        if !branch.ends_with('.') {
            return None;
        }
        Self::from_version_string(&format!("{branch}0"))
    }

    /// The major version as a number (PHP compares the numeric strings).
    #[must_use]
    pub fn major_number(&self) -> i64 {
        php_number(&self.major)
    }
}

/// A numeric string as PHP compares it (`"12" > "9"`).
#[must_use]
pub fn php_number(s: &str) -> i64 {
    let t = s.trim();
    t.parse::<i64>()
        .ok()
        .or_else(|| t.parse::<f64>().ok().map(|f| f as i64))
        .unwrap_or(0)
}

fn text(v: Option<&Value>) -> Option<String> {
    match v {
        Some(Value::String(b)) => Some(String::from_utf8_lossy(b).into_owned()),
        _ => None,
    }
}

/// `ProjectRelease`: one release of the release history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRelease {
    published: bool,
    version: String,
    release_types: Option<Vec<String>>,
    core_compatible: Option<bool>,
    core_compatibility_message: Option<String>,
    date: Option<i64>,
}

impl ProjectRelease {
    /// `createFromArray()`: `None` where `validateReleaseData()` throws
    /// ("Malformed release data").
    #[must_use]
    pub fn from_array(data: &PhpArray) -> Option<Self> {
        let not_blank = |k: &str| matches!(data.get(k), Some(Value::String(s)) if !s.is_empty());
        let optional_not_blank = |k: &str| data.get(k).is_none() || not_blank(k);
        if !not_blank("version") || !not_blank("release_link") {
            return None;
        }
        let status = text(data.get("status"))?;
        if status != "published" && status != "unpublished" {
            return None;
        }
        if !optional_not_blank("core_compatibility_message") || !optional_not_blank("download_link")
        {
            return None;
        }
        let date = match data.get("date") {
            None => None,
            Some(Value::Int(i)) => Some(*i),
            Some(Value::String(s)) if is_numeric(&String::from_utf8_lossy(s)) => {
                Some(php_number(&String::from_utf8_lossy(s)))
            }
            Some(_) => return None,
        };
        let core_compatible = match data.get("core_compatible") {
            None => None,
            Some(Value::Bool(b)) => Some(*b),
            Some(_) => return None,
        };
        let release_types = match data.get("terms") {
            None => None,
            Some(Value::Array(terms)) => {
                // The inner `Collection` allows no other term names.
                if terms
                    .iter()
                    .any(|(k, _)| k.to_php_string() != b"Release type")
                {
                    return None;
                }
                match terms.get("Release type") {
                    None => None,
                    Some(Value::Array(types)) => {
                        Some(types.iter().filter_map(|(_, v)| text(Some(v))).collect())
                    }
                    Some(_) => return None,
                }
            }
            Some(_) => return None,
        };
        Some(Self {
            published: status == "published",
            version: text(data.get("version")).unwrap_or_default(),
            release_types,
            core_compatible,
            core_compatibility_message: text(data.get("core_compatibility_message")),
            date,
        })
    }

    /// `getVersion()`.
    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
    }

    /// `getDate()`.
    #[must_use]
    pub fn date(&self) -> Option<i64> {
        self.date
    }

    fn is_type(&self, t: &str) -> bool {
        self.release_types
            .as_ref()
            .is_some_and(|types| types.iter().any(|x| x == t))
    }

    /// `isSecurityRelease()`.
    #[must_use]
    pub fn is_security_release(&self) -> bool {
        self.is_type("Security update")
    }

    /// `isUnsupported()`.
    #[must_use]
    pub fn is_unsupported(&self) -> bool {
        self.is_type("Unsupported")
    }

    /// `isInsecure()`.
    #[must_use]
    pub fn is_insecure(&self) -> bool {
        self.is_type("Insecure")
    }

    /// `isPublished()`.
    #[must_use]
    pub fn is_published(&self) -> bool {
        self.published
    }

    /// `isCoreCompatible()`.
    #[must_use]
    pub fn is_core_compatible(&self) -> Option<bool> {
        self.core_compatible
    }

    /// `getCoreCompatibilityMessage()`.
    #[must_use]
    pub fn core_compatibility_message(&self) -> Option<&str> {
        self.core_compatibility_message.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_like_php() {
        let v = |s: &str| ExtensionVersion::from_version_string(s);
        let rc = v("12.0.0-rc1").unwrap();
        assert_eq!(
            (rc.major.as_str(), rc.minor.as_deref(), rc.extra.as_deref()),
            ("12", Some("0"), Some("rc1"))
        );
        assert_eq!(v("12.0.x-dev").unwrap().extra.as_deref(), Some("dev"));
        assert_eq!(v("8.x-1.2").unwrap().major, "1");
        assert_eq!(v("8.x-dev").unwrap().extra.as_deref(), Some("dev"));
        assert!(v("7.x-1.2").is_none());
        assert!(v("1.2.3.4").is_none());
        assert!(v("abc").is_none());
        assert_eq!(
            ExtensionVersion::from_support_branch("12.0.")
                .unwrap()
                .major,
            "12"
        );
        assert!(ExtensionVersion::from_support_branch("12.0").is_none());
    }
}
