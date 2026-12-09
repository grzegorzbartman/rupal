//! The `help.page.<module>` texts
//! (automated_cron, big_pipe, basic_auth, serialization, link) against
//! PHP's: `fixtures/help_texts.json` (rest off) and
//! `fixtures/help_texts_rest.json` (rest on), made by
//! `fixtures/help_texts.php` on a Drupal 12.0.0-rc1 scratch site.
//!
//! On the legacy path (no Rupal wording) each text equals PHP's byte for
//! byte; on Rupal's themes it equals PHP's wording rule: the
//! sentence or paragraph that sends the reader to the drupal.org
//! documentation is left out and "Drupal's" (the running software) reads
//! "Rupal's".

// Test helpers may unwrap and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use rupal_string_translation::TranslationManager;

fn fixture(name: &str) -> serde_json::Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// PHP's URL of an internal path on the scratch site (no language prefix).
fn url(path: &str) -> String {
    path.to_owned()
}

/// The five texts; `rest`: `moduleExists('rest')`, `rupal`: a page in a
/// Rupal theme.
fn texts(rest: bool, rupal: bool) -> Vec<(&'static str, String)> {
    vec![
        (
            "automated_cron",
            rupal_module_automated_cron::help::page(&url),
        ),
        ("big_pipe", rupal_module_big_pipe::help::page()),
        (
            "basic_auth",
            rupal_module_basic_auth::help::page(&url, rest),
        ),
        (
            "serialization",
            rupal_module_serialization::help::page(&url, rest, rupal),
        ),
        ("link", rupal_module_link::help::page(&url, true)),
    ]
}

/// PHP's text after the wording rule.
fn rupal_wording(php: &str) -> String {
    let docs = regex::Regex::new(
        r#"(<p>)?\s*For more information, see the <a href="https://www\.drupal\.org/[^"]*">online documentation for the [^<]*</a>\.(</p>)?"#,
    )
    .unwrap();
    docs.replace_all(php, |c: &regex::Captures<'_>| {
        // A paragraph of its own goes; a trailing sentence leaves its
        // paragraph's end tag.
        match (c.get(1), c.get(2)) {
            (Some(_), Some(_)) => String::new(),
            (_, Some(_)) => "</p>".to_owned(),
            _ => String::new(),
        }
    })
    .replace(
        "Drupal's standard cookie-based",
        "Rupal's standard cookie-based",
    )
}

#[test]
fn help_texts_equal_php() {
    let mut equal = 0;
    let mut total = 0;
    for (file, rest) in [("help_texts.json", false), ("help_texts_rest.json", true)] {
        let php = fixture(file);
        // The legacy path: PHP's text.
        for (module, text) in texts(rest, false) {
            total += 1;
            assert_eq!(text, php[module].as_str().unwrap(), "{module} ({file})");
            equal += 1;
        }
        // Rupal's themes: the request's manager with the wording on.
        let manager =
            Arc::new(TranslationManager::new("en", Vec::new(), false).with_rupal_wording(true));
        let _guard = rupal_string_translation::enter_thread(Some(manager));
        for (module, text) in texts(rest, true) {
            total += 1;
            let want = rupal_wording(php[module].as_str().unwrap());
            assert_eq!(text, want, "{module} ({file}, Rupal wording)");
            assert!(!text.contains("drupal.org"), "{module}");
            equal += 1;
        }
    }
    assert_eq!(equal, total);
    assert_eq!(total, 20);
}

/// `help.page.datetime` and `help.page.datetime_range` against PHP's: `fixtures/help_texts_datetime.json`
/// (`fixtures/help_texts_datetime.php`, field_ui enabled).
#[test]
fn datetime_help_texts_equal_php() {
    use rupal_module_system::datetime_help::{Module, page};
    let php = fixture("help_texts_datetime.json");
    let modules = [
        ("datetime", Module::Datetime),
        ("datetime_range", Module::DatetimeRange),
    ];
    let mut equal = 0;
    for (name, module) in modules {
        assert_eq!(
            page(module, &url, true),
            php[name].as_str().unwrap(),
            "{name}"
        );
        equal += 1;
    }
    let manager =
        Arc::new(TranslationManager::new("en", Vec::new(), false).with_rupal_wording(true));
    let _guard = rupal_string_translation::enter_thread(Some(manager));
    for (name, module) in modules {
        let text = page(module, &url, true);
        assert_eq!(
            text,
            rupal_wording(php[name].as_str().unwrap()),
            "{name} (Rupal wording)"
        );
        assert!(!text.contains("drupal.org"), "{name}");
        equal += 1;
    }
    assert_eq!(equal, 4);
}

