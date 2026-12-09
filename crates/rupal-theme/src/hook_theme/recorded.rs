// hook_theme() registration. Generated once from the PHP
// theme registry inputs by crates/rupal-theme/tests/fixtures/gen_hook_theme.py;
// edit it by hand from now on.

//! Stand-ins: the theme registry data of modules that have no crate yet
//! and of the core themes. When a module gets a crate, move its part to
//! `modules/<name>/src/hook_theme.rs` (two registrations of one
//! extension fail the registry build).

#![allow(clippy::too_many_lines)]

use rupal_php_compat::Value;

use super::{ExtensionTheme, ThemeHookDef, empty};

crate::register_extension_theme!(module "announcements_feed", announcements_feed);
crate::register_extension_theme!(module "big_pipe", big_pipe);
crate::register_extension_theme!(module "ckeditor5", ckeditor5);
crate::register_extension_theme!(module "field_ui", field_ui);
crate::register_extension_theme!(module "file", file);
crate::register_extension_theme!(module "help", help);
crate::register_extension_theme!(module "menu_ui", menu_ui);
crate::register_extension_theme!(module "navigation", navigation);
crate::register_extension_theme!(module "taxonomy", taxonomy);
crate::register_extension_theme!(module "views_ui", views_ui);
crate::register_extension_theme!(module "views", views);
crate::register_extension_theme!(module "standard", standard);
crate::register_extension_theme!(module "contextual", contextual);
crate::register_extension_theme!(module "block_content", block_content);
crate::register_extension_theme!(module "layout_builder", layout_builder);
crate::register_extension_theme!(theme "default_admin", default_admin);
crate::register_extension_theme!(theme "stark", stark);

/// `hook_theme()` of the announcements_feed module.
pub fn announcements_feed_hooks() -> Vec<ThemeHookDef> {
    vec![
        ThemeHookDef::new("announcements_feed").variables([
            ("featured", Value::Null),
            ("standard", Value::Null),
            ("count", Value::Int(0)),
            ("feed_link", Value::str("")),
        ]),
        ThemeHookDef::new("announcements_feed_admin").variables([
            ("featured", Value::Null),
            ("standard", Value::Null),
            ("count", Value::Int(0)),
            ("feed_link", Value::str("")),
        ]),
    ]
}

/// The announcements_feed module (stand-in until the module has a crate).
pub fn announcements_feed() -> ExtensionTheme {
    ExtensionTheme {
        hooks: announcements_feed_hooks(),
        preprocess: vec![],
        registry_alter: None,
    }
}

/// `hook_theme()` of the big_pipe module.
pub fn big_pipe_hooks() -> Vec<ThemeHookDef> {
    vec![ThemeHookDef::new("big_pipe_interface_preview").variables([
        ("callback", Value::Null),
        ("arguments", Value::Null),
        ("preview", Value::Null),
    ])]
}

/// The big_pipe module (stand-in until the module has a crate).
pub fn big_pipe() -> ExtensionTheme {
    ExtensionTheme {
        hooks: big_pipe_hooks(),
        preprocess: vec![],
        registry_alter: None,
    }
}

/// `hook_theme()` of the ckeditor5 module.
pub fn ckeditor5_hooks() -> Vec<ThemeHookDef> {
    vec![ThemeHookDef::new("ckeditor5_settings_toolbar").render_element("form")]
}

/// The ckeditor5 module (stand-in until the module has a crate).
pub fn ckeditor5() -> ExtensionTheme {
    ExtensionTheme {
        hooks: ckeditor5_hooks(),
        preprocess: vec![],
        registry_alter: None,
    }
}

