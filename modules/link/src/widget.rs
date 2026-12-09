//! The `link_default` widget (`LinkWidget`): URI conversion, element
//! validation, settings and summary. The form element and its validation
//! callbacks: [`crate::widget_form`].

use crate::item::LinkType;
use crate::url::LinkEnvironment;

/// The `scheme` of PHP `parse_url()`.
fn url_scheme(uri: &str) -> Option<String> {
    rupal_component::php::parse_url(uri.as_bytes())
        .and_then(|p| p.scheme)
        .map(|s| String::from_utf8_lossy(&s).into_owned())
}

/// `LinkWidget::defaultSettings()`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkWidgetSettings {
    /// `placeholder_url`
    pub placeholder_url: String,
    /// `placeholder_title`
    pub placeholder_title: String,
}

/// `LinkWidget::isNoLinkRoute()`.
pub fn is_no_link_route(route: &str) -> bool {
    matches!(route, "<nolink>" | "<none>" | "<button>")
}

/// `LinkWidget::getUriAsDisplayableString()`.
pub fn uri_as_displayable_string(uri: &str, env: &dyn LinkEnvironment) -> String {
    uri_as_displayable_string_with(uri, |id| env.node_autocomplete_label(id))
}

/// [`uri_as_displayable_string`] with the autocomplete label of a node.
pub fn uri_as_displayable_string_with(
    uri: &str,
    node_label: impl Fn(&str) -> Option<String>,
) -> String {
    let scheme = url_scheme(uri);
    let uri_reference = uri.split_once(':').map_or("", |(_, r)| r);
    match scheme.as_deref() {
        Some("internal") => {
            let path = rupal_component::php::parse_url(uri.as_bytes()).and_then(|p| p.path);
            if path.as_deref() == Some(b"/".as_slice()) {
                format!("<front>{}", uri_reference.get(1..).unwrap_or_default())
            } else {
                uri_reference.to_owned()
            }
        }
        Some("entity") => {
            let rest = uri.get(7..).unwrap_or_default();
            let (entity_type, id) = rest.split_once('/').unwrap_or((rest, ""));
            if entity_type == "node"
                && let Some(label) = node_label(id)
            {
                label
            } else {
                uri.to_owned()
            }
        }
        Some("route") if is_no_link_route(uri_reference) => uri_reference.to_owned(),
        _ => uri.to_owned(),
    }
}

/// `EntityAutocomplete::extractEntityIdFromAutocompleteInput()`:
/// `preg_match("/.+\s\(([^\)]+)\)/", ...)`.
pub fn extract_entity_id_from_autocomplete_input(input: &str) -> Option<&str> {
    // Greedy `.+` means the last "<space>(" that is followed by `[^)]+\)`
    // and has at least one character before the space. Form input is one
    // line; the newline rules of `.` are reduced to "the character before the
    // space is not a newline".
    let bytes = input.as_bytes();
    let mut i = bytes.len();
    while i > 0 {
        i -= 1;
        if bytes[i] != b'(' || i < 2 || !is_pcre_space(bytes[i - 1]) || bytes[i - 2] == b'\n' {
            continue;
        }
        let rest = &input[i + 1..];
        if let Some(close) = rest.find(')')
            && close > 0
        {
            return Some(&rest[..close]);
        }
    }
    None
}

fn is_pcre_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r')
}

/// PHP `empty($string)`.
fn php_empty_str(s: &str) -> bool {
    s.is_empty() || s == "0"
}

/// `LinkWidget::getUserEnteredStringAsUri()`.
pub fn user_entered_string_as_uri(input: &str) -> String {
    if let Some(id) = extract_entity_id_from_autocomplete_input(input) {
        return format!("entity:node/{id}");
    }
    if is_no_link_route(input) {
        return format!("route:{input}");
    }
    if !php_empty_str(input)
        && rupal_component::php::parse_url(input.as_bytes()).is_some_and(|p| p.scheme.is_none())
    {
        let s = match input.strip_prefix("<front>") {
            Some(rest) => format!("/{rest}"),
            None => input.to_owned(),
        };
        return format!("internal:{s}");
    }
    input
        .trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
        .to_owned()
}

/// `LinkWidget::validateUriElement()`: the error message for an entered value,
/// or `None` if it is valid. `%link_example` is already replaced
/// (`<em class="placeholder">https://example.com</em>`).
pub fn validate_uri_element(entered: &str, link_type: LinkType) -> Option<String> {
    let uri = user_entered_string_as_uri(entered);
    let internal = url_scheme(&uri).as_deref() == Some("internal");
    let first = entered.chars().next();
    if internal && !matches!(first, Some('/' | '?' | '#')) && !entered.starts_with("<front>") {
        let example = "<em class=\"placeholder\">https://example.com</em>";
        return Some(match link_type {
            LinkType::EXTERNAL => format!(
                "External links must be a full URL including the protocol, such as {example}."
            ),
            LinkType::INTERNAL => "Enter a content title to select it, or enter an internal path starting with /, ? or #.".to_owned(),
            _ => format!(
                "Enter a content title to select it, or enter an internal path starting with /, ? or #. External links must be a full URL including the protocol, such as {example}."
            ),
        });
    }
    None
}

/// `LinkWidget::validateTitleNoLink()`: error when the title is set and the URI is not.
pub fn validate_title_no_link(
    uri: &str,
    title: &str,
    uri_label: &str,
    title_label: &str,
) -> Option<String> {
    (uri.is_empty() && !title.is_empty()).then(|| {
        format!("The {uri_label} field is required when the {title_label} field is specified.")
    })
}

/// `LinkWidget::settingsSummary()`.
pub fn settings_summary(settings: &LinkWidgetSettings) -> Vec<String> {
    let mut summary = Vec::new();
    let title = &settings.placeholder_title;
    let url = &settings.placeholder_url;
    if php_empty_str(title) && php_empty_str(url) {
        summary.push("No placeholders".to_owned());
    } else {
        if !php_empty_str(title) {
            summary.push(format!(
                "Title placeholder: {}",
                rupal_twig::php::html_escape(title)
            ));
        }
        if !php_empty_str(url) {
            summary.push(format!(
                "URL placeholder: {}",
                rupal_twig::php::html_escape(url)
            ));
        }
    }
    summary
}

/// `LinkWidget::massageFormValues()` for one value: the entered URI becomes a
/// stored URI; options default to an empty array.
pub fn massage_uri(entered: &str) -> String {
    user_entered_string_as_uri(entered)
}
