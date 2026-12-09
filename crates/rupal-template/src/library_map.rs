//! The Drupal asset library names that Rupal's server code attaches
//! (`#attached['library']`), and what each one is in a Rupal theme.
//!
//! Render arrays keep Drupal's library names: a site on a Drupal theme (the
//! legacy Twig path, `rupal_page::legacy_theme`) resolves them through
//! Drupal's `*.libraries.yml`, and the HTML stays equal to PHP's. A page in a
//! Rupal theme resolves them here instead, to Rupal's own libraries
//! ([`crate::libraries`]) or to nothing: Rupal's client (htmx and the plain
//! JS modules of `rupal_base`) is one global library of each theme, so most
//! Drupal libraries are already covered by it.
//!
//! Server code names a core library with the constant of [`core`], never
//! with a string literal (the guard `crates/rupal/tests/no_drupal_files.rs`
//! counts `"core/..."` literals): this table is the one place that lists the
//! core library names, and each one has its Rupal resolution next to it.
//! Module libraries (`file/drupal.file`) are attached as strings and listed
//! in [`MAP`] when Rupal has something for them. A library that is not in
//! [`MAP`] resolves to nothing in a Rupal theme.

/// The core libraries that Rupal's server code attaches.
pub mod core {
    /// AJAX (`Drupal.ajax`): Rupal's `ajax.js` on htmx.
    pub const DRUPAL_AJAX: &str = "core/drupal.ajax";
    /// htmx of Drupal 11.2+: Rupal's htmx.
    pub const DRUPAL_HTMX: &str = "core/drupal.htmx";
    /// The jQuery Form plugin of AJAX submits: htmx sends the forms.
    pub const INTERNAL_JQUERY_FORM: &str = "core/internal.jquery.form";
    /// Dialogs opened by AJAX links: `<dialog>` of Rupal's `ajax.js`.
    pub const DRUPAL_DIALOG_AJAX: &str = "core/drupal.dialog.ajax";
    /// Autocomplete fields: Rupal's `autocomplete.js`.
    pub const DRUPAL_AUTOCOMPLETE: &str = "core/drupal.autocomplete";
    /// `#states`: Rupal's `states.js`.
    pub const DRUPAL_STATES: &str = "core/drupal.states";
    /// Table drag: Rupal's `tabledrag.js`.
    pub const DRUPAL_TABLEDRAG: &str = "core/drupal.tabledrag";
    /// Machine name fields: Rupal's `machine-name.js`.
    pub const DRUPAL_MACHINE_NAME: &str = "core/drupal.machine-name";
    /// Vertical tabs: Rupal's `vertical-tabs.js`.
    pub const DRUPAL_VERTICAL_TABS: &str = "core/drupal.vertical-tabs";
    /// Summaries of the entity form's vertical tabs: `vertical-tabs.js`.
    pub const DRUPAL_ENTITY_FORM: &str = "core/drupal.entity-form";
    /// "Select all" of `tableselect` tables: Rupal's `rupal.js`.
    pub const DRUPAL_TABLESELECT: &str = "core/drupal.tableselect";
    /// Dropbuttons: `<details>` styled by Rupal's CSS, no script.
    pub const DRUPAL_DROPBUTTON: &str = "core/drupal.dropbutton";
    /// Sticky table headers: CSS (`position: sticky`) in Rupal themes.
    pub const DRUPAL_TABLEHEADER: &str = "core/drupal.tableheader";
    /// Responsive tables (column priorities): Rupal's CSS.
    pub const DRUPAL_TABLERESPONSIVE: &str = "core/drupal.tableresponsive";
    /// Sorted table columns: the server sorts; Rupal's CSS marks the column.
    pub const DRUPAL_TABLESORT: &str = "core/drupal.tablesort";
    /// Collapsible `<details>`: native in Rupal themes.
    pub const DRUPAL_COLLAPSE: &str = "core/drupal.collapse";
    /// Resizable text areas: CSS `resize` in Rupal themes.
    pub const DRUPAL_TEXTAREA_RESIZE: &str = "core/drupal.textarea-resize";
    /// Form behaviors of Drupal (dirty forms, double submits): not in Rupal.
    pub const DRUPAL_FORM: &str = "core/drupal.form";
    /// Item list CSS: Rupal's CSS.
    pub const DRUPAL_ITEM_LIST: &str = "core/drupal.item-list";
    /// Active links by script: Rupal's templates mark them on the server.
    pub const DRUPAL_ACTIVE_LINK: &str = "core/drupal.active-link";
    /// The browser's time zone on the account form: not in Rupal.
    pub const DRUPAL_TIMEZONE: &str = "core/drupal.timezone";
}