/// `hook_theme()` of the field_ui module.
pub fn field_ui_hooks() -> Vec<ThemeHookDef> {
    vec![
        ThemeHookDef::new("field_ui_table")
            .variables([
                ("header", Value::Null),
                ("rows", Value::Null),
                ("footer", Value::Null),
                ("attributes", empty()),
                ("caption", Value::Null),
                ("colgroups", empty()),
                ("sticky", Value::Bool(false)),
                ("responsive", Value::Bool(true)),
                ("empty", Value::str("")),
            ])
            .initial_preprocess("Drupal\\Core\\Theme\\ThemePreprocess:preprocessTable"),
        ThemeHookDef::new("form_element__new_storage_type")
            .base_hook("form_element")
            .render_element("element"),
    ]
}

/// The field_ui module (stand-in until the module has a crate).
pub fn field_ui() -> ExtensionTheme {
    ExtensionTheme {
        hooks: field_ui_hooks(),
        preprocess: vec!["preprocess_form_element__new_storage_type".into()],
        registry_alter: None,
    }
}

/// `hook_theme()` of the file module.
pub fn file_hooks() -> Vec<ThemeHookDef> {
    vec![
        ThemeHookDef::new("file_link")
            .variables([
                ("file", Value::Null),
                ("description", Value::Null),
                ("attributes", empty()),
                ("with_size", Value::Bool(true)),
            ])
            .initial_preprocess("Drupal\\file\\Hook\\FileThemeHooks:preprocessFileLink"),
        ThemeHookDef::new("file_managed_file")
            .render_element("element")
            .initial_preprocess("Drupal\\file\\Hook\\FileThemeHooks:preprocessManagedFile"),
        ThemeHookDef::new("file_audio")
            .variables([("files", empty()), ("attributes", Value::Null)]),
        ThemeHookDef::new("file_video")
            .variables([("files", empty()), ("attributes", Value::Null)]),
        ThemeHookDef::new("file_widget_multiple")
            .render_element("element")
            .initial_preprocess("Drupal\\file\\Hook\\FileThemeHooks:preprocessFileWidgetMultiple"),
        ThemeHookDef::new("file_upload_help")
            .variables([
                ("description", Value::Null),
                ("upload_validators", Value::Null),
                ("cardinality", Value::Null),
            ])
            .initial_preprocess("Drupal\\file\\Hook\\FileThemeHooks:preprocessFileUploadHelp"),
    ]
}

/// The file module (stand-in until the module has a crate).
pub fn file() -> ExtensionTheme {
    ExtensionTheme {
        hooks: file_hooks(),
        preprocess: vec![],
        registry_alter: None,
    }
}

/// `hook_theme()` of the help module.
pub fn help_hooks() -> Vec<ThemeHookDef> {
    vec![
        ThemeHookDef::new("help_section").variables([
            ("plugin_id", Value::Null),
            ("title", Value::Null),
            ("description", Value::Null),
            ("links", Value::Null),
            ("empty", Value::Null),
        ]),
        ThemeHookDef::new("help_topic").variables([("body", empty()), ("related", empty())]),
    ]
}

/// The help module (stand-in until the module has a crate).
pub fn help() -> ExtensionTheme {
    ExtensionTheme {
        hooks: help_hooks(),
        preprocess: vec!["preprocess_block".into()],
        registry_alter: None,
    }
}

/// `hook_theme()` of the menu_ui module.
pub fn menu_ui_hooks() -> Vec<ThemeHookDef> {
    vec![ThemeHookDef::new("menu_link_form").render_element("form")]
}

/// The menu_ui module (stand-in until the module has a crate).
pub fn menu_ui() -> ExtensionTheme {
    ExtensionTheme {
        hooks: menu_ui_hooks(),
        preprocess: vec!["preprocess_block".into()],
        registry_alter: None,
    }
}

