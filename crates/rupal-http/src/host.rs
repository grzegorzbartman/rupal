//! Trusted host check: `DrupalKernel::setupTrustedHosts()` with Symfony 8.2
//! `Request::setTrustedHosts()` and `Request::getHost()`.
//!
//! - The host is the `Host` header (`SERVER_NAME` is not known here), trimmed,
//!   without a `:port` suffix, lower case.
//! - A host with characters outside `[-a-zA-Z0-9_]` and dots, a host that
//!   looks like an IPv4 address but is not one, or a bracketed host that is
//!   not an IPv6 address is invalid (`SuspiciousOperationException`).
//! - With patterns, the host must match one of them, case-insensitively
//!   (`{pattern}i`). Without patterns, any valid host passes.
//!
//! Drupal answers both failures with `BadRequestHttpException('The provided
//! host name is not valid for this server.')`: HTTP 400, `text/plain`
//! (`DrupalKernel::handleException()`).

use std::net::{Ipv4Addr, Ipv6Addr};

/// The body of the 400 response.
pub const BAD_HOST_MESSAGE: &str = "The provided host name is not valid for this server.";

/// `$settings['trusted_host_patterns']`, compiled.
#[derive(Debug, Default)]
pub struct TrustedHosts {
    patterns: Vec<Option<fancy_regex::Regex>>,
}

impl TrustedHosts {
    /// Compiles the patterns. A pattern that does not compile never matches
    /// (PHP `preg_match()` returns `false` with a warning).
    pub fn new(patterns: &[String]) -> Self {
        Self {
            patterns: patterns
                .iter()
                .map(|p| fancy_regex::Regex::new(&format!("(?i){p}")).ok())
                .collect(),
        }
    }

    /// The checked host (`getHost()`), or `None` when Drupal answers 400.
    /// `host_header` is the `Host` header value (`None` if missing: Symfony
    /// then uses `SERVER_NAME`, which is the server's own name and trusted
    /// here).
    pub fn check(&self, host_header: Option<&[u8]>) -> Option<String> {
        let raw = match host_header {
            Some(h) => std::str::from_utf8(h).ok()?.to_owned(),
            None => return Some(String::new()),
        };
        let host = normalize(&raw);
        if !host.is_empty() && !is_host_valid(&host) {
            return None;
        }
        if self.patterns.is_empty() {
            return Some(host);
        }
        self.patterns
            .iter()
            .flatten()
            .any(|re| re.is_match(&host).unwrap_or(false))
            .then_some(host)
    }
}

/// `strtolower(preg_replace('/:\d+$/', '', trim($host)))`.
fn normalize(raw: &str) -> String {
    // PHP trim(): " \t\n\r\0\x0B".
    let t = raw.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0B']);
    let without_port = match t.rfind(':') {
        Some(i) if i + 1 < t.len() && t[i + 1..].bytes().all(|b| b.is_ascii_digit()) => &t[..i],
        _ => t,
    };
    without_port.to_ascii_lowercase()
}

/// `Request::isHostValid()`.
fn is_host_valid(host: &str) -> bool {
    if let Some(inner) = host.strip_prefix('[') {
        return inner
            .strip_suffix(']')
            .is_some_and(|ip| ip.parse::<Ipv6Addr>().is_ok());
    }
    // `/\.[0-9]++\.?$/D`: a dot, digits, an optional dot at the end.
    let trimmed = host.strip_suffix('.').unwrap_or(host);
    if let Some(i) = trimmed.rfind('.')
        && i + 1 < trimmed.len()
        && trimmed[i + 1..].bytes().all(|b| b.is_ascii_digit())
    {
        // FILTER_VALIDATE_IP with FILTER_FLAG_IPV4 on the full host (a
        // trailing dot fails).
        return host.parse::<Ipv4Addr>().is_ok();
    }
    // `'' === preg_replace('/[-a-zA-Z0-9_]++\.?/', '', $host)`: labels of
    // these characters, each followed by at most one dot.
    let mut prev_label = false;
    for b in host.bytes() {
        if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' {
            prev_label = true;
        } else if b == b'.' && prev_label {
            prev_label = false;
        } else {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_rules_like_symfony() {
        let any = TrustedHosts::new(&[]);
        assert_eq!(
            any.check(Some(b"Example.COM:8080")),
            Some("example.com".into())
        );
        assert_eq!(any.check(Some(b"127.0.0.1")), Some("127.0.0.1".into()));
        assert_eq!(any.check(Some(b"[::1]:80")), Some("[::1]".into()));
        assert_eq!(any.check(Some(b"a.b.")), Some("a.b.".into()));
        // Invalid hosts: 400 even without patterns.
        assert_eq!(any.check(Some(b"bad..host")), None);
        assert_eq!(any.check(Some(b"a b")), None);
        assert_eq!(any.check(Some(b"1.2.3.999")), None);
        assert_eq!(any.check(Some(b"[nope]")), None);
        assert_eq!(any.check(Some(b".leading")), None);
        let some = TrustedHosts::new(&[r"^example\.com$".into(), r"^.+\.example\.com$".into()]);
        assert!(some.check(Some(b"EXAMPLE.com")).is_some());
        assert!(some.check(Some(b"www.example.com:443")).is_some());
        assert!(some.check(Some(b"evil.com")).is_none());
        assert!(some.check(Some(b"example.com.evil.com")).is_none());
    }
}