/// The facts of the scratch site of `fixtures/help_texts_modules.sh`: every
/// module on, user 1 (`admin`) or the anonymous user (`anon`).
struct Env {
    admin: bool,
    rupal: bool,
}

impl rupal_page::help::HelpEnv for Env {
    fn url(&self, path: &str) -> String {
        path.to_owned()
    }
    fn module_exists(&self, _module: &str) -> bool {
        true
    }
    fn rupal_theme(&self) -> bool {
        self.rupal
    }
    fn has_permission(&self, _permission: &str) -> bool {
        self.admin
    }
}

/// The texts, keyed like the fixture.
fn module_texts(env: &Env) -> Vec<(&'static str, String)> {
    vec![
        (
            "ckeditor5 help.page.ckeditor5",
            rupal_module_ckeditor5::help::page(env),
        ),
        (
            "comment help.page.comment",
            rupal_module_comment::help::page(env),
        ),
        (
            "comment entity.comment_type.collection",
            rupal_module_comment::help::entity_comment_type_collection(),
        ),
        (
            "content_moderation help.page.content_moderation",
            rupal_module_content_moderation::help::page(env, true),
        ),
        (
            "content_translation help.page.content_translation",
            rupal_module_content_translation::help::page(env),
        ),
        (
            "content_translation language.content_settings_page",
            rupal_module_content_translation::help::language_content_settings_page(env, false),
        ),
        (
            "contextual help.page.contextual",
            rupal_module_contextual::help::page(env),
        ),
        (
            "editor help.page.editor",
            rupal_module_editor::help::page(env),
        ),
        ("file help.page.file", rupal_module_file::help::page(env)),
        (
            "jsonapi help.page.jsonapi",
            rupal_module_jsonapi::help::page(),
        ),
        (
            "layout_builder help.page.layout_builder",
            rupal_module_layout_builder::help::page(env),
        ),
        (
            "layout_discovery help.page.layout_discovery",
            rupal_module_layout_discovery::help::page(env),
        ),
        ("media help.page.media", rupal_module_media::help::page(env)),
        (
            "media_library help.page.media_library",
            rupal_module_media_library::help::page(env),
        ),
        (
            "menu_link_content help.page.menu_link_content",
            rupal_module_menu_link_content::help::page(env),
        ),
        (
            "migrate help.page.migrate",
            rupal_module_migrate::help::page(),
        ),
        (
            "responsive_image help.page.responsive_image",
            rupal_module_responsive_image::help::page(env),
        ),
        (
            "responsive_image entity.responsive_image_style.collection",
            rupal_module_responsive_image::help::entity_responsive_image_style_collection(),
        ),
        ("rest help.page.rest", rupal_module_rest::help::page(env)),
        ("views help.page.views", rupal_module_views::help::page(env)),
        (
            "views_ui help.page.views_ui",
            rupal_module_views_ui::help::page(env),
        ),
        (
            "workflows help.page.workflows",
            rupal_module_workflows::help::page(env),
        ),
        (
            "workspaces help.page.workspaces",
            rupal_module_workspaces::help::page(),
        ),
        (
            "workspaces_ui help.page.workspaces_ui",
            rupal_module_workspaces_ui::help::page(env),
        ),
    ]
}