/// `hook_theme()` of the navigation module.
pub fn navigation_hooks() -> Vec<ThemeHookDef> {
    vec![
        ThemeHookDef::new("top_bar")
            .render_element("element")
            .initial_preprocess("Drupal\\navigation\\Hook\\NavigationThemeHooks:preprocessTopBar"),
        ThemeHookDef::new("top_bar_page_actions").variables([
            ("page_actions", empty()),
            ("featured_page_actions", empty()),
        ]),
        ThemeHookDef::new("top_bar_page_action").variables([("link", empty())]),
        ThemeHookDef::new("block__navigation")
            .render_element("elements")
            .base_hook("block"),
        ThemeHookDef::new("navigation_menu")
            .base_hook("menu")
            .variables([
                ("menu_name", Value::Null),
                ("title", Value::Null),
                ("items", empty()),
                ("attributes", empty()),
            ]),
        ThemeHookDef::new("navigation_content_top").variables([("items", empty())]),
        ThemeHookDef::new("navigation__messages").variables([("message_list", Value::Null)]),
    ]
}

/// The navigation module (stand-in until the module has a crate).
pub fn navigation() -> ExtensionTheme {
    ExtensionTheme {
        hooks: navigation_hooks(),
        preprocess: vec![],
        registry_alter: None,
    }
}

/// `hook_theme()` of the taxonomy module.
pub fn taxonomy_hooks() -> Vec<ThemeHookDef> {
    vec![
        ThemeHookDef::new("taxonomy_term")
            .render_element("elements")
            .initial_preprocess(
                "Drupal\\taxonomy\\Hook\\TaxonomyThemeHooks:preprocessTaxonomyTerm",
            ),
    ]
}

/// The taxonomy module (stand-in until the module has a crate).
pub fn taxonomy() -> ExtensionTheme {
    ExtensionTheme {
        hooks: taxonomy_hooks(),
        preprocess: vec![],
        registry_alter: None,
    }
}

/// `hook_theme()` of the views_ui module.
pub fn views_ui_hooks() -> Vec<ThemeHookDef> {
    vec![
        ThemeHookDef::new("views_ui_display_tab_setting")
            .variables([
                ("description", Value::str("")),
                ("link", Value::str("")),
                ("settings_links", empty()),
                ("overridden", Value::Bool(false)),
                ("defaulted", Value::Bool(false)),
                ("description_separator", Value::Bool(true)),
                ("class", empty()),
            ])
            .initial_preprocess(
                "Drupal\\views_ui\\Hook\\ViewsUiThemeHooks:preprocessDisplayTabSetting",
            ),
        ThemeHookDef::new("views_ui_display_tab_bucket")
            .render_element("element")
            .initial_preprocess(
                "Drupal\\views_ui\\Hook\\ViewsUiThemeHooks:preprocessDisplayTabBucket",
            ),
        ThemeHookDef::new("views_ui_rearrange_filter_form")
            .render_element("form")
            .initial_preprocess(
                "Drupal\\views_ui\\Hook\\ViewsUiThemeHooks:preprocessRearrangeFilterForm",
            ),
        ThemeHookDef::new("views_ui_expose_filter_form").render_element("form"),
        ThemeHookDef::new("views_ui_view_info")
            .variables([("view", Value::Null), ("displays", Value::Null)]),
        ThemeHookDef::new("views_ui_views_listing_table")
            .variables([
                ("headers", Value::Null),
                ("rows", Value::Null),
                ("attributes", empty()),
            ])
            .initial_preprocess(
                "Drupal\\views_ui\\Hook\\ViewsUiThemeHooks:preprocessViewsListingTable",
            ),
        ThemeHookDef::new("views_ui_view_displays_list").variables([("displays", empty())]),
        ThemeHookDef::new("views_ui_build_group_filter_form")
            .render_element("form")
            .initial_preprocess(
                "Drupal\\views_ui\\Hook\\ViewsUiThemeHooks:preprocessBuildGroupFilterForm",
            ),
        ThemeHookDef::new("views_ui_style_plugin_table")
            .render_element("form")
            .initial_preprocess(
                "Drupal\\views_ui\\Hook\\ViewsUiThemeHooks:preprocessStylePluginTable",
            ),
        ThemeHookDef::new("views_ui_view_preview_section")
            .variables([
                ("view", Value::Null),
                ("section", Value::Null),
                ("content", Value::Null),
                ("links", Value::str("")),
            ])
            .initial_preprocess(
                "Drupal\\views_ui\\Hook\\ViewsUiThemeHooks:preprocessViewPreviewSection",
            ),
        ThemeHookDef::new("views_ui_container")
            .variables([("children", Value::Null), ("attributes", empty())]),
    ]
}

