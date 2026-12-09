//! `TimezoneController::getTimezone()` (route `system.timezone`,
//! `/system/timezone/{abbreviation}/{offset}/{is_daylight_saving_time}`):
//! the time zone name of PHP's `timezone_name_from_abbr()` as JSON
//! (`"Europe\/Berlin"`, or `false`), for the time zone detection of the
//! user and installer forms.
//!
//! `timezone_name_from_abbr()` is timelib's `abbr_search()` on its lookup
//! table and its fallback map ([`crate::timezone_abbr`], data of PHP
//! 8.5.13).

use std::borrow::Cow;

use std::sync::Arc;

use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
};
use rupal_php_compat::Value;
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::timezone_abbr::{FALLBACK, LOOKUP};

/// PHP `timezone_name_from_abbr($abbr, $offset, $isdst)` (timelib's
/// `timelib_timezone_id_from_abbr()`): `utc` and `gmt` are `UTC`; the first
/// entry of the abbreviation with the offset (or the first entry of the
/// abbreviation, or the first with an offset of -1); else the fallback map
/// by offset and DST flag. `None` is PHP's `false`.
#[must_use]
pub fn timezone_name_from_abbr(abbr: &str, offset: i64, isdst: i64) -> Option<&'static str> {
    if abbr.eq_ignore_ascii_case("utc") || abbr.eq_ignore_ascii_case("gmt") {
        return Some("UTC");
    }
    let mut first: Option<Option<&'static str>> = None;
    for &(name, _, gmtoffset, tz) in LOOKUP {
        if !name.eq_ignore_ascii_case(abbr) {
            continue;
        }
        if first.is_none() {
            first = Some(tz);
            if offset == -1 {
                return tz;
            }
        }
        if i64::from(gmtoffset) == offset {
            return tz;
        }
    }
    if let Some(tz) = first {
        return tz;
    }
    FALLBACK
        .iter()
        .find(|(o, t, _)| i64::from(*o) == offset && i64::from(*t) == isdst)
        .map(|(_, _, tz)| *tz)
}

/// PHP `intval()` of a route value (`\-?\d+`): the integer, saturated on
/// overflow like `strtol()`.
fn intval(s: &str) -> i64 {
    let t = s.trim_start();
    let (negative, digits) = match t.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let digits: String = digits.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return 0;
    }
    match digits.parse::<i64>() {
        Ok(v) if negative => -v,
        Ok(v) => v,
        Err(_) if negative => i64::MIN,
        Err(_) => i64::MAX,
    }
}

/// `getTimezone($abbreviation, $offset, $is_daylight_saving_time)`: the
/// JSON body.
#[must_use]
pub fn get_timezone(abbreviation: &str, offset: &str, is_dst: Option<&str>) -> String {
    let offset = intval(offset);
    if !(-60000..=60000).contains(&offset) {
        return "false".into();
    }
    let isdst = match is_dst {
        Some(v) => {
            let original = intval(v);
            let clamped = original.clamp(-1, 1);
            if original != clamped {
                return "false".into();
            }
            clamped
        }
        // timezone_name_from_abbr($abbr, $offset, NULL): 0.
        None => 0,
    };
    // An abbreviation of "0" is the empty string.
    let abbreviation = if abbreviation == "0" {
        ""
    } else {
        abbreviation
    };
    match timezone_name_from_abbr(abbreviation, offset, isdst) {
        Some(tz) => rupal_page::json::encode(&Value::str(tz)),
        None => "false".into(),
    }
}

/// `Drupal\system\Controller\TimezoneController.getTimezone`.
#[plugin(Controller, id = "Drupal\\system\\Controller\\TimezoneController.getTimezone", definition = ControllerDefinition {
    callable: Cow::Borrowed("\\Drupal\\system\\Controller\\TimezoneController::getTimezone"),
})]
#[derive(Debug)]
pub struct TimezoneController;

impl CreatePlugin<Controller> for TimezoneController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for TimezoneController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "TimezoneController needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        _ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let raw = &request.raw_parameters;
            let text = |k: &str| raw.get(k).map(rupal_page::context::php_text);
            let abbreviation = text("abbreviation").unwrap_or_default();
            let offset = text("offset").unwrap_or_else(|| "-1".to_owned());
            let is_dst = raw
                .get("is_daylight_saving_time")
                .filter(|v| !matches!(v, Value::Null))
                .map(rupal_page::context::php_text);
            let body = get_timezone(&abbreviation, &offset, is_dst.as_deref());
            Ok(ControllerResponse::Binary {
                status: 200,
                headers: vec![("content-type".into(), "application/json".into())],
                body: body.into_bytes(),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `timezone_name_from_abbr()` of PHP 8.5.13
    /// (`scripts/drafts/timezone-abbr.php`).
    #[test]
    fn matches_php() {
        let cases: &[(&str, i64, i64, Option<&str>)] = &[
            ("CET", 3600, 0, Some("Europe/Berlin")),
            ("CET", 7200, 1, Some("Europe/Kaliningrad")),
            ("cet", 0, 0, Some("Europe/Berlin")),
            ("EST", -18000, 0, Some("America/New_York")),
            ("EST", -14400, 1, Some("America/New_York")),
            ("", 3600, 1, Some("Europe/London")),
            ("", 3600, 0, Some("Europe/Paris")),
            ("XYZ", 19800, 0, Some("Asia/Kolkata")),
            ("utc", 3600, 0, Some("UTC")),
            ("GMT", -3600, 1, Some("UTC")),
            ("IST", 3600, 1, Some("Europe/Dublin")),
            ("IST", 19800, 0, Some("Asia/Calcutta")),
            ("IST", 7200, 0, Some("Asia/Jerusalem")),
            ("PST", -1, -1, Some("America/Los_Angeles")),
            ("", -1, -1, None),
            ("", 0, 0, Some("Europe/London")),
            ("", 0, -1, None),
            ("", 45, 0, None),
            ("BST", 3600, 1, Some("Europe/London")),
            ("A", 3600, 0, None),
            ("ACDT", 37800, 1, Some("Australia/Adelaide")),
        ];
        for (abbr, offset, dst, want) in cases {
            assert_eq!(
                timezone_name_from_abbr(abbr, *offset, *dst),
                *want,
                "{abbr} {offset} {dst}"
            );
        }
    }

    /// The bodies of the PHP scratch site.
    #[test]
    fn controller_bodies() {
        assert_eq!(
            get_timezone("CET", "3600", Some("0")),
            "\"Europe\\/Berlin\""
        );
        assert_eq!(get_timezone("0", "3600", Some("1")), "\"Europe\\/London\"");
        assert_eq!(
            get_timezone("XYZ", "19800", Some("0")),
            "\"Asia\\/Kolkata\""
        );
        assert_eq!(get_timezone("CET", "99999", Some("0")), "false");
        assert_eq!(
            get_timezone("CET", "3600", Some("-1")),
            "\"Europe\\/Berlin\""
        );
        assert_eq!(intval("99999999999999999999"), i64::MAX);
    }
}
