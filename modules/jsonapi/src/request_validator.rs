//! `JsonApiRequestValidator::validateQueryParams()`: custom
//! (implementation-specific) query parameter names must be valid member
//! names with at least one character outside `a-z`
//! (`JsonApiSpec::isValidCustomQueryParameter()`).

use rupal_php_compat::PhpArray;

use crate::document::JsonApiError;

/// `JsonApiSpec::RESERVED_QUERY_PARAMETERS`.
pub const RESERVED_QUERY_PARAMETERS: &[&str] = &["filter", "sort", "page", "fields", "include"];

/// `MEMBER_NAME_GLOBALLY_ALLOWED_CHARACTER_CLASS`: `[a-zA-Z0-9\x{80}-\x{10FFFF}]`.
fn globally_allowed(c: char) -> bool {
    c.is_ascii_alphanumeric() || u32::from(c) >= 0x80
}

/// `MEMBER_NAME_INNER_ALLOWED_CHARACTERS`: the global class plus `-`, `_`
/// and space.
fn inner_allowed(c: char) -> bool {
    globally_allowed(c) || matches!(c, '-' | '_' | ' ')
}

/// `JsonApiSpec::isValidMemberName()`: `preg_match(MEMBER_NAME_REGEXP)`.
///
/// The pattern has the `u` modifier, so a name that is not UTF-8 does not
/// match (`preg_match()` returns `false`). Its `$` also matches before a
/// final `\n` (no `D` modifier).
#[must_use]
pub fn is_valid_member_name(name: &[u8]) -> bool {
    let Ok(name) = std::str::from_utf8(name) else {
        return false;
    };
    let name = name.strip_suffix('\n').unwrap_or(name);
    let chars: Vec<char> = name.chars().collect();
    match chars.as_slice() {
        [] => false,
        [only] => globally_allowed(*only),
        [first, inner @ .., last] => {
            globally_allowed(*first)
                && globally_allowed(*last)
                && inner.iter().all(|c| inner_allowed(*c))
        }
    }
}

/// `JsonApiSpec::isValidCustomQueryParameter()`: a valid member name with a
/// character outside `a-z` (`preg_match('/[^a-z]/u')`).
#[must_use]
pub fn is_valid_custom_query_parameter(name: &[u8]) -> bool {
    is_valid_member_name(name)
        && std::str::from_utf8(name).is_ok_and(|s| s.chars().any(|c| !c.is_ascii_lowercase()))
}

/// `validateQueryParams()`: the 400 error for the invalid parameter names of
/// `$request->query` (keys in request order), or `None`.
///
/// `uri_without_query` is `getSchemeAndHttpHost() . getBaseUrl() .
/// getPathInfo()`: the `Link` header of the `_format` error.
#[must_use]
pub fn validate_query_params(query: &PhpArray, uri_without_query: &str) -> Option<JsonApiError> {
    let invalid: Vec<String> = query
        .iter()
        .map(|(k, _)| k.to_php_string())
        .filter(|name| {
            !RESERVED_QUERY_PARAMETERS
                .iter()
                .any(|r| r.as_bytes() == name.as_slice())
                && !is_valid_custom_query_parameter(name)
        })
        .map(|name| String::from_utf8_lossy(&name).into_owned())
        .collect();
    if invalid.is_empty() {
        return None;
    }
    let mut error = if invalid.iter().any(|n| n == "_format") {
        let mut e = JsonApiError::new(
            400,
            "JSON:API does not need that ugly '_format' query string! \u{1f918} Use the URL provided in 'links' \u{1f64f}",
        );
        e.link = Some(uri_without_query.to_owned());
        e
    } else {
        let mut e = JsonApiError::new(
            400,
            format!(
                "The following query parameters violate the JSON:API spec: '{}'.",
                invalid.join("', '")
            ),
        );
        e.link = Some("https://jsonapi.org/format/#query-parameters".to_owned());
        e
    };
    // `CacheableBadRequestHttpException` with the `url.query_args` context.
    error.contexts = vec!["url.query_args".to_owned()];
    Some(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(q: &str) -> Option<JsonApiError> {
        validate_query_params(
            &rupal_component::php::parse_str(q.as_bytes()),
            "http://h/jsonapi",
        )
    }

    /// The names that PHP 12.0.0-rc1 answered on the scratch site
    /// (`?<name>=1` on `/jsonapi/node/article/{uuid}`, 2026-12-02).
    #[test]
    fn php_answers() {
        for ok in [
            "R", "rX", "r_x", "a.b", "1", "r1", "\u{e9}", "filter", "page", "ab\n",
        ] {
            assert!(
                names(&format!("{}=1", ok.replace('\n', "%0A"))).is_none(),
                "{ok:?} is valid"
            );
        }
        for bad in ["_r", "r", "ab-", "%5Fr", "_r[a]", "_r", "resourceversion"] {
            assert!(names(&format!("{bad}=1")).is_some(), "{bad:?} is invalid");
        }
        // `resourceVersion` is not reserved but valid (an upper-case letter).
        assert!(names("resourceVersion=id:1").is_none());
    }

    #[test]
    fn message_lists_names_in_request_order() {
        let e = names("filter[x]=1&_r=1&r-=2&z=3").unwrap_or_else(|| JsonApiError::new(0, ""));
        assert_eq!(
            e.detail,
            "The following query parameters violate the JSON:API spec: '_r', 'r-', 'z'."
        );
        assert_eq!(
            e.link.as_deref(),
            Some("https://jsonapi.org/format/#query-parameters")
        );
        assert_eq!(e.status, 400);
    }

    #[test]
    fn format_parameter() {
        let e = names("x=1&_format=api_json").unwrap_or_else(|| JsonApiError::new(0, ""));
        assert!(
            e.detail
                .starts_with("JSON:API does not need that ugly '_format'")
        );
        assert_eq!(e.link.as_deref(), Some("http://h/jsonapi"));
    }

    #[test]
    fn member_names() {
        assert!(!is_valid_member_name(b""));
        assert!(is_valid_member_name(b"a"));
        assert!(!is_valid_member_name(b"-"));
        assert!(is_valid_member_name(b"a b"));
        assert!(!is_valid_member_name(b"a "));
        assert!(!is_valid_member_name(b"\xff"));
        assert!(!is_valid_member_name(b"a\n\n"));
    }
}