/// The Rupal wording of the texts of PHP's
/// text after the rule of [`rupal_wording`] and the sentences of the
/// wording table that are not the standard documentation sentence.
fn rupal_wording_modules(php: &str) -> String {
    let mut s = rupal_wording(php);
    let drop = [
        // ckeditor5
        r#" For more information, see the <a href="https://www.drupal.org/docs/contributed-modules/ckeditor-5">online documentation for the CKEditor 5 module</a> and the <a href="https://ckeditor.com/ckeditor-5/">CKEditor 5 website</a>."#,
        r#"<dt>Developing CKEditor 5 plugins in Drupal</dt><dd>See the <a href="https://www.drupal.org/docs/contributed-modules/ckeditor-5/plugin-and-contrib-module-development">online documentation</a> for detailed information on developing CKEditor 5 plugins for use in Drupal.</dd>"#,
        // contextual
        " The icon typically looks like this: <img src=\"/core/misc/icons/bebebe/pencil.svg\" alt=\"contextual links button\" />\n",
        // jsonapi, rest
        r#" <a href="https://www.drupal.org/docs/8/modules/jsonapi/jsonapi-vs-cores-rest-module">Read the comparison of the RESTFul Web Services and JSON:API modules</a> to determine the best choice for your site."#,
        r#" See the <a href="https://www.drupal.org/docs/8/modules/jsonapi/translations">JSON:API multilingual support documentation</a> for more information on the current status of multilingual support."#,
        r#" See the <a href="https://www.drupal.org/docs/8/modules/jsonapi/revisions">JSON:API revision support documentation</a> for more information on the current status of revision support."#,
        // layout_builder
        r#" For more information, see the <a href="https://www.drupal.org/docs/8/core/modules/layout-builder/configuring-layout-builder-permissions">Configuring Layout Builder permissions</a> online documentation."#,
        // media_library
        r#" For more information about the media library and related functionality, see the <a href="https://www.drupal.org/docs/8/core/modules/media-library-module">online documentation for the Media Library module</a>."#,
        // menu_link_content
        r#" and the <a href="https://www.drupal.org/documentation/modules/menu_link">online documentation for the Custom Menu Links module</a>"#,
        // views
        r#"<dt>Expanding Views functionality</dt><dd>Contributed projects that support the Views module can be found in the <a href="https://www.drupal.org/documentation/modules/views/add-ons">online documentation for Views-related contributed modules</a>.</dd>"#,
    ];
    for d in drop {
        s = s.replace(d, "");
    }
    s.replace(
        r#"<a href="https://www.drupal.org/docs/8/modules/json-api">JSON:API</a> and <a href="https://www.drupal.org/docs/8/core/modules/rest">RESTful Web Services</a>"#,
        "JSON:API and RESTful Web Services",
    )
    .replace(
        r#"<a href="https://www.drupal.org/docs/8/core/modules/rest">RESTful Web Services</a> and <a href="https://www.drupal.org/docs/8/modules/json-api">JSON:API</a>"#,
        "RESTful Web Services and JSON:API",
    )
    .replace(
        r#"To enable support for other content entity types, you can use a <a href="https://www.drupal.org/documentation/modules/rest" target="blank">process based on configuration editing</a> or the contributed <a href="https://www.drupal.org/project/restui">REST UI module</a>."#,
        "To enable support for other content entity types, edit the configuration of their REST resources.",
    )
    .replace("expand on Drupal's", "expand on Rupal's")
    .replace("as well as the Drupal module.", "as well as the module.")
}

/// `hook_help()` of the 21 module crates against PHP's: `fixtures/help_texts_modules.json`
/// (`fixtures/help_texts_modules.sh` on a scratch site, as user 1 and as
/// the anonymous user).
#[test]
fn module_help_texts_equal_php() {
    let php = fixture("help_texts_modules.json");
    let mut equal = 0;
    for (who, admin) in [("admin", true), ("anon", false)] {
        let legacy = Env {
            admin,
            rupal: false,
        };
        for (key, text) in module_texts(&legacy) {
            assert_eq!(text, php[who][key].as_str().unwrap(), "{key} ({who})");
            equal += 1;
        }
        let manager =
            Arc::new(TranslationManager::new("en", Vec::new(), false).with_rupal_wording(true));
        let _guard = rupal_string_translation::enter_thread(Some(manager));
        let rupal = Env { admin, rupal: true };
        for (key, text) in module_texts(&rupal) {
            let want = rupal_wording_modules(php[who][key].as_str().unwrap());
            assert_eq!(text, want, "{key} ({who}, Rupal wording)");
            assert!(!text.contains("drupal.org"), "{key}");
            assert!(!text.contains("/core/"), "{key}");
            assert!(!text.contains("Drupal"), "{key}");
            equal += 1;
        }
    }
    assert_eq!(equal, 96);
}

