//! `ParseException::getMessage()` of Symfony YAML 8.2 (through Drupal's
//! `Yaml::decode()` on PHP 8.5, Drupal 12.0.0-rc1): the messages that the
//! single configuration import shows for invalid YAML.

#[test]
fn parse_errors_have_symfonys_messages() {
    let cases: &[(&str, &str)] = &[
        (
            "name: [unclosed\nlabel: x\n",
            "Malformed inline YAML string at line 3.",
        ),
        (
            "name: x\n  bad: indent\n",
            "A colon cannot be used in an unquoted mapping value at line 2 (near \"  bad: indent\").",
        ),
        ("a: b\nc", "Unable to parse at line 2 (near \"c\")."),
        (
            "- a\nb: c\n",
            "You cannot define a mapping item when in a sequence at line 2 (near \"b: c\").",
        ),
    ];
    for (yaml, expected) in cases {
        let e = rupal_yaml::decode(yaml.as_bytes()).expect_err(yaml);
        assert_eq!(e.symfony_message(), *expected, "{yaml:?}");
    }
}
