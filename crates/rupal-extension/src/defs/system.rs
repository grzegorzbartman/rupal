//! `system` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/system`.

use crate::Val::{Bool, Int, List, Map, Null, Str};
use crate::{
    Definition, Extension, ExtensionKind, ExtensionPath, HelpHook, Permission, Route, RouteSource,
};

pub(crate) const EXTENSION: Extension = Extension::new(
    "system",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/system"),
    INFO,
)
.with_routes(ROUTES)
.with_route_callbacks(&[
    r"\Drupal\system\Routing\AssetRoutes::routes",
    r"\Drupal\system\Routing\MenuLinksetRoutes::routes",
])
.with_permissions(PERMISSIONS)
.with_menu_links(MENU_LINKS)
.with_local_tasks(LOCAL_TASKS)
.with_local_actions(LOCAL_ACTIONS)
.with_help(HelpHook::Class("SystemHooks"));

const INFO: crate::Pairs = &[
    ("name", Str("System")),
    ("type", Str("module")),
    (
        "description",
        Str("Provides user interfaces for core systems."),
    ),
    ("package", Str("Core")),
    ("version", Str("VERSION")),
    ("required", Bool(true)),
    ("configure", Str("system.admin_config_system")),
];

const ROUTES: &[Route] = &[
    Route {
        name: "system.cron",
        path: "/cron/{key}",
        defaults: &[("_controller", Str(r"\Drupal\system\CronController::run"))],
        requirements: &[("_access_system_cron", "TRUE")],
        options: &[("no_cache", Bool(true))],
        ..Route::DEFAULT
    },
    Route {
        name: "system.cron_settings",
        path: "/admin/config/system/cron",
        defaults: &[
            ("_form", Str(r"\Drupal\system\Form\CronForm")),
            ("_title", Str("Cron")),
        ],
        requirements: &[("_permission", "administer site configuration")],
        ..Route::DEFAULT
    },
    Route {
        name: "system.logging_settings",
        path: "/admin/config/development/logging",
        defaults: &[
            ("_form", Str(r"\Drupal\system\Form\LoggingForm")),
            ("_title", Str("Logging and errors")),
        ],
        requirements: &[("_permission", "administer site configuration")],
        ..Route::DEFAULT
    },
    Route {
        name: "system.development_settings",
        path: "/admin/config/development/settings",
        defaults: &[
            ("_form", Str(r"\Drupal\system\Form\DevelopmentSettingsForm")),
            ("_title", Str("Development settings")),
        ],
        requirements: &[("_permission", "administer site configuration")],
        ..Route::DEFAULT
    },
    Route {
        name: "system.file_system_settings",
        path: "/admin/config/media/file-system",
        defaults: &[
            ("_form", Str(r"\Drupal\system\Form\FileSystemForm")),
            ("_title", Str("File system")),
        ],
        requirements: &[("_permission", "administer site configuration")],
        ..Route::DEFAULT
    },
    Route {
        name: "system.regional_settings",
        path: "/admin/config/regional/settings",
        defaults: &[
            ("_form", Str(r"\Drupal\system\Form\RegionalForm")),
            ("_title", Str("Regional settings")),
        ],
        requirements: &[("_permission", "administer site configuration")],
        ..Route::DEFAULT
    },
    Route {
        name: "system.image_toolkit_settings",
        path: "/admin/config/media/image-toolkit",
        defaults: &[
            ("_form", Str(r"\Drupal\system\Form\ImageToolkitForm")),
            ("_title", Str("Image toolkit")),
        ],
        requirements: &[("_permission", "administer site configuration")],
        ..Route::DEFAULT
    },
    Route {
        name: "system.site_maintenance_mode",
        path: "/admin/config/development/maintenance",
        defaults: &[
            ("_form", Str(r"\Drupal\system\Form\SiteMaintenanceModeForm")),
            ("_title", Str("Maintenance mode")),
        ],
        requirements: &[(
            "_permission",
            "administer site configuration+administer software updates",
        )],
        ..Route::DEFAULT
    },
    Route {
        name: "system.run_cron",
        path: "/admin/reports/status/run-cron",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\system\CronController::runManually"),
        )],
        requirements: &[
            ("_permission", "administer site configuration"),
            ("_csrf_token", "TRUE"),
        ],
        options: &[("no_cache", Bool(true))],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.date_format.collection",
        path: "/admin/config/regional/date-time",
        defaults: &[
            ("_entity_list", Str("date_format")),
            ("_title", Str("Date and time formats")),
        ],
        requirements: &[("_permission", "administer site configuration")],
        ..Route::DEFAULT
    },
    Route {
        name: "system.date_format_add",
        path: "/admin/config/regional/date-time/formats/add",
        defaults: &[
            ("_entity_form", Str("date_format.add")),
            ("_title", Str("Add date format")),
        ],
        requirements: &[("_permission", "administer site configuration")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.date_format.edit_form",
        path: "/admin/config/regional/date-time/formats/manage/{date_format}",
        defaults: &[
            ("_entity_form", Str("date_format.edit")),
            ("_title", Str("Edit date format")),
        ],
        requirements: &[("_entity_access", "date_format.update")],
        ..Route::DEFAULT
    },
    Route {
        name: "entity.date_format.delete_form",
        path: "/admin/config/regional/date-time/formats/manage/{date_format}/delete",
        defaults: &[
            ("_entity_form", Str("date_format.delete")),
            ("_title", Str("Delete date format")),
        ],
        requirements: &[("_entity_access", "date_format.delete")],
        ..Route::DEFAULT
    },
    Route {
        name: "system.modules_list",
        path: "/admin/modules",
        defaults: &[
            ("_title", Str("Extend")),
            ("_title_context", Str("With components")),
            ("_form", Str(r"\Drupal\system\Form\ModulesListForm")),
        ],
        requirements: &[("_permission", "administer modules")],
        ..Route::DEFAULT
    },
    Route {
        name: "system.modules_list_confirm",
        path: "/admin/modules/list/confirm",
        defaults: &[
            ("_form", Str(r"\Drupal\system\Form\ModulesListConfirmForm")),
            ("_title", Str("Some required modules must be installed")),
        ],
        requirements: &[("_permission", "administer modules")],
        ..Route::DEFAULT
    },
    Route {
        name: "system.modules_list_non_stable_confirm",
        path: "/admin/modules/list/confirm-non-stable",
        defaults: &[
            (
                "_form",
                Str(r"\Drupal\system\Form\ModulesListNonStableConfirmForm"),
            ),
            ("_title", Str("Non-stable modules")),
        ],
        requirements: &[("_permission", "administer modules")],
        ..Route::DEFAULT
    },
    Route {
        name: "system.theme_uninstall",
        path: "/admin/appearance/uninstall",
        defaults: &[
            (
                "_form",
                Str(r"\Drupal\system\Form\ThemeUninstallConfirmForm"),
            ),
            ("_title", Str("Uninstall theme")),
        ],
        requirements: &[("_permission", "administer themes")],
        ..Route::DEFAULT
    },
    Route {
        name: "system.files",
        path: "/system/files/{scheme}",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\system\FileDownloadController::download"),
            ),
            ("scheme", Str("private")),
        ],
        requirements: &[("_access", "TRUE"), ("scheme", "^(?!(module|theme)).*")],
        ..Route::DEFAULT
    },
    Route {
        name: "system.private_file_download",
        path: "/system/files/{filepath}",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\system\FileDownloadController::download"),
        )],
        requirements: &[("filepath", ".+"), ("_access", "TRUE")],
        ..Route::DEFAULT
    },
    Route {
        name: "system.temporary",
        path: "/system/temporary",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\system\FileDownloadController::download"),
            ),
            ("scheme", Str("temporary")),
        ],
        requirements: &[("_access", "TRUE")],
        ..Route::DEFAULT
    },
    Route {
        name: "system.theme_settings",
        path: "/admin/appearance/settings",
        defaults: &[
            ("_form", Str(r"\Drupal\system\Form\ThemeSettingsForm")),
            ("_title", Str("Appearance settings")),
        ],
        requirements: &[("_permission", "administer themes")],
        ..Route::DEFAULT
    },
    Route {
        name: "system.theme_settings_theme",
        path: "/admin/appearance/settings/{theme}",
        defaults: &[
            ("_form", Str(r"\Drupal\system\Form\ThemeSettingsForm")),
            ("_title_callback", Str("theme_handler:getName")),
        ],
        requirements: &[("_permission", "administer themes")],
        ..Route::DEFAULT
    },
    Route {
        name: "<front>",
        path: "/",
        defaults: &[("_title", Str("Home"))],
        requirements: &[("_access", "TRUE")],
        ..Route::DEFAULT
    },
    Route {
        name: "<none>",
        path: "",
        requirements: &[("_access", "TRUE")],
        options: &[("_no_path", Bool(true))],
        ..Route::DEFAULT
    },
    Route {
        name: "<nolink>",
        path: "",
        requirements: &[("_access", "TRUE")],
        options: &[("_no_path", Bool(true))],
        ..Route::DEFAULT
    },
    Route {
        name: "<button>",
        path: "",
        requirements: &[("_access", "TRUE")],
        options: &[("_no_path", Bool(true))],
        ..Route::DEFAULT
    },
    Route {
        name: "<current>",
        path: "<current>",
        ..Route::DEFAULT
    },
    Route {
        name: "system.modules_uninstall",
        path: "/admin/modules/uninstall",
        defaults: &[
            ("_form", Str(r"\Drupal\system\Form\ModulesUninstallForm")),
            ("_title", Str("Uninstall")),
        ],
        requirements: &[("_permission", "administer modules")],
        ..Route::DEFAULT
    },
    Route {
        name: "system.modules_uninstall_confirm",
        path: "/admin/modules/uninstall/confirm",
        defaults: &[
            (
                "_form",
                Str(r"\Drupal\system\Form\ModulesUninstallConfirmForm"),
            ),
            ("_title", Str("Confirm uninstall")),
        ],
        requirements: &[("_permission", "administer modules")],
        ..Route::DEFAULT
    },
    Route {
        name: "system.prepare_modules_entity_uninstall",
        path: "/admin/modules/uninstall/entity/{entity_type_id}",
        defaults: &[
            (
                "_form",
                Str(r"\Drupal\system\Form\PrepareModulesEntityUninstallForm"),
            ),
            (
                "_title_callback",
                Str(r"\Drupal\system\Form\PrepareModulesEntityUninstallForm::formTitle"),
            ),
        ],
        requirements: &[
            ("_permission", "administer modules"),
            (
                "_custom_access",
                r"\Drupal\system\Form\PrepareModulesEntityUninstallForm::checkAccess",
            ),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "system.timezone",
        path: "/system/timezone/{abbreviation}/{offset}/{is_daylight_saving_time}",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\system\Controller\TimezoneController::getTimezone"),
            ),
            ("abbreviation", Str("")),
            ("offset", Int(-1)),
            ("is_daylight_saving_time", Null),
        ],
        requirements: &[
            ("_access", "TRUE"),
            ("abbreviation", "0|([A-Z]{3,5})"),
            ("offset", r"\-?\d+"),
            ("is_daylight_saving_time", r"\-1|0|1"),
        ],
        ..Route::DEFAULT
    },
    Route {
        name: "system.batch_page.html",
        path: "/batch",
        defaults: &[
            (
                "_controller",
                Str(r"\Drupal\system\Controller\BatchController::batchPage"),
            ),
            (
                "_title_callback",
                Str(r"\Drupal\system\Controller\BatchController::batchPageTitle"),
            ),
        ],
        requirements: &[("_access", "TRUE"), ("_format", "html")],
        options: &[("_admin_route", Bool(true))],
        ..Route::DEFAULT
    },
    Route {
        name: "system.batch_page.json",
        path: "/batch",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\system\Controller\BatchController::batchPage"),
        )],
        requirements: &[("_access", "TRUE"), ("_format", "json")],
        options: &[("_admin_route", Bool(true))],
        ..Route::DEFAULT
    },
    Route {
        name: "system.db_update",
        path: "/update.php/{op}",
        defaults: &[("op", Str("info"))],
        requirements: &[("_access_system_update", "TRUE")],
        options: &[(
            "default_url_options",
            Map(&[("path_processing", Bool(false))]),
        )],
        ..Route::DEFAULT
    },
    Route {
        name: "system.entity_autocomplete",
        path: "/entity_reference_autocomplete/{target_type}/{selection_handler}/{selection_settings_key}",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\system\Controller\EntityAutocompleteController::handleAutocomplete"),
        )],
        requirements: &[("_access", "TRUE")],
        ..Route::DEFAULT
    },
    Route {
        name: "system.csrftoken",
        path: "/session/token",
        defaults: &[(
            "_controller",
            Str(r"\Drupal\system\Controller\CsrfTokenController::csrfToken"),
        )],
        requirements: &[("_access", "TRUE")],
        ..Route::DEFAULT
    },
    Route {
        name: "system.linkset_settings",
        path: "/admin/config/services/linkset",
        defaults: &[
            ("_title", Str("Menu Linkset Settings")),
            ("_form", Str(r"Drupal\system\Form\MenuLinksetSettingsForm")),
        ],
        requirements: &[("_permission", "administer site configuration")],
        ..Route::DEFAULT
    },
    Route {
        name: "system.theme_install",
        path: "/admin/appearance/install",
        defaults: &[(
            "_controller",
            Str(r"Drupal\system\Controller\ThemeController::install"),
        )],
        requirements: &[
            ("_permission", "administer themes"),
            ("_csrf_token", "TRUE"),
        ],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.theme_set_default",
        path: "/admin/appearance/default",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\ThemeController::setDefaultTheme"),
            ),
            ("_title", Str("Set as default theme")),
        ],
        requirements: &[
            ("_permission", "administer themes"),
            ("_csrf_token", "TRUE"),
        ],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.performance_settings",
        path: "/admin/config/development/performance",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\PerformanceController::build"),
            ),
            ("_title", Str("Performance")),
        ],
        requirements: &[("_permission", "administer site configuration")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.4xx",
        path: "/system/4xx",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\Http4xxController::on4xx"),
            ),
            ("_title", Str("Client error")),
        ],
        requirements: &[("_access", "TRUE")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.401",
        path: "/system/401",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\Http4xxController::on401"),
            ),
            ("_title", Str("Unauthorized")),
        ],
        requirements: &[("_access", "TRUE")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.403",
        path: "/system/403",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\Http4xxController::on403"),
            ),
            ("_title", Str("Access denied")),
        ],
        requirements: &[("_access", "TRUE")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.404",
        path: "/system/404",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\Http4xxController::on404"),
            ),
            ("_title", Str("Page not found")),
        ],
        requirements: &[("_access", "TRUE")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.status",
        path: "/admin/reports/status",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\SystemInfoController::status"),
            ),
            ("_title", Str("Status report")),
        ],
        requirements: &[("_permission", "administer site configuration")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.php",
        path: "/admin/reports/status/php",
        defaults: &[(
            "_controller",
            Str(r"Drupal\system\Controller\SystemInfoController::php"),
        )],
        requirements: &[("_permission", "administer site configuration")],
        options: &[("_admin_route", Bool(false))],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.admin_config",
        path: "/admin/config",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\SystemController::overview"),
            ),
            ("link_id", Str("system.admin_config")),
            ("_title", Str("Configuration")),
        ],
        requirements: &[("_permission", "access administration pages")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.admin",
        path: "/admin",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\SystemController::systemAdminMenuBlockPage"),
            ),
            ("_title", Str("Administration")),
        ],
        requirements: &[("_permission", "access administration pages")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.admin_structure",
        path: "/admin/structure",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\SystemController::systemAdminMenuBlockPage"),
            ),
            ("_title", Str("Structure")),
        ],
        requirements: &[("_permission", "access administration pages")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.admin_reports",
        path: "/admin/reports",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\SystemController::systemAdminMenuBlockPage"),
            ),
            ("_title", Str("Reports")),
        ],
        requirements: &[("_permission", "access site reports")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.admin_config_media",
        path: "/admin/config/media",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\SystemController::systemAdminMenuBlockPage"),
            ),
            ("_title", Str("Media")),
        ],
        requirements: &[("_permission", "access administration pages")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.admin_config_services",
        path: "/admin/config/services",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\SystemController::systemAdminMenuBlockPage"),
            ),
            ("_title", Str("Web services")),
        ],
        requirements: &[("_permission", "access administration pages")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.admin_config_development",
        path: "/admin/config/development",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\SystemController::systemAdminMenuBlockPage"),
            ),
            ("_title", Str("Development")),
        ],
        requirements: &[("_permission", "access administration pages")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.admin_config_regional",
        path: "/admin/config/regional",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\SystemController::systemAdminMenuBlockPage"),
            ),
            ("_title", Str("Region and language")),
        ],
        requirements: &[("_permission", "access administration pages")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.admin_config_search",
        path: "/admin/config/search",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\SystemController::systemAdminMenuBlockPage"),
            ),
            ("_title", Str("Search and metadata")),
        ],
        requirements: &[("_permission", "access administration pages")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.admin_config_system",
        path: "/admin/config/system",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\SystemController::systemAdminMenuBlockPage"),
            ),
            ("_title", Str("System")),
        ],
        requirements: &[("_permission", "access administration pages")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.admin_config_ui",
        path: "/admin/config/user-interface",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\SystemController::systemAdminMenuBlockPage"),
            ),
            ("_title", Str("User interface")),
        ],
        requirements: &[("_permission", "access administration pages")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.admin_config_workflow",
        path: "/admin/config/workflow",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\SystemController::systemAdminMenuBlockPage"),
            ),
            ("_title", Str("Workflow")),
        ],
        requirements: &[("_permission", "access administration pages")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.admin_config_content",
        path: "/admin/config/content",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\SystemController::systemAdminMenuBlockPage"),
            ),
            ("_title", Str("Content authoring")),
        ],
        requirements: &[("_permission", "access administration pages")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.admin_content",
        path: "/admin/content",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\SystemController::systemAdminMenuBlockPage"),
            ),
            ("_title", Str("Content")),
        ],
        requirements: &[("_permission", "access administration pages")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.themes_page",
        path: "/admin/appearance",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\SystemController::themesPage"),
            ),
            ("_title", Str("Appearance")),
        ],
        requirements: &[("_permission", "administer themes")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.admin_index",
        path: "/admin/index",
        defaults: &[
            (
                "_controller",
                Str(r"Drupal\system\Controller\AdminController::index"),
            ),
            ("_title", Str("Administration")),
        ],
        requirements: &[("_permission", "access administration pages")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
    Route {
        name: "system.site_information_settings",
        path: "/admin/config/system/site-information",
        defaults: &[
            ("_form", Str(r"Drupal\system\Form\SiteInformationForm")),
            ("_title", Str("Basic site settings")),
        ],
        requirements: &[("_permission", "administer site configuration")],
        source: RouteSource::Attribute,
        ..Route::DEFAULT
    },
];

const PERMISSIONS: &[Permission] = &[
    Permission {
        name: "administer modules",
        title: "Administer modules",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "administer site configuration",
        title: "Administer site configuration",
        description: None,
        restrict_access: true,
    },
    Permission {
        name: "administer themes",
        title: "Administer themes",
        description: None,
        restrict_access: true,
    },
    Permission {
        name: "administer software updates",
        title: "Administer software updates",
        description: None,
        restrict_access: true,
    },
    Permission {
        name: "access administration pages",
        title: "Use the administration pages",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "access site in maintenance mode",
        title: "Use the site in maintenance mode",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "view the administration theme",
        title: "View the administration theme",
        description: Some(
            "This is only used when the site is configured to use a separate administration theme on the Appearance page.",
        ),
        restrict_access: false,
    },
    Permission {
        name: "access content",
        title: "View published content",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "access site reports",
        title: "View site reports",
        description: None,
        restrict_access: true,
    },
    Permission {
        name: "link to any page",
        title: "Link to any page",
        description: Some("This allows to bypass access checking when linking to internal paths."),
        restrict_access: true,
    },
    Permission {
        name: "administer menu",
        title: "Administer menus and menu links",
        description: None,
        restrict_access: false,
    },
    Permission {
        name: "administer actions",
        title: "Administer actions",
        description: None,
        restrict_access: true,
    },
    Permission {
        name: "administer design tokens",
        title: "Administer design token entities",
        description: Some("Allows to administer the design tokens."),
        restrict_access: true,
    },
];

const MENU_LINKS: &[Definition] = &[
    Definition {
        id: "system.admin",
        def: &[
            ("title", Str("Administration")),
            ("route_name", Str("system.admin")),
            ("weight", Int(9)),
            ("menu_name", Str("admin")),
        ],
    },
    Definition {
        id: "system.admin_content",
        def: &[
            ("title", Str("Content")),
            ("description", Str("Find and manage content.")),
            ("route_name", Str("system.admin_content")),
            ("parent", Str("system.admin")),
            ("weight", Int(-10)),
        ],
    },
    Definition {
        id: "system.admin_structure",
        def: &[
            ("route_name", Str("system.admin_structure")),
            ("parent", Str("system.admin")),
            (
                "description",
                Str("Administer blocks, content types, menus, etc."),
            ),
            ("title", Str("Structure")),
            ("weight", Int(-8)),
        ],
    },
    Definition {
        id: "system.themes_page",
        def: &[
            ("route_name", Str("system.themes_page")),
            ("title", Str("Appearance")),
            ("description", Str("Select and configure themes.")),
            ("parent", Str("system.admin")),
            ("weight", Int(-6)),
        ],
    },
    Definition {
        id: "system.modules_list",
        def: &[
            ("title", Str("Extend")),
            (
                "description",
                Str("Add and install modules to extend site functionality."),
            ),
            ("parent", Str("system.admin")),
            ("route_name", Str("system.modules_list")),
            ("weight", Int(-2)),
        ],
    },
    Definition {
        id: "system.admin_config",
        def: &[
            ("title", Str("Configuration")),
            ("parent", Str("system.admin")),
            ("description", Str("Administer settings.")),
            ("route_name", Str("system.admin_config")),
            ("weight", Int(0)),
        ],
    },
    Definition {
        id: "system.admin_config_media",
        def: &[
            ("route_name", Str("system.admin_config_media")),
            ("parent", Str("system.admin_config")),
            ("title", Str("Media")),
            ("weight", Int(-10)),
        ],
    },
    Definition {
        id: "system.file_system_settings",
        def: &[
            ("title", Str("File system")),
            (
                "description",
                Str("Configure the location of uploaded files and how they are accessed."),
            ),
            ("parent", Str("system.admin_config_media")),
            ("route_name", Str("system.file_system_settings")),
        ],
    },
    Definition {
        id: "system.image_toolkit_settings",
        def: &[
            ("title", Str("Image toolkit")),
            ("parent", Str("system.admin_config_media")),
            ("route_name", Str("system.image_toolkit_settings")),
            (
                "description",
                Str("Choose which image toolkit to use if you have installed optional toolkits."),
            ),
            ("weight", Int(20)),
        ],
    },
    Definition {
        id: "system.admin_config_services",
        def: &[
            ("title", Str("Web services")),
            ("parent", Str("system.admin_config")),
            ("route_name", Str("system.admin_config_services")),
        ],
    },
    Definition {
        id: "system.admin_config_development",
        def: &[
            ("route_name", Str("system.admin_config_development")),
            ("parent", Str("system.admin_config")),
            ("title", Str("Development")),
            ("description", Str("Configure and use development tools.")),
            ("weight", Int(-10)),
        ],
    },
    Definition {
        id: "system.site_maintenance_mode",
        def: &[
            ("title", Str("Maintenance mode")),
            ("parent", Str("system.admin_config_development")),
            (
                "description",
                Str("Take the site offline for updates and other maintenance tasks."),
            ),
            ("route_name", Str("system.site_maintenance_mode")),
            ("weight", Int(-10)),
        ],
    },
    Definition {
        id: "system.performance_settings",
        def: &[
            ("title", Str("Performance")),
            ("parent", Str("system.admin_config_development")),
            (
                "description",
                Str("Configure caching and bandwidth optimization."),
            ),
            ("route_name", Str("system.performance_settings")),
            ("weight", Int(-20)),
        ],
    },
    Definition {
        id: "system.development_settings",
        def: &[
            ("title", Str("Development settings")),
            ("parent", Str("system.admin_config_development")),
            ("description", Str("Configure theme development settings")),
            ("route_name", Str("system.development_settings")),
            ("weight", Int(-19)),
        ],
    },
    Definition {
        id: "system.logging_settings",
        def: &[
            ("title", Str("Logging and errors")),
            ("parent", Str("system.admin_config_development")),
            (
                "description",
                Str("Configure the display of error messages and database logging."),
            ),
            ("route_name", Str("system.logging_settings")),
            ("weight", Int(-15)),
        ],
    },
    Definition {
        id: "system.admin_config_regional",
        def: &[
            ("route_name", Str("system.admin_config_regional")),
            ("title", Str("Region and language")),
            ("parent", Str("system.admin_config")),
            (
                "description",
                Str("Configure regional settings, localization, and translation."),
            ),
            ("weight", Int(-5)),
        ],
    },
    Definition {
        id: "system.regional_settings",
        def: &[
            ("title", Str("Regional settings")),
            ("parent", Str("system.admin_config_regional")),
            (
                "description",
                Str("Configure the locale and timezone settings."),
            ),
            ("route_name", Str("system.regional_settings")),
            ("weight", Int(-20)),
        ],
    },
    Definition {
        id: "entity.date_format.collection",
        def: &[
            ("title", Str("Date and time formats")),
            ("parent", Str("system.admin_config_regional")),
            (
                "description",
                Str("Configure how dates and times are displayed."),
            ),
            ("route_name", Str("entity.date_format.collection")),
            ("weight", Int(-9)),
        ],
    },
    Definition {
        id: "system.admin_config_search",
        def: &[
            ("title", Str("Search and metadata")),
            ("route_name", Str("system.admin_config_search")),
            ("parent", Str("system.admin_config")),
            (
                "description",
                Str("Configure site search, metadata, and search engine optimization."),
            ),
            ("weight", Int(-10)),
        ],
    },
    Definition {
        id: "system.admin_config_system",
        def: &[
            ("title", Str("System")),
            ("route_name", Str("system.admin_config_system")),
            ("parent", Str("system.admin_config")),
            (
                "description",
                Str("Configure basic site settings, actions, and cron."),
            ),
            ("weight", Int(-20)),
        ],
    },
    Definition {
        id: "system.site_information_settings",
        def: &[
            ("title", Str("Basic site settings")),
            ("parent", Str("system.admin_config_system")),
            (
                "description",
                Str(
                    "Change site name, email address, slogan, default front page, and error pages.",
                ),
            ),
            ("route_name", Str("system.site_information_settings")),
            ("weight", Int(-20)),
        ],
    },
    Definition {
        id: "system.cron_settings",
        def: &[
            ("title", Str("Cron")),
            ("parent", Str("system.admin_config_system")),
            (
                "description",
                Str("Manage automatic site maintenance tasks."),
            ),
            ("route_name", Str("system.cron_settings")),
            ("weight", Int(20)),
        ],
    },
    Definition {
        id: "system.admin_config_ui",
        def: &[
            ("title", Str("User interface")),
            ("route_name", Str("system.admin_config_ui")),
            ("parent", Str("system.admin_config")),
            (
                "description",
                Str("Configure the administrative user interface."),
            ),
            ("weight", Int(-15)),
        ],
    },
    Definition {
        id: "system.admin_config_workflow",
        def: &[
            ("title", Str("Workflow")),
            ("route_name", Str("system.admin_config_workflow")),
            ("parent", Str("system.admin_config")),
            ("description", Str("Manage the content workflow.")),
            ("weight", Int(5)),
        ],
    },
    Definition {
        id: "system.admin_config_content",
        def: &[
            ("title", Str("Content authoring")),
            ("route_name", Str("system.admin_config_content")),
            ("parent", Str("system.admin_config")),
            (
                "description",
                Str("Configure content formatting and authoring."),
            ),
            ("weight", Int(-15)),
        ],
    },
    Definition {
        id: "system.admin_reports",
        def: &[
            ("title", Str("Reports")),
            ("route_name", Str("system.admin_reports")),
            ("parent", Str("system.admin")),
            ("description", Str("View reports, updates, and errors.")),
            ("weight", Int(5)),
        ],
    },
    Definition {
        id: "system.status",
        def: &[
            ("title", Str("Status report")),
            ("parent", Str("system.admin_reports")),
            (
                "description",
                Str("Get a status report about your site's operation."),
            ),
            ("route_name", Str("system.status")),
            ("weight", Int(-60)),
        ],
    },
    Definition {
        id: "system.linkset_settings",
        def: &[
            ("title", Str("Menu Linkset Settings")),
            (
                "description",
                Str("Enable or disable the menu linkset endpoint"),
            ),
            ("parent", Str("system.admin_config_services")),
            ("route_name", Str("system.linkset_settings")),
            ("weight", Int(10)),
        ],
    },
];

const LOCAL_TASKS: &[Definition] = &[
    Definition {
        id: "system.site_maintenance_mode_tab",
        def: &[
            ("route_name", Str("system.site_maintenance_mode")),
            ("title", Str("Settings")),
            ("base_route", Str("system.site_maintenance_mode")),
        ],
    },
    Definition {
        id: "system.site_information_settings_tab",
        def: &[
            ("route_name", Str("system.site_information_settings")),
            ("title", Str("Settings")),
            ("base_route", Str("system.site_information_settings")),
        ],
    },
    Definition {
        id: "system.themes_page",
        def: &[
            ("route_name", Str("system.themes_page")),
            ("title", Str("List")),
            ("base_route", Str("system.themes_page")),
        ],
    },
    Definition {
        id: "system.theme_settings",
        def: &[
            ("route_name", Str("system.theme_settings")),
            ("title", Str("Settings")),
            ("base_route", Str("system.themes_page")),
            ("weight", Int(100)),
        ],
    },
    Definition {
        id: "system.theme_settings_global",
        def: &[
            ("route_name", Str("system.theme_settings")),
            ("title", Str("Global settings")),
            ("parent_id", Str("system.theme_settings")),
            ("weight", Int(-100)),
        ],
    },
    Definition {
        id: "system.theme_settings_theme",
        def: &[
            ("route_name", Str("system.theme_settings_theme")),
            ("title", Str("Theme name")),
            ("parent_id", Str("system.theme_settings")),
            (
                "deriver",
                Str(r"Drupal\system\Plugin\Derivative\ThemeLocalTask"),
            ),
        ],
    },
    Definition {
        id: "system.modules_list",
        def: &[
            ("route_name", Str("system.modules_list")),
            ("base_route", Str("system.modules_list")),
            ("title", Str("List")),
        ],
    },
    Definition {
        id: "system.modules_uninstall",
        def: &[
            ("route_name", Str("system.modules_uninstall")),
            ("base_route", Str("system.modules_list")),
            ("title", Str("Uninstall")),
            ("weight", Int(20)),
        ],
    },
    Definition {
        id: "system.admin",
        def: &[
            ("route_name", Str("system.admin")),
            ("base_route", Str("system.admin")),
            ("title", Str("Tasks")),
            ("weight", Int(-20)),
        ],
    },
    Definition {
        id: "system.admin_index",
        def: &[
            ("route_name", Str("system.admin_index")),
            ("base_route", Str("system.admin")),
            ("title", Str("Index")),
            ("weight", Int(-18)),
        ],
    },
    Definition {
        id: "entity.date_format.collection",
        def: &[
            ("route_name", Str("entity.date_format.collection")),
            ("base_route", Str("entity.date_format.collection")),
            ("title", Str("List")),
        ],
    },
    Definition {
        id: "entity.date_format.edit_form",
        def: &[
            ("title", Str("Edit")),
            ("route_name", Str("entity.date_format.edit_form")),
            ("base_route", Str("entity.date_format.edit_form")),
        ],
    },
    Definition {
        id: "entity.version_history",
        def: &[
            ("title", Str("Revisions")),
            ("weight", Int(20)),
            (
                "deriver",
                Str(r"Drupal\Core\Entity\Plugin\Derivative\VersionHistoryLocalTasks"),
            ),
        ],
    },
    Definition {
        id: "system.admin_content",
        def: &[
            ("title", Str("Content")),
            ("route_name", Str("system.admin_content")),
            ("base_route", Str("system.admin_content")),
        ],
    },
    Definition {
        id: "system.performance_settings",
        def: &[
            ("title", Str("Performance")),
            ("route_name", Str("system.performance_settings")),
            ("base_route", Str("system.performance_settings")),
        ],
    },
];

const LOCAL_ACTIONS: &[Definition] = &[Definition {
    id: "system.date_format_add",
    def: &[
        ("route_name", Str("system.date_format_add")),
        ("title", Str("Add format")),
        ("weight", Int(-10)),
        ("appears_on", List(&[Str("entity.date_format.collection")])),
    ],
}];
