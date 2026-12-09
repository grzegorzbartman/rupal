//! The help of a site on a Drupal theme (the legacy path): Drupal's help topics read from the docroot and the PHP
//! text of `HelpHooks::help()`. A page in a Rupal theme never calls this
//! module (it lists Rupal's own topics, [`crate::topics`]); the HTML parity
//! of `/admin/help` on the reference site still compares this path with PHP.
//!
//! `HelpTopicDiscovery` and `HelpTopicPluginManager::findDefinitions()`: the
//! front matter of `help_topics/*.html.twig` of the core directory, the
//! enabled modules and the installed themes; topics whose provider, the
//! plugin ID prefix, is not enabled are dropped.

use std::path::Path;

use rupal_page::PageContext;
use rupal_page::help::HelpArgs;
use rupal_php_compat::Value;

use crate::topics::HelpTopic;

/// The front matter of a help topic file (between the `---` lines at the
/// top), decoded. `None` without front matter or with malformed YAML.
#[must_use]
pub fn front_matter(source: &str) -> Option<Value> {
    let rest = source.strip_prefix("---\n")?;
    let end = rest.find("\n---")?;
    rupal_yaml::decode(rest.get(..end)?.as_bytes()).ok()
}

/// The topics of one `help_topics` directory, sorted by file name.
fn scan(dir: &Path) -> Vec<HelpTopic> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(".html.twig"))
        })
        .collect();
    files.sort();
    let mut out = Vec::new();
    for path in files {
        let Some(id) = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".html.twig"))
        else {
            continue;
        };
        let Ok(source) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Some(data) = front_matter(&source) else {
            continue;
        };
        let Some(label) = data.get("label").and_then(Value::as_str) else {
            continue;
        };
        let top_level = matches!(data.get("top_level"), Some(Value::Bool(true)));
        let related = match data.get("related") {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|(_, v)| v.as_str().map(str::to_owned))
                .collect(),
            _ => Vec::new(),
        };
        out.push(HelpTopic {
            id: id.to_owned(),
            label: label.to_owned(),
            top_level,
            related,
        });
    }
    out
}

/// Drupal's help topic definitions of a site: `core/help_topics`, then
/// each enabled module's and each installed theme's `help_topics`
/// directory. A topic is kept when its provider (the ID before the first
/// `.`) is `core`, an enabled module or an installed theme.
#[must_use]
pub fn definitions(docroot: &Path, modules: &[String], themes: &[String]) -> Vec<HelpTopic> {
    let mut dirs = vec![docroot.join("core/help_topics")];
    for name in modules.iter().chain(themes) {
        if let Some(p) = rupal_page::site::extension_path(name) {
            dirs.push(docroot.join(p).join("help_topics"));
        }
    }
    let provider_exists =
        |p: &str| p == "core" || modules.iter().any(|m| m == p) || themes.iter().any(|t| t == p);
    let mut out: Vec<HelpTopic> = Vec::new();
    for dir in dirs {
        for topic in scan(&dir) {
            let provider = topic.id.split('.').next().unwrap_or_default();
            if provider_exists(provider) && !out.iter().any(|t| t.id == topic.id) {
                out.push(topic);
            }
        }
    }
    out
}

