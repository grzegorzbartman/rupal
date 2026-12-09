//! Port of `LinkItemUrlValidationTest` (Kernel): the PHP test data is the
//! oracle. Only the link module violations are compared; the PHP test also
//! expects `PrimitiveType` ("This value should be of the correct primitive
//! type.") from the `uri` data type, which belongs to TypedData (phase 3).

#![allow(clippy::unwrap_used, clippy::panic)]

use rupal_module_link::constraints::validate_item;
use rupal_module_link::url::{RouteError, RouteParams};
use rupal_module_link::{LinkEnvironment, LinkFieldDefinition, LinkFieldSettings, LinkItem};

/// No routes: external URLs never reach the router.
struct NoRoutes;

impl LinkEnvironment for NoRoutes {
    fn match_path(&self, _path: &str) -> Option<(String, RouteParams)> {
        None
    }
    fn generate(&self, _route: &str, _params: &RouteParams) -> Result<String, RouteError> {
        Err(RouteError::NotFound)
    }
    fn route_access(&self, _route: &str, _params: &RouteParams) -> bool {
        false
    }
    fn has_permission(&self, _permission: &str) -> bool {
        true
    }
    fn node_autocomplete_label(&self, _id: &str) -> Option<String> {
        None
    }
}

const INVALID: &str = "The URL '%s' is invalid.";
const PROTOCOL: &str = "The URL '%s' has an invalid protocol.";

#[test]
fn external_link_validation() {
    let cases: &[(&str, &[&str])] = &[
        ("invalid://not-a-valid-protocol", &[PROTOCOL]),
        ("http://www.example.com/", &[]),
        (
            "http://www.example.com/strings_(string_within_parenthesis)",
            &[],
        ),
        ("http://www.example.com/numbers_(9999)", &[]),
        ("http://www.example.com/?name=ferret&color=purple", &[]),
        ("http://www.example.com/page?name=ferret&color=purple", &[]),
        ("http://www.example.com?a=&b[]=c&d[]=e&d[]=f&h==", &[]),
        ("http://www.example.com#colors", &[]),
        ("http://foo.com/blah_blah", &[]),
        ("http://foo.com/blah_blah/", &[]),
        ("http://foo.com/blah_blah_(wikipedia)", &[]),
        ("http://foo.com/blah_blah_(wikipedia)_(again)", &[]),
        ("http://www.example.com/wpstyle/?p=364", &[]),
        ("https://www.example.com/foo/?bar=baz&inga=42&quux", &[]),
        ("http://✪df.ws/123", &[]),
        ("http://userid:password@example.com:8080", &[]),
        ("http://userid:password@example.com:8080/", &[]),
        ("http://userid@example.com", &[]),
        ("http://userid@example.com/", &[]),
        ("http://userid@example.com:8080", &[]),
        ("http://userid@example.com:8080/", &[]),
        ("http://userid:password@example.com", &[]),
        ("http://userid:password@example.com/", &[]),
        ("http://➡.ws/䨹", &[]),
        ("http://⌘.ws", &[]),
        ("http://⌘.ws/", &[]),
        ("http://foo.com/blah_(wikipedia)#cite-1", &[]),
        ("http://foo.com/blah_(wikipedia)_blah#cite-1", &[]),
        ("http://foo.com/unicode_(✪)_in_parens", &[]),
        ("http://foo.com/(something)?after=parens", &[]),
        ("http://☺.damowmow.com/", &[]),
        ("http://code.google.com/events/#&product=browser", &[]),
        ("http://j.mp", &[]),
        ("ftp://foo.bar/baz", &[]),
        ("http://foo.bar/?q=Test%20URL-encoded%20stuff", &[]),
        ("http://مثال.إختبار", &[]),
        ("http://例子.测试", &[]),
        ("http://-.~_!$&'()*+,;=:%40:80%2f::::::@example.com", &[]),
        ("http://1337.net", &[]),
        ("http://a.b-c.de", &[]),
        ("radar://1234", &[PROTOCOL]),
        ("h://test", &[PROTOCOL]),
        ("ftps://foo.bar/", &[PROTOCOL]),
        ("http://", &[INVALID]),
        ("http://?", &[INVALID]),
        ("http://??", &[INVALID]),
        ("http://??/", &[INVALID]),
        ("http://#", &[INVALID]),
        ("http://##", &[INVALID]),
        ("http://##/", &[INVALID]),
        ("//", &[INVALID]),
        ("///a", &[INVALID]),
        ("///", &[INVALID]),
        ("http:///a", &[INVALID]),
    ];
    let def = LinkFieldDefinition {
        label: "Field test".to_owned(),
        settings: LinkFieldSettings::default(),
    };
    for (uri, want) in cases {
        let got: Vec<String> = validate_item(&LinkItem::from_uri(uri), &def, &NoRoutes)
            .into_iter()
            .map(|v| v.message)
            .collect();
        let escaped = rupal_twig::php::html_escape(uri);
        let want: Vec<String> = want.iter().map(|m| m.replace("%s", &escaped)).collect();
        assert_eq!(got, want, "{uri}");
    }
}
