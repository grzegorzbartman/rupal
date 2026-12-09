//! Links the module crates that declare config schema and ship default
//! config: their registrations are `inventory` items, which exist only
//! in a binary that links the crate.

use rupal_module_announcements_feed as _;
use rupal_module_automated_cron as _;
use rupal_module_block as _;
use rupal_module_block_content as _;
use rupal_module_ckeditor5 as _;
use rupal_module_comment as _;
use rupal_module_content_moderation as _;
use rupal_module_content_translation as _;
use rupal_module_contextual as _;
use rupal_module_dblog as _;
use rupal_module_demo_umami as _;
use rupal_module_editor as _;
use rupal_module_field_ui as _;
use rupal_module_file as _;
use rupal_module_filter as _;
use rupal_module_image as _;
use rupal_module_jsonapi as _;
use rupal_module_language as _;
use rupal_module_layout_builder as _;
use rupal_module_link as _;
use rupal_module_locale as _;
use rupal_module_media as _;
use rupal_module_media_library as _;
use rupal_module_menu_ui as _;
use rupal_module_navigation as _;
use rupal_module_node as _;
use rupal_module_responsive_image as _;
use rupal_module_rest as _;
use rupal_module_standard as _;
use rupal_module_system as _;
use rupal_module_taxonomy as _;
use rupal_module_update as _;
use rupal_module_user as _;
use rupal_module_views as _;
use rupal_module_workflows as _;
use rupal_module_workspaces as _;

use rupal_config::default_config::{DEFAULT_CONFIG_EXTENSIONS, has};
use rupal_config::schema::SCHEMA_PROVIDERS;
use rupal_config::schema::declare::declarations_of;

/// Every core extension with schema or default config is registered.
pub fn assert_linked() {
    for p in SCHEMA_PROVIDERS {
        assert!(
            !declarations_of(p).is_empty(),
            "no schema declarations of {p}"
        );
    }
    for e in DEFAULT_CONFIG_EXTENSIONS {
        assert!(has(e).unwrap(), "no default config of {e}");
    }
}
