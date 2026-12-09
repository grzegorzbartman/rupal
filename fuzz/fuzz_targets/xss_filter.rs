//! `Xss::filter()`, `Xss::filterAdmin()`, `Html::escape()` and
//! `UrlHelper::stripDangerousProtocols()`.
//!
//! Properties: the filtered HTML has no event handler attribute, no `style`
//! attribute and no URL attribute with a scheme outside the allowed list
//! (as a browser tokenizes it); `Html::escape()` output has no raw markup
//! characters; `stripDangerousProtocols()` is idempotent and leaves no
//! disallowed scheme.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rupal_component::url_helper::{AllowedProtocols, strip_dangerous_protocols};
use rupal_component::{html, xss};
use rupal_fuzz::{DEFAULT_PROTOCOLS, xss_problem};

fuzz_target!(|data: &[u8]| {
    let protocols = AllowedProtocols::new(DEFAULT_PROTOCOLS.iter().copied());
    let Some((&mode, input)) = data.split_first() else {
        return;
    };
    let Ok(text) = std::str::from_utf8(input) else {
        assert_eq!(xss::filter_bytes(input, None, &protocols), "");
        return;
    };
    let filtered = match mode % 3 {
        0 => xss::filter(text, None, &protocols),
        1 => xss::filter_admin(text, &protocols),
        _ => xss::filter(text, Some(&["a", "img", "div", "svg"]), &protocols),
    };
    if let Some(problem) = xss_problem(&filtered, DEFAULT_PROTOCOLS) {
        panic!("XSS in filtered output: {problem}\n--- input\n{text:?}\n--- output\n{filtered:?}");
    }

    let escaped = html::escape(text);
    assert!(
        !escaped.contains(['<', '>', '"', '\'']),
        "Html::escape left markup: {escaped:?}"
    );

    let stripped = strip_dangerous_protocols(text, &protocols);
    assert_eq!(
        strip_dangerous_protocols(&stripped, &protocols),
        stripped,
        "stripDangerousProtocols is not idempotent"
    );
    if let Some(colon) = stripped.find(':')
        && colon > 0
    {
        let scheme = &stripped[..colon];
        if !scheme.contains(['/', '?', '#']) {
            assert!(
                DEFAULT_PROTOCOLS.contains(&scheme.to_ascii_lowercase().as_str()),
                "disallowed scheme left: {stripped:?}"
            );
        }
    }
});
