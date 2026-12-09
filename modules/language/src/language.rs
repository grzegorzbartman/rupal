//! Languages from config: `ConfigurableLanguageManager::getLanguages()`,
//! `getDefaultLanguage()`, `isMultilingual()` and `Language::sort()`.

use std::collections::BTreeMap;

use rupal_php_compat::{PhpArray, Value};

/// `LanguageInterface::LANGCODE_NOT_SPECIFIED`.
pub const LANGCODE_NOT_SPECIFIED: &str = "und";
/// `LanguageInterface::LANGCODE_NOT_APPLICABLE`.
pub const LANGCODE_NOT_APPLICABLE: &str = "zxx";

/// `Drupal\Core\Language\Language` as the language module builds it from a
/// `language.entity.<id>` config object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
    /// `getId()`.
    pub id: String,
    /// `getName()` (the config `label`).
    pub name: String,
    /// `getDirection()`: `ltr` or `rtl`.
    pub direction: String,
    /// `getWeight()`.
    pub weight: i64,
    /// `isLocked()`.
    pub locked: bool,
}

impl Language {
    fn from_config(data: &PhpArray) -> Option<Self> {
        let text = |k: &str| data.get(k).map(rupal_page::context::php_text);
        Some(Self {
            id: text("id").filter(|s| !s.is_empty())?,
            name: text("label").unwrap_or_default(),
            direction: text("direction")
                .filter(|d| !d.is_empty())
                .unwrap_or_else(|| "ltr".into()),
            weight: match data.get("weight") {
                Some(Value::Int(i)) => *i,
                Some(v) => rupal_page::context::php_text(v).parse().unwrap_or(0),
                None => 0,
            },
            locked: matches!(data.get("locked"), Some(Value::Bool(true)))
                || matches!(data.get("locked"), Some(Value::Int(1))),
        })
    }

    /// The site default language when config has none (`en`).
    fn fallback(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            name: id.to_owned(),
            direction: "ltr".into(),
            weight: 0,
            locked: false,
        }
    }
}

/// The languages of the site (`getLanguages(STATE_ALL)`, sorted).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LanguageList {
    default: String,
    all: Vec<Language>,
}

impl LanguageList {
    /// Builds the list from config objects: `system.site:default_langcode`
    /// and the `language.entity.*` objects.
    pub fn from_config(config: &BTreeMap<String, PhpArray>) -> Self {
        let default = config
            .get("system.site")
            .and_then(|s| s.get("default_langcode"))
            .map(rupal_page::context::php_text)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "en".into());
        // The default language and the locked defaults first (they are
        // replaced by their config entities), then every config entity.
        let mut by_id: Vec<Language> = Vec::new();
        let put = |l: Language, list: &mut Vec<Language>| {
            if let Some(slot) = list.iter_mut().find(|x| x.id == l.id) {
                *slot = l;
            } else {
                list.push(l);
            }
        };
        put(Language::fallback(&default), &mut by_id);
        for (i, (id, name)) in [
            (LANGCODE_NOT_SPECIFIED, "Not specified"),
            (LANGCODE_NOT_APPLICABLE, "Not applicable"),
        ]
        .into_iter()
        .enumerate()
        {
            put(
                Language {
                    id: id.into(),
                    name: name.into(),
                    direction: "ltr".into(),
                    weight: i64::try_from(i).unwrap_or(0) + 1,
                    locked: true,
                },
                &mut by_id,
            );
        }
        for (name, data) in config {
            if name.starts_with("language.entity.")
                && let Some(l) = Language::from_config(data)
            {
                put(l, &mut by_id);
            }
        }
        sort(&mut by_id);
        Self {
            default,
            all: by_id,
        }
    }

    /// `getDefaultLanguage()`.
    pub fn default_language(&self) -> Language {
        self.get(&self.default)
            .cloned()
            .unwrap_or_else(|| Language::fallback(&self.default))
    }

    /// The default langcode.
    pub fn default_id(&self) -> &str {
        &self.default
    }

    /// A language of the full list.
    pub fn get(&self, id: &str) -> Option<&Language> {
        self.all.iter().find(|l| l.id == id)
    }

    /// `getLanguages(STATE_CONFIGURABLE)`: the languages that are not locked.
    pub fn configurable(&self) -> impl Iterator<Item = &Language> {
        self.all.iter().filter(|l| !l.locked)
    }

    /// `getLanguages(STATE_ALL)`.
    pub fn all(&self) -> &[Language] {
        &self.all
    }

    /// A configurable language (`isset(getLanguages()[$id])`).
    pub fn configurable_language(&self, id: &str) -> Option<&Language> {
        self.configurable().find(|l| l.id == id)
    }

    /// `isMultilingual()`: more than one configurable language.
    pub fn is_multilingual(&self) -> bool {
        self.configurable().count() > 1
    }
}

/// `Language::sort()`: by weight, then by name (`strnatcasecmp`); `uasort`
/// is stable.
pub fn sort(languages: &mut [Language]) {
    languages.sort_by(|a, b| {
        a.weight
            .cmp(&b.weight)
            .then_with(|| rupal_config::entity::strnatcasecmp(a.name.as_bytes(), b.name.as_bytes()))
    });
}

