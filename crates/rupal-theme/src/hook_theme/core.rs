// hook_theme() registration. Generated once from the PHP
// theme registry inputs by crates/rupal-theme/tests/fixtures/gen_hook_theme.py;
// edit it by hand from now on.

//! `ThemeCommonElements::commonElements()`: the theme hooks of
//! `core/lib/Drupal/Core/Theme` (system's `hook_theme()` returns them first).

use rupal_php_compat::Value;

use super::{ThemeHookDef, empty, list, map};

/// `ThemeCommonElements::commonElements()`.
pub fn common_elements() -> Vec<ThemeHookDef> {
    vec![
        ThemeHookDef::new("html")
            .render_element("html")
            .initial_preprocess("Drupal\\Core\\Theme\\ThemePreprocess:preprocessHtml"),
        ThemeHookDef::new("page")
            .render_element("page")
            .initial_preprocess("Drupal\\Core\\Theme\\ThemePreprocess:preprocessPage"),
        ThemeHookDef::new("page_title").variables([("title", Value::Null)]),
        ThemeHookDef::new("region")
            .render_element("elements")
            .initial_preprocess("Drupal\\Core\\Theme\\ThemePreprocess:preprocessRegion"),
        ThemeHookDef::new("time")
            .variables([
                ("timestamp", Value::Null),
                ("text", Value::Null),
                ("attributes", empty()),
            ])
            .initial_preprocess("Drupal\\Core\\Datetime\\DatePreprocess:preprocessTime"),
        ThemeHookDef::new("datetime_form")
            .render_element("element")
            .initial_preprocess("Drupal\\Core\\Datetime\\DatePreprocess:preprocessDatetimeForm"),
        ThemeHookDef::new("datetime_wrapper")
            .render_element("element")
            .initial_preprocess("Drupal\\Core\\Datetime\\DatePreprocess:preprocessDatetimeWrapper"),
        ThemeHookDef::new("status_messages")
            .variables([("status_headings", empty()), ("message_list", Value::Null)]),
        ThemeHookDef::new("links")
            .variables([
                ("links", empty()),
                ("attributes", map([("class", list([Value::str("links")]))])),
                ("heading", empty()),
                ("set_active_class", Value::Bool(false)),
            ])
            .initial_preprocess("Drupal\\Core\\Theme\\ThemePreprocess:preprocessLinks"),
        ThemeHookDef::new("dropbutton_wrapper").variables([("children", Value::Null)]),
        ThemeHookDef::new("image")
            .variables([
                ("uri", Value::Null),
                ("width", Value::Null),
                ("height", Value::Null),
                ("alt", Value::str("")),
                ("title", Value::Null),
                ("attributes", empty()),
                ("sizes", Value::Null),
                ("srcset", empty()),
                ("style_name", Value::Null),
            ])
            .initial_preprocess("Drupal\\Core\\Theme\\ImagePreprocess:preprocessImage"),
        ThemeHookDef::new("breadcrumb")
            .variables([("links", empty())])
            .initial_preprocess(
                "Drupal\\Core\\Breadcrumb\\BreadcrumbPreprocess:preprocessBreadcrumb",
            ),
        ThemeHookDef::new("table")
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
        ThemeHookDef::new("tablesort_indicator")
            .variables([("style", Value::Null)])
            .initial_preprocess(
                "Drupal\\Core\\Theme\\ThemePreprocess:preprocessTablesortIndicator",
            ),
        ThemeHookDef::new("mark").variables([("status", Value::Int(1))]),
        ThemeHookDef::new("item_list")
            .variables([
                ("items", empty()),
                ("title", Value::str("")),
                ("list_type", Value::str("ul")),
                ("wrapper_attributes", empty()),
                ("attributes", empty()),
                ("empty", Value::Null),
                ("context", empty()),
            ])
            .initial_preprocess("Drupal\\Core\\Theme\\ThemePreprocess:preprocessItemList"),
        ThemeHookDef::new("feed_icon").variables([
            ("url", Value::Null),
            ("title", Value::Null),
            ("attributes", empty()),
        ]),
        ThemeHookDef::new("progress_bar").variables([
            ("label", Value::Null),
            ("percent", Value::Null),
            ("message", Value::Null),
        ]),
        ThemeHookDef::new("indentation").variables([("size", Value::Int(1))]),
        ThemeHookDef::new("maintenance_page")
            .render_element("page")
            .initial_preprocess("Drupal\\Core\\Theme\\ThemePreprocess:preprocessMaintenancePage"),
        ThemeHookDef::new("install_page")
            .render_element("page")
            .initial_preprocess("Drupal\\Core\\Theme\\ThemePreprocess:preprocessInstallPage"),
        ThemeHookDef::new("maintenance_task_list")
            .variables([
                ("items", Value::Null),
                ("active", Value::Null),
                ("variant", Value::Null),
            ])
            .initial_preprocess(
                "Drupal\\Core\\Theme\\ThemePreprocess:preprocessMaintenanceTaskList",
            ),
        ThemeHookDef::new("pager")
            .render_element("pager")
            .initial_preprocess("Drupal\\Core\\Pager\\PagerPreprocess:preprocessPager"),
        ThemeHookDef::new("menu").variables([
            ("menu_name", Value::Null),
            ("items", empty()),
            ("attributes", empty()),
        ]),
        ThemeHookDef::new("menu_local_task")
            .render_element("element")
            .initial_preprocess("Drupal\\Core\\Menu\\MenuPreprocess:preprocessMenuLocalTask"),
        ThemeHookDef::new("menu_local_action")
            .render_element("element")
            .initial_preprocess("Drupal\\Core\\Menu\\MenuPreprocess:preprocessMenuLocalAction"),
        ThemeHookDef::new("menu_local_tasks")
            .variables([("primary", empty()), ("secondary", empty())]),
        ThemeHookDef::new("input")
            .render_element("element")
            .initial_preprocess("Drupal\\Core\\Form\\FormPreprocess:preprocessInput"),
        ThemeHookDef::new("select")
            .render_element("element")
            .initial_preprocess("Drupal\\Core\\Form\\FormPreprocess:preprocessSelect"),
        ThemeHookDef::new("fieldset")
            .render_element("element")
            .initial_preprocess("Drupal\\Core\\Form\\FormPreprocess:preprocessFieldset"),
        ThemeHookDef::new("details")
            .render_element("element")
            .initial_preprocess("Drupal\\Core\\Form\\FormPreprocess:preprocessDetails"),
        ThemeHookDef::new("radios")
            .render_element("element")
            .initial_preprocess("Drupal\\Core\\Form\\FormPreprocess:preprocessRadios"),
        ThemeHookDef::new("checkboxes")
            .render_element("element")
            .initial_preprocess("Drupal\\Core\\Form\\FormPreprocess:preprocessCheckboxes"),
        ThemeHookDef::new("form")
            .render_element("element")
            .initial_preprocess("Drupal\\Core\\Form\\FormPreprocess:preprocessForm"),
        ThemeHookDef::new("textarea")
            .render_element("element")
            .initial_preprocess("Drupal\\Core\\Form\\FormPreprocess:preprocessTextArea"),
        ThemeHookDef::new("form_element")
            .render_element("element")
            .initial_preprocess("Drupal\\Core\\Form\\FormPreprocess:preprocessFormElement"),
        ThemeHookDef::new("form_element_label")
            .render_element("element")
            .initial_preprocess("Drupal\\Core\\Form\\FormPreprocess:preprocessFormElementLabel"),
        ThemeHookDef::new("vertical_tabs")
            .render_element("element")
            .initial_preprocess("Drupal\\Core\\Form\\FormPreprocess:preprocessVerticalTabs"),
        ThemeHookDef::new("container")
            .render_element("element")
            .initial_preprocess("Drupal\\Core\\Theme\\ThemePreprocess:preprocessContainer"),
        ThemeHookDef::new("field")
            .render_element("element")
            .initial_preprocess("Drupal\\Core\\Field\\FieldPreprocess:preprocessField"),
        ThemeHookDef::new("field_multiple_value_form")
            .render_element("element")
            .initial_preprocess(
                "Drupal\\Core\\Field\\FieldPreprocess:preprocessFieldMultipleValueForm",
            ),
        ThemeHookDef::new("off_canvas_page_wrapper").variables([("children", Value::Null)]),
        ThemeHookDef::new("status_report_grouped").variables([
            ("grouped_requirements", Value::Null),
            ("requirements", Value::Null),
        ]),
    ]
}