/// The views_ui module (stand-in until the module has a crate).
pub fn views_ui() -> ExtensionTheme {
    ExtensionTheme {
        hooks: views_ui_hooks(),
        preprocess: vec!["preprocess_views_view".into()],
        registry_alter: None,
    }
}

/// `hook_theme()` of the views module.
pub fn views_hooks() -> Vec<ThemeHookDef> {
    vec![
        ThemeHookDef::new("views_mini_pager")
            .variables([
                ("view", Value::Null),
                ("options", Value::Null),
                ("tags", empty()),
                ("quantity", Value::Int(9)),
                ("element", Value::Int(0)),
                ("pagination_heading_level", Value::str("h4")),
                ("parameters", empty()),
            ])
            .extension_folder("templates")
            .initial_preprocess("Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsMiniPager")
            .template("views-mini-pager"),
        ThemeHookDef::new("views_view_field")
            .variables([
                ("view", Value::Null),
                ("field", Value::Null),
                ("row", Value::Null),
            ])
            .initial_preprocess("Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewField"),
        ThemeHookDef::new("views_view_grouping")
            .variables([
                ("view", Value::Null),
                ("grouping", Value::Null),
                ("grouping_level", Value::Null),
                ("rows", Value::Null),
                ("title", Value::Null),
            ])
            .initial_preprocess("Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewGrouping"),
        ThemeHookDef::new("views_view")
            .variables([
                ("view_array", empty()),
                ("view", Value::Null),
                ("rows", empty()),
                ("header", empty()),
                ("footer", empty()),
                ("empty", empty()),
                ("exposed", empty()),
                ("more", empty()),
                ("feed_icons", empty()),
                ("pager", empty()),
                ("title", Value::str("")),
                ("attachment_before", empty()),
                ("attachment_after", empty()),
            ])
            .extension_folder("templates")
            .initial_preprocess("Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsView")
            .template("views-view"),
        ThemeHookDef::new("views_view_row_rss")
            .variables([
                ("view", Value::Null),
                ("options", Value::Null),
                ("row", Value::Null),
                ("field_alias", Value::Null),
            ])
            .extension_folder("templates")
            .initial_preprocess("Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewRowRss")
            .template("views-view-row-rss"),
        ThemeHookDef::new("views_view_fields")
            .variables([
                ("view", Value::Null),
                ("options", Value::Null),
                ("row", Value::Null),
                ("field_alias", Value::Null),
            ])
            .extension_folder("templates")
            .initial_preprocess("Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewFields")
            .template("views-view-fields"),
        ThemeHookDef::new("views_view_row_opml")
            .variables([
                ("view", Value::Null),
                ("options", Value::Null),
                ("row", Value::Null),
                ("field_alias", Value::Null),
            ])
            .extension_folder("templates")
            .initial_preprocess("Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewRowOpml")
            .template("views-view-row-opml"),
        ThemeHookDef::new("views_view_summary_unformatted")
            .variables([
                ("view", Value::Null),
                ("options", Value::Null),
                ("rows", Value::Null),
                ("title", Value::Null),
            ])
            .extension_folder("templates")
            .initial_preprocess(
                "Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewSummaryUnformatted",
            )
            .template("views-view-summary-unformatted"),
        ThemeHookDef::new("views_view_grid")
            .variables([
                ("view", Value::Null),
                ("options", Value::Null),
                ("rows", Value::Null),
                ("title", Value::Null),
            ])
            .extension_folder("templates")
            .initial_preprocess("Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewGrid")
            .template("views-view-grid"),
        ThemeHookDef::new("views_view_grid_responsive")
            .variables([
                ("view", Value::Null),
                ("options", Value::Null),
                ("rows", Value::Null),
                ("title", Value::Null),
            ])
            .extension_folder("templates")
            .initial_preprocess(
                "Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewGridResponsive",
            )
            .template("views-view-grid-responsive"),
        ThemeHookDef::new("views_view_rss")
            .variables([
                ("view", Value::Null),
                ("options", Value::Null),
                ("rows", Value::Null),
                ("title", Value::Null),
            ])
            .extension_folder("templates")
            .initial_preprocess("Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewRss")
            .template("views-view-rss"),
        ThemeHookDef::new("views_view_unformatted")
            .variables([
                ("view", Value::Null),
                ("options", Value::Null),
                ("rows", Value::Null),
                ("title", Value::Null),
            ])
            .extension_folder("templates")
            .initial_preprocess(
                "Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewUnformatted",
            )
            .template("views-view-unformatted"),
        ThemeHookDef::new("views_view_list")
            .variables([
                ("view", Value::Null),
                ("options", Value::Null),
                ("rows", Value::Null),
                ("title", Value::Null),
            ])
            .extension_folder("templates")
            .initial_preprocess("Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewList")
            .template("views-view-list"),
        ThemeHookDef::new("views_view_table")
            .variables([
                ("view", Value::Null),
                ("options", Value::Null),
                ("rows", Value::Null),
                ("title", Value::Null),
            ])
            .extension_folder("templates")
            .initial_preprocess("Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewTable")
            .template("views-view-table"),
        ThemeHookDef::new("views_view_opml")
            .variables([
                ("view", Value::Null),
                ("options", Value::Null),
                ("rows", Value::Null),
                ("title", Value::Null),
            ])
            .extension_folder("templates")
            .initial_preprocess("Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewOpml")
            .template("views-view-opml"),
        ThemeHookDef::new("views_view_summary")
            .variables([
                ("view", Value::Null),
                ("options", Value::Null),
                ("rows", Value::Null),
                ("title", Value::Null),
            ])
            .extension_folder("templates")
            .initial_preprocess("Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsViewSummary")
            .template("views-view-summary"),
        ThemeHookDef::new("views_form_views_form").render_element("form"),
        ThemeHookDef::new("views_exposed_form")
            .render_element("form")
            .initial_preprocess("Drupal\\views\\Hook\\ViewsThemeHooks:preprocessViewsExposedForm"),
    ]
}