/// The site of `fixtures/help_texts_core.json`: its module list, user 1.
struct CoreEnv {
    modules: Vec<String>,
    rupal: bool,
}

impl rupal_page::help::HelpEnv for CoreEnv {
    fn url(&self, path: &str) -> String {
        path.to_owned()
    }
    fn module_exists(&self, module: &str) -> bool {
        self.modules.iter().any(|m| m == module)
    }
    fn rupal_theme(&self) -> bool {
        self.rupal
    }
    fn has_permission(&self, _permission: &str) -> bool {
        true
    }
}

/// The texts, keyed like the fixture.
fn core_texts(env: &CoreEnv) -> Vec<(&'static str, String)> {
    use rupal_module_system::core_help::{self, Driver};
    let providers = core_help::field_providers(env);
    vec![
        ("breakpoint", core_help::breakpoint()),
        ("dynamic_page_cache", core_help::dynamic_page_cache()),
        ("field", core_help::field(env, &providers)),
        ("mysql", core_help::database(Driver::Mysql)),
        ("options", core_help::options(env)),
        ("page_cache", core_help::page_cache(env)),
        ("path", core_help::path(env)),
        ("pgsql", core_help::database(Driver::Pgsql)),
        ("sqlite", core_help::database(Driver::Sqlite)),
        ("text", core_help::text(env)),
    ]
}

/// The Rupal wording of the texts
fn rupal_wording_core(php: &str) -> String {
    let mut s = rupal_wording(php);
    let drop = [
        // path
        r#" To automate the aliasing of paths, you can install the contributed module <a href="https://www.drupal.org/project/pathauto">Pathauto</a>."#,
        // field
        r#" Additional fields, formatters, and widgets may be provided by contributed modules, which you can find in the <a href="https://www.drupal.org/project/project_module">contributed module section of Drupal.org</a>."#,
        r#" For more information, see <a href="https://drupal.org/documentation/modules/entityreference">the online documentation for the Entity Reference module</a>."#,
    ];
    for d in drop {
        s = s.replace(d, "");
    }
    s.replace("provided by Drupal core", "provided by Rupal core")
        .replace("Provided by Drupal core", "Provided by Rupal core")
        .replace(
            "connection between Drupal and",
            "connection between Rupal and",
        )
}