/// The installed themes (`core.extension:theme`).
fn installed_themes(ctx: &PageContext) -> Vec<String> {
    match ctx
        .config
        .get("core.extension")
        .and_then(|c| c.get("theme"))
    {
        Some(Value::Array(t)) => t
            .iter()
            .map(|(k, _)| match k {
                rupal_php_compat::ArrayKey::Int(i) => i.to_string(),
                rupal_php_compat::ArrayKey::Str(s) => String::from_utf8_lossy(s).into_owned(),
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Drupal's help topics of the site of `ctx` (its docroot, enabled modules
/// and installed themes).
#[must_use]
pub fn site_topics(ctx: &PageContext) -> Vec<HelpTopic> {
    definitions(&ctx.site_root, &ctx.modules, &installed_themes(ctx))
}

/// PHP's `HelpHooks::help()` text of `help.main`.
pub(crate) fn main(args: &HelpArgs<'_>) -> String {
    let mut o = String::from("<h2>Getting Started</h2>");
    o.push_str("<p>Follow these steps to set up and start using your website:</p>");
    o.push_str("<ol>");
    o.push_str(&format!(
        "<li><strong>Configure your website</strong> Once logged in, visit the <a href=\"{}\">Administration page</a>, where you may <a href=\"{}\">customize and configure</a> all aspects of your website.</li>",
        args.url("/admin"),
        args.url("/admin/config")
    ));
    o.push_str(&format!(
        "<li><strong>Enable additional functionality</strong> Next, visit the <a href=\"{}\">Extend page</a> and install modules that suit your specific needs. You can find additional modules at the <a href=\"https://www.drupal.org/project/project_module\">Drupal.org modules page</a>.</li>",
        args.url("/admin/modules")
    ));
    o.push_str(&format!(
        "<li><strong>Customize your website design</strong> To change the \"look and feel\" of your website, visit the <a href=\"{}\">Appearance page</a>. You may choose from one of the included themes or download additional themes from the <a href=\"https://www.drupal.org/project/project_theme\">Drupal.org themes page</a>.</li>",
        args.url("/admin/appearance")
    ));
    if args.module_exists("node") {
        o.push_str(&format!(
            "<li><strong>Start posting content</strong> Finally, you may <a href=\"{}\">add new content</a> to your website.</li>",
            args.url("/node/add")
        ));
    }
    o.push_str("</ol>");
    o.push_str("<p>For more information, refer to the help listed on this page or to the <a href=\"https://www.drupal.org/documentation\">online documentation</a> and <a href=\"https://www.drupal.org/support\">support</a> pages at <a href=\"https://www.drupal.org\">drupal.org</a>.</p>");
    o
}

/// PHP's `HelpHooks::help()` text of `help.page.help`.
pub(crate) fn page(args: &HelpArgs<'_>) -> String {
    let help_home = args.url("/admin/help");
    let locale_help = if args.module_exists("locale") {
        args.url("/admin/help/locale")
    } else {
        "#".to_owned()
    };
    let blocks = if args.module_exists("block") {
        args.url("/admin/structure/block")
    } else {
        "#".to_owned()
    };
    let mut o = String::from("<h2>About</h2>");
    o.push_str(&format!(
        "<p>The Help module generates <a href=\"{help_home}\">Help topics and reference pages</a> to guide you through the use and configuration of modules, and provides a Help block with page-level help. The reference pages are a starting point for <a href=\"https://www.drupal.org/documentation\">Drupal.org online documentation</a> pages that contain more extensive and up-to-date information, are annotated with user-contributed comments, and serve as the definitive reference point for all Drupal documentation. For more information, see the <a href=\"https://www.drupal.org/documentation/modules/help/\">online documentation for the Help module</a>.</p>"
    ));
    o.push_str("<p>Help topics provided by modules and themes are also part of the Help module. For more information, see the <a href=\"https://www.drupal.org/docs/develop/managing-a-drupalorg-theme-module-or-distribution-project/documenting-your-project/help-topic-standards\">online documentation, Help Topic Standards</a>.</p>");
    o.push_str("<h2>Uses</h2>");
    o.push_str("<dl>");
    o.push_str("<dt>Providing a help reference</dt>");
    o.push_str(&format!(
        "<dd>The Help module displays explanations for using each module listed on the main <a href=\"{help_home}\">Help reference page</a>.</dd>"
    ));
    o.push_str("<dt>Providing page-specific help</dt>");
    o.push_str(&format!(
        "<dd>Page-specific help text provided by modules is displayed in the Help block. This block can be placed and configured on the <a href=\"{blocks}\">Block layout page</a>.</dd>"
    ));
    o.push_str("<dt>Viewing help topics</dt>");
    o.push_str(&format!(
        "<dd>The top-level help topics are listed on the main <a href=\"{help_home}\">Help page</a>. Links to other topics, including non-top-level help topics, can be found under the \"Related\" heading when viewing a topic page.</dd>"
    ));
    o.push_str("<dt>Providing help topics</dt>");
    o.push_str("<dd>Modules and themes can provide help topics as Twig-file-based plugins in a project sub-directory called <em>help_topics</em>; plugin meta-data is provided in YAML front matter within each Twig file. Plugin-based help topics provided by modules and themes will automatically be updated when a module or theme is updated. Use the plugins in <em>core/modules/help/help_topics</em> as a guide when writing and formatting a help topic plugin for your theme or module.</dd>");
    o.push_str("<dt>Translating help topics</dt>");
    o.push_str(&format!(
        "<dd>The title and body text of help topics provided by contributed modules and themes are translatable using the <a href=\"{locale_help}\">Interface Translation module</a>. Topics provided by custom modules and themes are also translatable if they have been viewed at least once in a non-English language, which triggers putting their translatable text into the translation database.</dd>"
    ));
    o.push_str("</dl>");
    o
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn front_matter_is_read() {
        let v = front_matter("---\nlabel: 'Managing blocks'\ntop_level: true\n---\n{% set x %}")
            .unwrap();
        assert_eq!(
            v.get("label").and_then(Value::as_str),
            Some("Managing blocks")
        );
    }
}