/// The views module (stand-in until the module has a crate).
pub fn views() -> ExtensionTheme {
    ExtensionTheme {
        hooks: views_hooks(),
        preprocess: vec![],
        registry_alter: None,
    }
}

/// `hook_theme()` of the standard module.
pub fn standard_hooks() -> Vec<ThemeHookDef> {
    vec![ThemeHookDef::new("standard_welcome_page").variables([("attributes", empty())])]
}

/// The standard module (stand-in until the module has a crate).
pub fn standard() -> ExtensionTheme {
    ExtensionTheme {
        hooks: standard_hooks(),
        preprocess: vec![],
        registry_alter: None,
    }
}

/// `hook_theme()` of the contextual module.
pub fn contextual_hooks() -> Vec<ThemeHookDef> {
    Vec::new()
}

/// The contextual module (stand-in until the module has a crate).
pub fn contextual() -> ExtensionTheme {
    ExtensionTheme {
        hooks: contextual_hooks(),
        preprocess: vec!["preprocess".into()],
        registry_alter: None,
    }
}

/// `hook_theme()` of the block_content module.
pub fn block_content_hooks() -> Vec<ThemeHookDef> {
    Vec::new()
}

/// The block_content module (stand-in until the module has a crate).
pub fn block_content() -> ExtensionTheme {
    ExtensionTheme {
        hooks: block_content_hooks(),
        preprocess: vec!["preprocess_entity_add_list".into()],
        registry_alter: None,
    }
}

