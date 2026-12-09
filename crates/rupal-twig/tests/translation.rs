//! `t`/`trans` through the request's translation manager and `in` on an `Attribute`.

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::sync::Arc;

use rupal_string_translation::{PluralFormula, StringTranslator, TranslationManager};
use rupal_twig::{TwigEngine, Value};

#[derive(Debug)]
struct De(PluralFormula);

impl StringTranslator for De {
    fn get_string_translation(
        &self,
        langcode: &str,
        source: &str,
        context: &str,
    ) -> Option<String> {
        match (langcode, source, context) {
            ("de", "Log in", "") => Some("Anmelden".into()),
            ("de", "May", "Long month name") => Some("Mai".into()),
            ("de", "Submitted by @author on @date", "") => Some("Von @author am @date".into()),
            ("de", "@count item\u{3}@count items", "") => {
                Some("@count Element\u{3}@count Elemente".into())
            }
            _ => None,
        }
    }

    fn plural_formula(&self, _langcode: &str) -> Option<&PluralFormula> {
        Some(&self.0)
    }
}

fn render(main: &'static str) -> String {
    let e = TwigEngine::new(Box::new(move |name| {
        (name == "main").then(|| main.to_owned())
    }));
    e.render("main", Value::from(())).unwrap()
}

#[test]
fn filters_and_tags_translate_in_the_current_language() {
    let template = "{{ 'Log in'|t }}|{{ 'May'|t({}, {'context': 'Long month name'}) }}|{{ 'May'|t }}|\
{% trans %}Submitted by {{ author }} on {{ date }}{% endtrans %}|\
{% set count = 3 %}{% trans %}{{ count }} item{% plural count %}{{ count }} items{% endtrans %}";
    let english = render(template);
    assert_eq!(english, "Log in|May|May|Submitted by  on |3 items");
    let formula = PluralFormula {
        plurals: 2,
        formula: BTreeMap::from([(1, 0)]),
        default: 1,
    };
    let manager = Arc::new(TranslationManager::new(
        "de",
        vec![Arc::new(De(formula))],
        true,
    ));
    let _guard = rupal_string_translation::enter_thread(Some(manager));
    assert_eq!(render(template), "Anmelden|Mai|May|Von  am |3 Elemente");
}

#[test]
fn in_compares_attribute_values_as_strings() {
    assert_eq!(
        render(
            "{% set a = create_attribute({'class': ['select-all']}) %}{{ 'select-all' in a ? 'y' : 'n' }}{{ 'class' in a ? 'y' : 'n' }}{{ 'x' in a ? 'y' : 'n' }}"
        ),
        "ynn"
    );
}
