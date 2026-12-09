// hook_theme() registration. Generated once from the PHP
// theme registry inputs by crates/rupal-theme/tests/fixtures/gen_hook_theme.py;
// edit it by hand from now on.

//! The theme registry data of the system module: `hook_theme()` and the
//! preprocess hooks it implements.

use rupal_php_compat::Value;
use rupal_theme::hook_theme::{ExtensionTheme, ThemeHookDef, empty};

rupal_theme::register_extension_theme!(module "system", registration);

/// What the system module adds to the theme registry.
pub fn registration() -> ExtensionTheme {
    ExtensionTheme {
        hooks: rupal_theme::hook_theme::core::common_elements()
            .into_iter()
            .chain(own_hooks())
            .collect(),
        preprocess: vec!["preprocess_block".into()],
        registry_alter: None,
    }
}

/// The hooks of `SystemThemeHooks::theme()` after the common elements.
pub fn own_hooks() -> Vec<ThemeHookDef> {
    vec![
        ThemeHookDef::new("block__system_branding_block")
            .render_element("elements")
            .base_hook("block"),
        ThemeHookDef::new("block__system_messages_block")
            .base_hook("block"),
        ThemeHookDef::new("block__system_menu_block")
            .render_element("elements")
            .base_hook("block"),
        ThemeHookDef::new("system_themes_page")
            .variables([
                ("theme_groups", empty()),
                ("theme_group_titles", empty()),
            ])
            .initial_preprocess("Drupal\\system\\Theme\\SystemAdminThemePreprocess:preprocessSystemThemesPage"),
        ThemeHookDef::new("system_config_form")
            .render_element("form"),
        ThemeHookDef::new("confirm_form")
            .render_element("form"),
        ThemeHookDef::new("system_modules_details")
            .render_element("form")
            .initial_preprocess("Drupal\\system\\Theme\\SystemAdminThemePreprocess:preprocessSystemModulesDetails"),
        ThemeHookDef::new("system_modules_uninstall")
            .render_element("form")
            .initial_preprocess("Drupal\\system\\Theme\\SystemAdminThemePreprocess:preprocessSystemModulesUninstall"),
        ThemeHookDef::new("status_report_page")
            .variables([
                ("counters", empty()),
                ("general_info", empty()),
                ("requirements", Value::Null),
            ]),
        ThemeHookDef::new("status_report")
            .variables([
                ("grouped_requirements", Value::Null),
                ("requirements", Value::Null),
            ]),
        ThemeHookDef::new("status_report_counter")
            .variables([
                ("amount", Value::Null),
                ("text", Value::Null),
                ("severity", Value::Null),
            ]),
        ThemeHookDef::new("status_report_general_info")
            .variables([
                ("drupal", empty()),
                ("cron", empty()),
                ("database_system", empty()),
                ("database_system_version", empty()),
                ("php", empty()),
                ("php_memory_limit", empty()),
                ("webserver", empty()),
            ]),
        ThemeHookDef::new("admin_page")
            .variables([
                ("blocks", Value::Null),
            ])
            .initial_preprocess("Drupal\\system\\Theme\\SystemAdminThemePreprocess:preprocessAdminPage"),
        ThemeHookDef::new("admin_block")
            .variables([
                ("block", Value::Null),
                ("attributes", empty()),
            ]),
        ThemeHookDef::new("admin_block_content")
            .variables([
                ("content", Value::Null),
            ])
            .initial_preprocess("Drupal\\system\\Theme\\SystemAdminThemePreprocess:preprocessAdminBlockContent"),
        ThemeHookDef::new("system_admin_index")
            .variables([
                ("menu_items", Value::Null),
            ])
            .initial_preprocess("Drupal\\system\\Theme\\SystemAdminThemePreprocess:preprocessSystemAdminIndex"),
        ThemeHookDef::new("entity_add_list")
            .variables([
                ("bundles", empty()),
                ("add_bundle_message", Value::Null),
            ])
            .template("entity-add-list")
            .initial_preprocess("Drupal\\system\\Hook\\SystemThemeHooks:preprocessEntityAddList"),
        ThemeHookDef::new("system_security_advisories_fetch_error_message")
            .variables([
                ("error_message", empty()),
            ])
            .initial_preprocess("Drupal\\system\\Theme\\SystemAdminThemePreprocess:preprocessSystemSecurityAdvisoriesFetchErrorMessage"),
        ThemeHookDef::new("entity_page_title")
            .variables([
                ("attributes", empty()),
                ("title", Value::Null),
                ("entity", Value::Null),
                ("view_mode", Value::Null),
            ]),
    ]
}