/// `hook_theme()` of the layout_builder module.
pub fn layout_builder_hooks() -> Vec<ThemeHookDef> {
    Vec::new()
}

/// The layout_builder module (stand-in until the module has a crate).
pub fn layout_builder() -> ExtensionTheme {
    ExtensionTheme {
        hooks: layout_builder_hooks(),
        preprocess: vec![],
        registry_alter: Some(crate::registry::core_alters::layout_builder),
    }
}

/// `hook_theme()` of the default_admin theme.
pub fn default_admin_hooks() -> Vec<ThemeHookDef> {
    Vec::new()
}

/// The default_admin theme.
pub fn default_admin() -> ExtensionTheme {
    ExtensionTheme {
        hooks: default_admin_hooks(),
        preprocess: vec![
            "preprocess_admin_block".into(),
            "preprocess_admin_block_content".into(),
            "preprocess_block".into(),
            "preprocess_block_content_add_list".into(),
            "preprocess_breadcrumb".into(),
            "preprocess_datetime_wrapper".into(),
            "preprocess_details".into(),
            "preprocess_entity_add_list".into(),
            "preprocess_field_multiple_value_form".into(),
            "preprocess_fieldset".into(),
            "preprocess_fieldset__media_library_widget".into(),
            "preprocess_container__media_library_widget_selection".into(),
            "preprocess_file_managed_file".into(),
            "preprocess_file_widget_multiple".into(),
            "preprocess_filter_tips".into(),
            "preprocess_form_element".into(),
            "preprocess_form_element__password".into(),
            "preprocess_form_element__password_confirm".into(),
            "preprocess_html".into(),
            "preprocess_image_widget".into(),
            "preprocess_input".into(),
            "preprocess_install_page".into(),
            "preprocess_item_list__media_library_add_form_media_list".into(),
            "preprocess_links".into(),
            "preprocess_links__action_links".into(),
            "preprocess_links__dropbutton".into(),
            "preprocess_links__media_library_menu".into(),
            "preprocess_maintenance_page".into(),
            "preprocess_media_library_item__small".into(),
            "preprocess_media_library_item__widget".into(),
            "preprocess_menu_local_action".into(),
            "preprocess_menu_local_task".into(),
            "preprocess_menu_local_task__views_ui".into(),
            "preprocess_menu_local_tasks".into(),
            "preprocess_navigation".into(),
            "preprocess_node_add_list".into(),
            "preprocess_page".into(),
            "preprocess_page__node__revisions".into(),
            "preprocess_page_title".into(),
            "preprocess_select".into(),
            "preprocess_status_messages".into(),
            "preprocess_system_themes_page".into(),
            "preprocess_field_ui_table".into(),
            "preprocess_table".into(),
            "preprocess_text_format_wrapper".into(),
            "preprocess_toolbar_user_picture".into(),
            "preprocess_top_bar".into(),
            "preprocess_views_exposed_form".into(),
            "preprocess_views_ui_display_tab_bucket".into(),
            "preprocess_views_ui_rearrange_filter_form".into(),
            "preprocess_views_view_field__status".into(),
            "preprocess_views_view_fields__media_library".into(),
            "preprocess_views_view_table".into(),
        ],
        registry_alter: Some(crate::registry::core_alters::default_admin),
    }
}

/// `hook_theme()` of the stark theme.
pub fn stark_hooks() -> Vec<ThemeHookDef> {
    Vec::new()
}

/// The stark theme.
pub fn stark() -> ExtensionTheme {
    ExtensionTheme {
        hooks: stark_hooks(),
        preprocess: vec![],
        registry_alter: None,
    }
}
