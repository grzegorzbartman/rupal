//! Rupal's demo profile `demo_umami`: a food magazine with recipes, articles and pages in English
//! and Spanish, rendered by the demo theme `rupal_demo`.
//!
//! - **Default config** (`default_config/demo_umami.yml`): the config names
//!   and keys of Drupal 12.0.0-rc1's `demo_umami` (data compatibility)
//!   with Rupal's values where they are text or theme facts.
//! - **Demo content** ([`CONTENT`]): Rupal's own recipes, articles, a page,
//!   terms, media and pictures in the default content format of recipes
//!   (`_meta`, `default`, `translations`), imported by `rupal
//!   site:install demo_umami` after the install. Nothing of Drupal's Umami
//!   content (text or pictures) is used; the pictures are drawn by
//!   `scripts/rupal-ui/demo-images.py`.
//!
//! The rest of the profile: the installer's additions
//! (`rupal_installer::rupal_default_theme()`), the theme
//! (`themes/rupal_demo`).

rupal_hook::module!("demo_umami");

mod content_files;
mod translations;

// Default config of the profile.
rupal_config::default_config!(
    "demo_umami",
    include_str!("../default_config/demo_umami.yml")
);

/// The demo content: path below `content/` => bytes (YAML documents of the
/// default content format and the files of the `file` entities, beside
/// their YAML). Written by `scripts/rupal-ui/demo-content-files.py`.
pub static CONTENT: &[(&str, &[u8])] = content_files::FILES;

/// Rupal's own interface and configuration strings of the demo per
/// language, as gettext (`.po`) text: imported after the content, the
/// interface strings into `locales_*`, the configuration strings into the
/// `language.<langcode>` config collection (locale's config step).
#[must_use]
pub fn translations() -> Vec<(&'static str, String)> {
    vec![("es", gettext(translations::ES))]
}

/// A gettext document of (context, source, translation) entries.
fn gettext(entries: &[(&str, &str, &str)]) -> String {
    fn quote(s: &str) -> String {
        let mut out = String::from('"');
        for c in s.chars() {
            match c {
                '\\' => out.push_str("\\\\"),
                '"' => out.push_str("\\\""),
                '\n' => out.push_str("\\n"),
                c => out.push(c),
            }
        }
        out.push('"');
        out
    }
    let mut po = String::from(concat!(
        "msgid \"\"\nmsgstr \"\"\n",
        "\"Project-Id-Version: Rupal demo\\n\"\n",
        "\"MIME-Version: 1.0\\n\"\n",
        "\"Content-Type: text/plain; charset=utf-8\\n\"\n",
        "\"Content-Transfer-Encoding: 8bit\\n\"\n",
        "\"Plural-Forms: nplurals=2; plural=(n != 1);\\n\"\n",
    ));
    for (context, source, translation) in entries {
        po.push('\n');
        if !context.is_empty() {
            po.push_str(&format!("msgctxt {}\n", quote(context)));
        }
        po.push_str(&format!(
            "msgid {}\nmsgstr {}\n",
            quote(source),
            quote(translation)
        ));
    }
    po
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_has_documents_and_pictures() {
        let yml = CONTENT.iter().filter(|(p, _)| p.ends_with(".yml")).count();
        let jpg = CONTENT.iter().filter(|(p, _)| p.ends_with(".jpg")).count();
        assert!(yml > 30, "{yml} documents");
        assert!(jpg >= 14, "{jpg} pictures");
        for (path, bytes) in CONTENT {
            assert!(!bytes.is_empty(), "{path}");
            assert!(!path.contains(".."), "{path}");
        }
    }

    #[test]
    fn translations_are_gettext() {
        let all = translations();
        let (lc, po) = &all[0];
        assert_eq!(*lc, "es");
        assert!(po.contains("msgid \"Ingredients\"\nmsgstr \"Ingredientes\"\n"));
        assert!(po.contains("msgctxt \"Long month name\"\nmsgid \"May\"\nmsgstr \"mayo\"\n"));
    }

    #[test]
    fn default_config_decodes() {
        let parts = rupal_config::default_config::decode_document(
            "demo_umami",
            include_str!("../default_config/demo_umami.yml"),
        )
        .unwrap();
        assert!(parts[0].iter().any(|(n, _)| n == "node.type.recipe"));
        assert!(
            parts[0]
                .iter()
                .all(|(n, _)| !n.starts_with("block.block.umami"))
        );
    }
}
