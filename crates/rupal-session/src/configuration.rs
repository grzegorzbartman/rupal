//! `Drupal\Core\Session\SessionConfiguration` and the container parameter
//! `session.storage.options`.

use sha2::{Digest, Sha256};

/// `session.storage.options` (`core.services.yml`, `default.services.yml`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionOptions {
    /// `gc_probability` (default 1).
    pub gc_probability: u32,
    /// `gc_divisor` (default 100).
    pub gc_divisor: u32,
    /// `gc_maxlifetime` in seconds (default 200000): sessions older than this
    /// (by `sessions.timestamp`) are deleted.
    pub gc_maxlifetime: i64,
    /// `cookie_lifetime` in seconds (default 2000000); 0 = until the browser closes.
    pub cookie_lifetime: i64,
    /// `cookie_samesite` (default `Lax`).
    pub cookie_samesite: Option<String>,
    /// `name_suffix` (default empty).
    pub name_suffix: String,
    /// `cookie_domain` (default none).
    pub cookie_domain: Option<String>,
}

impl Default for SessionOptions {
    fn default() -> Self {
        Self {
            gc_probability: 1,
            gc_divisor: 100,
            gc_maxlifetime: 200_000,
            cookie_lifetime: 2_000_000,
            cookie_samesite: Some("Lax".to_owned()),
            name_suffix: String::new(),
            cookie_domain: None,
        }
    }
}

/// The parts of the request that the session configuration reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestInfo {
    /// `Request::getHost()`: lower case, without the port (IPv6 in brackets).
    pub host: String,
    /// `Request::getBasePath()`: `""` or `/dir` (no trailing slash).
    pub base_path: String,
    /// `Request::isSecure()`.
    pub secure: bool,
}

/// `SessionConfiguration::getOptions()`: the options of the session cookie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CookieOptions {
    /// The cookie name (`SESS…` or `SSESS…`).
    pub name: String,
    /// The cookie domain, `""` for none.
    pub cookie_domain: String,
    /// `cookie_secure`: the request is HTTPS.
    pub cookie_secure: bool,
    /// `cookie_lifetime`.
    pub cookie_lifetime: i64,
    /// `cookie_samesite`.
    pub cookie_samesite: Option<String>,
}

/// `session_configuration`.
#[derive(Debug, Clone, Default)]
pub struct SessionConfiguration {
    options: SessionOptions,
}

impl SessionConfiguration {
    /// The configuration of `session.storage.options`.
    pub fn new(options: SessionOptions) -> Self {
        Self { options }
    }

    /// The options.
    pub fn session_options(&self) -> &SessionOptions {
        &self.options
    }

    /// `getOptions($request)`.
    pub fn options(&self, request: &RequestInfo) -> CookieOptions {
        CookieOptions {
            name: self.name(request),
            cookie_domain: self.cookie_domain(request).unwrap_or_default(),
            cookie_secure: request.secure,
            cookie_lifetime: self.options.cookie_lifetime,
            cookie_samesite: self.options.cookie_samesite.clone(),
        }
    }

    /// `hasSession($request)`: the request has the session cookie.
    pub fn has_session(&self, request: &RequestInfo, cookie: impl Fn(&str) -> bool) -> bool {
        cookie(&self.name(request))
    }

    /// `getName($request)`: `SESS` (HTTP) or `SSESS` (HTTPS) and the first 32
    /// hex characters of the SHA-256 of the cookie domain, or else of host,
    /// base path and `name_suffix` (a trailing `/core` removed).
    pub fn name(&self, request: &RequestInfo) -> String {
        let prefix = if request.secure { "SSESS" } else { "SESS" };
        let session_name = match &self.options.cookie_domain {
            Some(domain) => domain.clone(),
            None => {
                let s = format!(
                    "{}{}{}",
                    request.host, request.base_path, self.options.name_suffix
                );
                // preg_replace('#/core$#', '', $session_name)
                match s.strip_suffix("/core") {
                    Some(rest) => rest.to_owned(),
                    None => s,
                }
            }
        };
        let hex: String = Sha256::digest(session_name.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        format!("{prefix}{}", &hex[..32])
    }

    /// `getCookieDomain($request)`: the configured domain or `.<host>`;
    /// `None` for a domain with fewer than two dots or an IPv4 address.
    pub fn cookie_domain(&self, request: &RequestInfo) -> Option<String> {
        let domain = match &self.options.cookie_domain {
            Some(d) => d.clone(),
            None => format!(".{}", request.host),
        };
        let parts = domain.split('.').count();
        (parts > 2 && !php_is_numeric(&domain.replace('.', ""))).then_some(domain)
    }
}

/// PHP 8 `is_numeric()` for a string without dots: white space, sign,
/// digits, exponent.
fn php_is_numeric(s: &str) -> bool {
    let s = s.trim_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let s = s.strip_prefix(['+', '-']).unwrap_or(s);
    let (mantissa, exponent) = match s.find(['e', 'E']) {
        Some(i) => (&s[..i], Some(&s[i + 1..])),
        None => (s, None),
    };
    let digits = |x: &str| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit());
    digits(mantissa) && exponent.is_none_or(|e| digits(e.strip_prefix(['+', '-']).unwrap_or(e)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric() {
        assert!(php_is_numeric("127001"));
        assert!(php_is_numeric("1e5"));
        assert!(!php_is_numeric("1e5com"));
        assert!(!php_is_numeric(""));
        assert!(!php_is_numeric("[::1]"));
    }
}