/// `LanguageManager::getStandardLanguageList()`: (langcode, English name),
/// Drupal 12.0.0-rc1.
pub const STANDARD_LANGUAGES: &[(&str, &str)] = &[
    ("af", "Afrikaans"),
    ("am", "Amharic"),
    ("ar", "Arabic"),
    ("ast", "Asturian"),
    ("az", "Azerbaijani"),
    ("be", "Belarusian"),
    ("bg", "Bulgarian"),
    ("bn", "Bengali"),
    ("bo", "Tibetan"),
    ("br", "Breton"),
    ("bs", "Bosnian"),
    ("ca", "Catalan"),
    ("cs", "Czech"),
    ("cy", "Welsh"),
    ("da", "Danish"),
    ("de", "German"),
    ("dz", "Dzongkha"),
    ("el", "Greek"),
    ("en", "English"),
    ("en-gb", "English, British"),
    ("en-x-simple", "Simple English"),
    ("eo", "Esperanto"),
    ("es", "Spanish"),
    ("et", "Estonian"),
    ("eu", "Basque"),
    ("fa", "Persian, Farsi"),
    ("fi", "Finnish"),
    ("fil", "Filipino"),
    ("fo", "Faeroese"),
    ("fr", "French"),
    ("fy", "Frisian, Western"),
    ("ga", "Irish"),
    ("gd", "Scots Gaelic"),
    ("gl", "Galician"),
    ("gsw-berne", "Swiss German"),
    ("gu", "Gujarati"),
    ("haw", "Hawaiian"),
    ("he", "Hebrew"),
    ("hi", "Hindi"),
    ("hr", "Croatian"),
    ("ht", "Haitian Creole"),
    ("hu", "Hungarian"),
    ("hy", "Armenian"),
    ("id", "Indonesian"),
    ("is", "Icelandic"),
    ("it", "Italian"),
    ("ja", "Japanese"),
    ("jv", "Javanese"),
    ("ka", "Georgian"),
    ("kk", "Kazakh"),
    ("km", "Khmer"),
    ("kn", "Kannada"),
    ("ko", "Korean"),
    ("ku", "Kurdish"),
    ("ky", "Kyrgyz"),
    ("lo", "Lao"),
    ("lt", "Lithuanian"),
    ("lv", "Latvian"),
    ("mg", "Malagasy"),
    ("mk", "Macedonian"),
    ("ml", "Malayalam"),
    ("mn", "Mongolian"),
    ("mr", "Marathi"),
    ("ms", "Malay"),
    ("mt", "Maltese"),
    ("my", "Burmese"),
    ("ne", "Nepali"),
    ("nl", "Dutch"),
    ("nb", "Norwegian Bokmål"),
    ("nn", "Norwegian Nynorsk"),
    ("oc", "Occitan"),
    ("or", "Odia"),
    ("os", "Ossetian"),
    ("pa", "Punjabi"),
    ("pl", "Polish"),
    ("prs", "Persian, Afghanistan"),
    ("ps", "Pashto"),
    ("pt", "Portuguese, International"),
    ("pt-pt", "Portuguese, Portugal"),
    ("pt-br", "Portuguese, Brazil"),
    ("rhg", "Rohingya"),
    ("rm-rumgr", "Rumantsch Grischun"),
    ("ro", "Romanian"),
    ("ru", "Russian"),
    ("rw", "Kinyarwanda"),
    ("sco", "Scots"),
    ("se", "Northern Sami"),
    ("si", "Sinhala"),
    ("sk", "Slovak"),
    ("sl", "Slovenian"),
    ("sq", "Albanian"),
    ("sr", "Serbian"),
    ("sv", "Swedish"),
    ("sw", "Swahili"),
    ("ta", "Tamil"),
    ("ta-lk", "Tamil, Sri Lanka"),
    ("te", "Telugu"),
    ("th", "Thai"),
    ("tr", "Turkish"),
    ("tyv", "Tuvan"),
    ("ug", "Uyghur"),
    ("uk", "Ukrainian"),
    ("ur", "Urdu"),
    ("vi", "Vietnamese"),
    ("xx-lolspeak", "Lolspeak"),
    ("zh-hans", "Chinese, Simplified"),
    ("zh-hant", "Chinese, Traditional"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(id: &str, label: &str, weight: i64, locked: bool) -> PhpArray {
        let mut a = PhpArray::new();
        a.insert("id", Value::str(id));
        a.insert("label", Value::str(label));
        a.insert("direction", Value::str("ltr"));
        a.insert("weight", Value::Int(weight));
        a.insert("locked", Value::Bool(locked));
        a
    }

    #[test]
    fn sorted_by_weight_then_name() {
        let mut c = BTreeMap::new();
        c.insert(
            "language.entity.pl".into(),
            entity("pl", "Polish", 0, false),
        );
        c.insert(
            "language.entity.de".into(),
            entity("de", "German", 0, false),
        );
        c.insert(
            "language.entity.en".into(),
            entity("en", "English", 0, false),
        );
        c.insert(
            "language.entity.und".into(),
            entity("und", "Not specified", 2, true),
        );
        c.insert(
            "language.entity.zxx".into(),
            entity("zxx", "Not applicable", 3, true),
        );
        let list = LanguageList::from_config(&c);
        let ids: Vec<&str> = list.all().iter().map(|l| l.id.as_str()).collect();
        assert_eq!(ids, ["en", "de", "pl", "und", "zxx"]);
        let conf: Vec<&str> = list.configurable().map(|l| l.id.as_str()).collect();
        assert_eq!(conf, ["en", "de", "pl"]);
        assert!(list.is_multilingual());
        assert_eq!(list.default_language().name, "English");
    }

    #[test]
    fn monolingual_without_config() {
        let list = LanguageList::from_config(&BTreeMap::new());
        assert!(!list.is_multilingual());
        assert_eq!(list.default_id(), "en");
    }
}