/// The Rupal library that holds Rupal's client: htmx, `rupal.js` and every
/// plain JS module (`rupal_base`'s global library).
pub const RUPAL_CLIENT: &str = "rupal_base/global";

/// Drupal library name => the Rupal libraries it resolves to in a Rupal
/// theme (empty: nothing; the description says why). A Rupal library of a
/// theme outside the page's theme chain is skipped.
pub static MAP: &[(&str, &[&str], &str)] = &[
    (core::DRUPAL_AJAX, &[RUPAL_CLIENT], "ajax.js on htmx"),
    (core::DRUPAL_HTMX, &[RUPAL_CLIENT], "htmx"),
    (
        core::INTERNAL_JQUERY_FORM,
        &[RUPAL_CLIENT],
        "htmx sends forms",
    ),
    (core::DRUPAL_DIALOG_AJAX, &[RUPAL_CLIENT], "ajax.js dialogs"),
    (
        core::DRUPAL_AUTOCOMPLETE,
        &[RUPAL_CLIENT],
        "autocomplete.js",
    ),
    (core::DRUPAL_STATES, &[RUPAL_CLIENT], "states.js"),
    (core::DRUPAL_TABLEDRAG, &[RUPAL_CLIENT], "tabledrag.js"),
    (
        core::DRUPAL_MACHINE_NAME,
        &[RUPAL_CLIENT],
        "machine-name.js",
    ),
    (
        core::DRUPAL_VERTICAL_TABS,
        &[RUPAL_CLIENT],
        "vertical-tabs.js",
    ),
    (
        core::DRUPAL_ENTITY_FORM,
        &[RUPAL_CLIENT],
        "vertical-tabs.js",
    ),
    (
        core::DRUPAL_TABLESELECT,
        &[RUPAL_CLIENT],
        "rupal.js select all",
    ),
    (
        core::DRUPAL_DROPBUTTON,
        &[RUPAL_CLIENT],
        "<details> and CSS",
    ),
    (core::DRUPAL_TABLEHEADER, &[], "CSS"),
    (core::DRUPAL_TABLERESPONSIVE, &[], "CSS"),
    (core::DRUPAL_TABLESORT, &[], "server sort, CSS"),
    (core::DRUPAL_COLLAPSE, &[], "native <details>"),
    (core::DRUPAL_TEXTAREA_RESIZE, &[], "CSS resize"),
    (core::DRUPAL_FORM, &[], "not in Rupal"),
    (core::DRUPAL_ITEM_LIST, &[], "CSS"),
    (core::DRUPAL_ACTIVE_LINK, &[], "server-side active links"),
    (core::DRUPAL_TIMEZONE, &[], "not in Rupal"),
    // Module libraries that Rupal's client covers.
    ("file/drupal.file", &[RUPAL_CLIENT], "ajax.js uploads"),
    (
        "field_ui/drupal.field_ui",
        &[RUPAL_CLIENT],
        "tabledrag.js, states.js",
    ),
    ("block/drupal.block", &[RUPAL_CLIENT], "tabledrag.js"),
    (
        "block/drupal.block.admin",
        &[RUPAL_CLIENT],
        "table-filter.js",
    ),
    (
        "system/drupal.system.modules",
        &[RUPAL_CLIENT],
        "table-filter.js",
    ),
    (
        "views_ui/views_ui.listing",
        &[RUPAL_CLIENT],
        "table-filter.js",
    ),
    (
        "menu_ui/drupal.menu_ui.adminforms",
        &[RUPAL_CLIENT],
        "states.js",
    ),
    ("user/drupal.user", &[RUPAL_CLIENT], "password.js"),
    // Module libraries with their own Rupal library.
    (
        "views_ui/views_ui.admin",
        &["rupal_admin/views-ui"],
        "views-ui.js",
    ),
    (
        "views_ui/admin.styling",
        &["rupal_admin/views-ui"],
        "views-ui.js",
    ),
];

/// The Rupal libraries of the Drupal library `name` (`None`: not in
/// [`MAP`]).
pub fn rupal_libraries(name: &str) -> Option<&'static [&'static str]> {
    MAP.iter().find(|(n, _, _)| *n == name).map(|(_, r, _)| *r)
}