/// `hook_help()` of the core modules without a crate against PHP's: `fixtures/help_texts_core.json`
/// (`fixtures/help_texts_core.sh` on a `standard` scratch site).
#[test]
fn core_module_help_texts_equal_php() {
    let php = fixture("help_texts_core.json");
    let modules: Vec<String> = php["modules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m.as_str().unwrap().to_owned())
        .collect();
    let mut equal = 0;
    let legacy = CoreEnv {
        modules: modules.clone(),
        rupal: false,
    };
    for (key, text) in core_texts(&legacy) {
        assert_eq!(text, php["texts"][key].as_str().unwrap(), "{key}");
        equal += 1;
    }
    let manager =
        Arc::new(TranslationManager::new("en", Vec::new(), false).with_rupal_wording(true));
    let _guard = rupal_string_translation::enter_thread(Some(manager));
    let rupal = CoreEnv {
        modules,
        rupal: true,
    };
    for (key, text) in core_texts(&rupal) {
        let want = rupal_wording_core(php["texts"][key].as_str().unwrap());
        assert_eq!(text, want, "{key} (Rupal wording)");
        assert!(!text.contains("drupal.org"), "{key}");
        assert!(!text.contains("Drupal"), "{key}");
        equal += 1;
    }
    assert_eq!(equal, 20);
}

/// The texts, keyed like the fixture.
fn base_texts(env: &Env) -> Vec<(&'static str, String)> {
    let language_route = |route: &str| rupal_module_language::help::route(env, route).unwrap();
    vec![
        (
            "config help.page.config",
            rupal_module_system::core_help::config(env),
        ),
        (
            "field_ui help.page.field_ui",
            rupal_module_field_ui::help::page(env),
        ),
        (
            "filter help.page.filter",
            rupal_module_filter::help::page(env),
        ),
        ("image help.page.image", rupal_module_image::help::page(env)),
        (
            "language help.page.language",
            rupal_module_language::help::page(env),
        ),
        (
            "language language.negotiation_session",
            language_route("language.negotiation_session"),
        ),
        (
            "language language.negotiation_browser",
            language_route("language.negotiation_browser"),
        ),
        (
            "language language.negotiation_selected",
            language_route("language.negotiation_selected"),
        ),
        (
            "language language.content_settings_page",
            language_route("language.content_settings_page"),
        ),
        (
            "system help.page.system",
            rupal_module_system::help::page(env),
        ),
        (
            "taxonomy help.page.taxonomy",
            rupal_module_taxonomy::help::page(env),
        ),
        ("user help.page.user", rupal_module_user::help::page(env)),
    ]
}

/// The Rupal wording of the texts of PHP's
/// text after the rule of [`rupal_wording`], the sentences of the wording
/// table that are not the standard documentation sentence, and system's
/// security advisories (drupal.org's feed of Drupal releases).
fn rupal_wording_base(php: &str) -> String {
    let mut s = rupal_wording(php);
    let drop = [
        // field_ui
        r#" For more information about the Field UI, see the <a href="https://www.drupal.org/docs/8/core/modules/field-ui">online documentation for the Field UI module</a>."#,
        // system
        r#" Many additional modules contributed by members of the Drupal community are available for download from the <a href="https://www.drupal.org/project/project_module">Drupal.org module page</a>."#,
        r#" For more information, see the <a href="https://www.drupal.org/docs/administering-a-drupal-site/cron-automated-tasks/cron-automated-tasks-overview">online documentation for configuring cron jobs</a>."#,
    ];
    for d in drop {
        s = s.replace(d, "");
    }
    let advisories =
        regex::Regex::new(r#"<dt id="security-advisories">.*?</dt><dd>.*?</dd><dd>.*?</dd>"#)
            .unwrap();
    advisories
        .replace(&s, "")
        .replace(
            r#", and additional contributed themes are available at the <a href="https://www.drupal.org/project/project_theme">Drupal.org theme page</a>."#,
            ".",
        )
        .replace("Drupal core provides", "Rupal core provides")
        .replace("Drupal also allows", "Rupal also allows")
}

/// `hook_help()` of config, field_ui, filter, image, language, system,
/// taxonomy and user against PHP's:
/// `fixtures/help_texts_base.json` (`fixtures/help_texts_base.sh` on a
/// scratch site, as user 1 and as the anonymous user).
#[test]
fn base_module_help_texts_equal_php() {
    let php = fixture("help_texts_base.json");
    let mut equal = 0;
    for (who, admin) in [("admin", true), ("anon", false)] {
        let legacy = Env {
            admin,
            rupal: false,
        };
        for (key, text) in base_texts(&legacy) {
            assert_eq!(text, php[who][key].as_str().unwrap(), "{key} ({who})");
            equal += 1;
        }
        let manager =
            Arc::new(TranslationManager::new("en", Vec::new(), false).with_rupal_wording(true));
        let _guard = rupal_string_translation::enter_thread(Some(manager));
        let rupal = Env { admin, rupal: true };
        for (key, text) in base_texts(&rupal) {
            let want = rupal_wording_base(php[who][key].as_str().unwrap());
            assert_eq!(text, want, "{key} ({who}, Rupal wording)");
            assert!(!text.contains("drupal.org"), "{key}");
            assert!(!text.contains("Drupal"), "{key}");
            equal += 1;
        }
    }
    assert_eq!(equal, 48);
}
