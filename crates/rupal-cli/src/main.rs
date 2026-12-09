//! `rupal`: the Rupal command line tool.

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use rupal_cli::{cache_rebuild, config_get, connect, load_settings, php_to_json, status};
use std::path::PathBuf;

// Keep the module crates in the binary so their hooks, services and plugins exist.
rupal_kernel::link_modules!(
    rupal_module_announcements_feed,
    rupal_module_automated_cron,
    rupal_module_basic_auth,
    rupal_module_big_pipe,
    rupal_module_content_moderation,
    rupal_module_contextual,
    rupal_module_block,
    rupal_module_block_content,
    rupal_module_comment,
    rupal_module_config_translation,
    rupal_module_content_translation,
    rupal_module_ckeditor5,
    rupal_module_editor,
    rupal_module_dblog,
    rupal_module_field_ui,
    rupal_module_link,
    rupal_module_locale,
    rupal_module_menu_link_content,
    rupal_module_menu_ui,
    rupal_module_migrate,
    rupal_module_navigation,
    rupal_module_file,
    rupal_module_filter,
    rupal_module_help,
    rupal_module_image,
    rupal_module_inline_form_errors,
    rupal_module_jsonapi,
    rupal_module_language,
    rupal_module_layout_builder,
    rupal_module_layout_discovery,
    rupal_module_media,
    rupal_module_media_library,
    rupal_module_node,
    rupal_module_responsive_image,
    rupal_module_rest,
    rupal_module_rupal_migrate_test,
    rupal_module_rupal_parity,
    rupal_module_serialization,
    rupal_module_standard,
    rupal_module_demo_umami,
    rupal_module_syslog,
    rupal_module_system,
    rupal_module_taxonomy,
    rupal_module_update,
    rupal_module_user,
    rupal_module_views,
    rupal_module_views_ui,
    rupal_module_workflows,
    rupal_module_workspaces,
    rupal_module_workspaces_ui
);

#[derive(Debug, Parser)]
#[command(
    name = "rupal",
    version = rupal_kernel::version::LONG_VERSION,
    about = "Rupal: Drupal core in Rust"
)]
struct Cli {
    /// settings.php (of a Drupal site) or settings.toml.
    #[arg(long, global = true, env = "RUPAL_SETTINGS")]
    settings: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Show the site status.
    Status,
    /// Run one SQL statement and print the rows.
    #[command(name = "sql:query")]
    SqlQuery {
        /// The SQL. Use {table} for table names.
        sql: String,
    },
    /// `drush core:cron`: run `Cron::run()` (the `hook_cron()`
    /// implementations of the enabled modules, the queues, `system.cron_last`, docs/guides/cron.md).
    #[command(name = "core:cron", alias = "cron")]
    Cron {
        /// The base URL of the log rows (`drush --uri`).
        #[arg(long, default_value = "http://default")]
        uri: String,
        /// The site root: the folder of the relative file paths of the settings
        /// (`.htaccess` of the file directories).
        #[arg(long = "site-root", default_value = ".")]
        #[cfg_attr(not(feature = "drupal-themes"), arg(env = "RUPAL_SITE_ROOT"))]
        #[cfg_attr(
            feature = "drupal-themes",
            arg(env = "RUPAL_DRUPAL_ROOT", alias = "drupal-root")
        )]
        site_root: PathBuf,
    },
    /// Empty all cache bins (alias: cr).
    #[command(name = "cache:rebuild", alias = "cr")]
    CacheRebuild,
    /// Export the active config (all collections) to a directory or to a
    /// `.tar.gz` archive (the config module's export download).
    #[command(name = "config:export", alias = "cex")]
    ConfigExport {
        /// Target directory.
        #[arg(long, required_unless_present = "archive", conflicts_with = "archive")]
        destination: Option<PathBuf>,
        /// Target archive file (`config.tar.gz` layout).
        #[arg(long)]
        archive: Option<PathBuf>,
    },
    /// `drush config:import`: synchronize the active configuration with a
    /// directory or a `.tar.gz` archive through the configuration importer
    /// (validation, module installs, field tables, menu links). `--data-only` copies the objects without the importer.
    #[command(name = "config:import", alias = "cim")]
    ConfigImport {
        /// Source directory.
        #[arg(long, required_unless_present = "archive", conflicts_with = "archive")]
        source: Option<PathBuf>,
        /// Source archive file (`config.tar.gz` layout).
        #[arg(long)]
        archive: Option<PathBuf>,
        /// Write and delete the config objects only (no validation, no
        /// events, no module installs).
        #[arg(long = "data-only")]
        data_only: bool,
        /// The site root: the folder of the relative file paths of the
        /// settings (module installs, the `menu_tree` rebuild).
        #[arg(long = "site-root", default_value = ".")]
        #[cfg_attr(not(feature = "drupal-themes"), arg(env = "RUPAL_SITE_ROOT"))]
        #[cfg_attr(
            feature = "drupal-themes",
            arg(env = "RUPAL_DRUPAL_ROOT", alias = "drupal-root")
        )]
        site_root: PathBuf,
    },
    /// Print one config object as JSON.
    #[command(name = "config:get")]
    ConfigGet {
        /// Config name, for example system.site.
        name: String,
    },
    /// Validate config against its schema and print the violations
    /// (alias: config:validate).
    #[command(name = "config:inspect", alias = "config:validate")]
    ConfigInspect {
        /// Config name. Omit it to check all config objects.
        name: Option<String>,
        /// Also print the resolved schema type of each element.
        #[arg(long)]
        types: bool,
        /// The site root (`FileExists` constraints).
        #[arg(long = "site-root", default_value = ".")]
        #[cfg_attr(not(feature = "drupal-themes"), arg(env = "RUPAL_SITE_ROOT"))]
        #[cfg_attr(
            feature = "drupal-themes",
            arg(env = "RUPAL_DRUPAL_ROOT", alias = "drupal-root")
        )]
        site_root: PathBuf,
    },
    /// `drush site:install <profile>` into an empty database (docs/guides/installer.md).
    #[command(name = "site:install", alias = "si")]
    SiteInstall {
        /// The install profile.
        #[arg(default_value = "minimal")]
        profile: String,
        /// Database URL (`mysql://user:pass@host:port/db`); default: the
        /// database of the settings.
        #[arg(long)]
        db_url: Option<String>,
        /// The site name (`system.site:name`); default: `Rupal`, with
        /// `--drupal-defaults` drush's `Drush Site-Install`
        /// (`rupal_installer::default_site_name()`).
        #[arg(long)]
        site_name: Option<String>,
        #[arg(long, default_value = "admin@example.com")]
        site_mail: String,
        #[arg(long, default_value = "admin")]
        account_name: String,
        #[arg(long)]
        account_pass: String,
        #[arg(long, default_value = "admin@example.com")]
        account_mail: String,
        /// PHP Drupal's defaults: the profile's Drupal themes (`default_admin`,
        /// `stark`) and no Rupal content types, the database of `drush
        /// site:install` (parity scripts). Without it: Rupal's themes
        /// (`rupal_front` default, `rupal_admin` admin) with their blocks and,
        /// for `standard`, the `article` and `page` content types, comments
        /// and the `/node` front page.
        #[arg(long)]
        drupal_defaults: bool,
    },
    /// `drush updatedb:status`: list the pending database updates (docs/guides/update.md).
    #[command(name = "updatedb:status", alias = "updbst")]
    UpdatedbStatus {
        /// Output format: `table` or `json`.
        #[arg(long, default_value = "table")]
        format: String,
    },
    /// `drush updatedb`: run the pending `hook_update_N()` and post updates,
    /// then flush all caches.
    #[command(name = "updatedb", alias = "updb")]
    Updatedb {
        /// Do not flush the caches at the end.
        #[arg(long)]
        no_cache_clear: bool,
        /// Report requirement errors but go on.
        #[arg(long)]
        force: bool,
        /// Accepted for drush compatibility (there is no prompt).
        #[arg(short = 'y', long)]
        yes: bool,
    },
    /// Import a PHP Drupal 12 site (docs/guides/import.md): check the version and the modules, classify
    /// every table and key_value collection, and (without --dry-run) empty
    /// the runtime tables and convert `state` to JSON. Run it on a copy of
    /// the PHP database: the import is one-way.
    #[command(name = "import:php-site")]
    ImportPhpSite {
        /// Only write the report; change nothing.
        #[arg(long)]
        dry_run: bool,
        /// Write the report to this file (`.json`: JSON, else Markdown).
        #[arg(long)]
        report: Option<PathBuf>,
        /// Confirm a non-dry-run import (the database must be a copy).
        #[arg(short = 'y', long)]
        yes: bool,
        /// Do not convert `state` to JSON: PHP Drupal still boots on the
        /// database afterwards (Rupal reads both formats).
        #[arg(long)]
        keep_php_format: bool,
        /// The site root of the PHP site: the folder of `sites/` (default:
        /// from the settings.php path `<root>/sites/<dir>/settings.php`).
        #[arg(long = "site-root")]
        #[cfg_attr(feature = "drupal-themes", arg(alias = "docroot"))]
        site_root: Option<PathBuf>,
        /// Copy the public (and a relative private) files directory into
        /// this Drupal root, keeping the URIs, and check every copy by
        /// SHA-256. Needs --yes.
        #[arg(long, value_name = "DEST")]
        copy_files: Option<PathBuf>,
    },
    /// Check an import for data loss (docs/guides/import.md "Zero data loss"): every row of every table of
    /// the PHP site's original database is equal in the imported database
    /// (the site's database), converted by a lossless rule (checked per
    /// row) or emptied by a rule; anything else is a loss (exit code 1).
    #[command(name = "import:verify")]
    ImportVerify {
        /// The database URL of the PHP site's database before the import
        /// (the original; the import ran on a copy).
        #[arg(long, value_name = "URL")]
        original: String,
        /// Write the result to this file (`.json`: JSON, else Markdown).
        #[arg(long)]
        report: Option<PathBuf>,
        /// The site root of the PHP site (the source of `--copy-files`;
        /// default: from the settings.php path).
        #[arg(long = "site-root")]
        site_root: Option<PathBuf>,
        /// The `--copy-files` destination of the import: check every file
        /// by SHA-256 and every `file_managed` URI.
        #[arg(long, value_name = "DEST")]
        files: Option<PathBuf>,
    },
    /// `node_access_rebuild()`: rebuild the node_access table.
    #[command(name = "node:access-rebuild")]
    NodeAccessRebuild,
    /// `drush recipe`: apply a recipe (docs/guides/recipes.md): its
    /// sub-recipes, modules, themes, config, config actions and default
    /// content, after a config checkpoint.
    #[command(name = "recipe", aliases = ["recipe:apply"])]
    Recipe {
        /// The recipe folder (with `recipe.yml`).
        path: PathBuf,
        /// An input value: `<recipe>.<input>=<value>` (repeatable).
        #[arg(long = "input")]
        input: Vec<String>,
        /// Print the batch messages.
        #[arg(short = 'v', long = "verbose", action = clap::ArgAction::Count)]
        verbose: u8,
        /// The site root: the folder of `sites/` and of recipes named with a `/`
        /// (`core/recipes/...`, PHP's app root).
        #[arg(long = "site-root", default_value = ".")]
        #[cfg_attr(not(feature = "drupal-themes"), arg(env = "RUPAL_SITE_ROOT"))]
        #[cfg_attr(
            feature = "drupal-themes",
            arg(env = "RUPAL_DRUPAL_ROOT", alias = "drupal-root")
        )]
        site_root: PathBuf,
    },
    /// `drush locale:import`: import a `.po` file into a language, then
    /// update the configuration translations.
    #[command(name = "locale:import", aliases = ["locale-import"])]
    LocaleImport {
        /// The language code.
        langcode: String,
        /// The `.po` file.
        file: PathBuf,
        /// not-customized, customized.
        #[arg(long, default_value = "not-customized")]
        r#type: String,
        /// none, customized, not-customized, all (default: locale.settings).
        #[arg(long)]
        r#override: Option<String>,
        /// The base URL of the log rows (drush `--uri`).
        #[arg(long, default_value = "http://default")]
        uri: String,
    },
    /// Print Rupal's string catalog (`.pot`): the interface source strings
    /// of Rupal's code, templates, declarations and help topics, for
    /// translators. Without `--source`: the catalog
    /// built into this binary (`translations/rupal.pot`).
    #[command(name = "locale:extract")]
    LocaleExtract {
        /// A Rupal source checkout to scan instead of the built-in catalog.
        #[arg(long)]
        source: Option<PathBuf>,
        /// Write the catalog to this file instead of standard output.
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// `drush core:route`: the routes of the site's route table as Rupal
    /// builds it at boot (declared routes, route subscribers, views routes
    /// from config). `scripts/rupal-ui/route-crawl.js` reads the JSON form.
    #[command(name = "core:route", alias = "route")]
    CoreRoute {
        /// `json` (every route with its handler, parameters, requirements,
        /// defaults and options) or `table` (name, methods, path).
        #[arg(long, default_value = "table")]
        format: String,
    },
    /// Enables a Rupal theme and its base themes, with their block
    /// placements; `--default`/`--admin` set `system.theme`. Themes: `rupal_base` (base), `rupal_front` (front end of
    /// `standard`), `rupal_admin`.
    #[command(name = "theme:enable", aliases = ["theme:install", "then"])]
    ThemeEnable {
        /// The theme name.
        theme: String,
        /// Make it the default theme.
        #[arg(long)]
        default: bool,
        /// Make it the administration theme.
        #[arg(long)]
        admin: bool,
    },
    /// `drush pm:install`: install modules and their dependencies (docs/guides/module-model.md). Only modules that this binary has.
    #[command(name = "pm:install", aliases = ["en", "pm-install", "in"])]
    PmInstall {
        /// Module names (comma or space separated).
        #[arg(required = true, value_delimiter = ',')]
        modules: Vec<String>,
        /// Accepted for drush compatibility (there is no prompt).
        #[arg(short = 'y', long)]
        yes: bool,
        /// The site root: the folder of the relative file paths of the settings
        /// (`hook_install()` file copies).
        #[arg(long = "site-root", default_value = ".")]
        #[cfg_attr(not(feature = "drupal-themes"), arg(env = "RUPAL_SITE_ROOT"))]
        #[cfg_attr(
            feature = "drupal-themes",
            arg(env = "RUPAL_DRUPAL_ROOT", alias = "drupal-root")
        )]
        site_root: PathBuf,
    },
    /// `drush pm:uninstall`: uninstall modules and the modules that need
    /// them.
    #[command(name = "pm:uninstall", aliases = ["pmu", "pm-uninstall", "un"])]
    PmUninstall {
        /// Module names (comma or space separated).
        #[arg(required = true, value_delimiter = ',')]
        modules: Vec<String>,
        /// Accepted for drush compatibility (there is no prompt).
        #[arg(short = 'y', long)]
        yes: bool,
        /// The site root.
        #[arg(long = "site-root", default_value = ".")]
        #[cfg_attr(not(feature = "drupal-themes"), arg(env = "RUPAL_SITE_ROOT"))]
        #[cfg_attr(
            feature = "drupal-themes",
            arg(env = "RUPAL_DRUPAL_ROOT", alias = "drupal-root")
        )]
        site_root: PathBuf,
    },
    /// `drush migrate:import` (docs/guides/modules/migrate.md).
    #[command(name = "migrate:import", aliases = ["mim", "migrate-import"])]
    MigrateImport {
        /// Migration IDs (comma separated).
        ids: Option<String>,
        /// Process all migrations.
        #[arg(long)]
        all: bool,
        /// The migrations with these tags (comma separated).
        #[arg(long)]
        tag: Option<String>,
        /// Process only this many source rows.
        #[arg(long)]
        limit: Option<i64>,
        /// Source ID values to process (`1,2` or `1:a,2:b`).
        #[arg(long)]
        idlist: Option<String>,
        /// Reprocess the rows that were already imported.
        #[arg(long)]
        update: bool,
        /// Run even if the required migrations are not complete.
        #[arg(long)]
        force: bool,
        /// Run the required migrations first.
        #[arg(long)]
        execute_dependencies: bool,
        /// Go on with the next migration after a failed one.
        #[arg(long)]
        continue_on_failure: bool,
        /// Not ported: answers an error.
        #[arg(long)]
        sync: bool,
        /// The site root (the site's modules with `migrations/`, the file paths).
        #[arg(long = "site-root", default_value = ".")]
        #[cfg_attr(not(feature = "drupal-themes"), arg(env = "RUPAL_SITE_ROOT"))]
        #[cfg_attr(
            feature = "drupal-themes",
            arg(env = "RUPAL_DRUPAL_ROOT", alias = "drupal-root")
        )]
        site_root: PathBuf,
    },
    /// `drush migrate:rollback`.
    #[command(name = "migrate:rollback", aliases = ["mr", "migrate-rollback"])]
    MigrateRollback {
        /// Migration IDs (comma separated).
        ids: Option<String>,
        /// Roll back all migrations.
        #[arg(long)]
        all: bool,
        /// The migrations with these tags.
        #[arg(long)]
        tag: Option<String>,
        /// Source ID values to roll back.
        #[arg(long)]
        idlist: Option<String>,
        /// The site root (the site's modules with `migrations/`, the file paths).
        #[arg(long = "site-root", default_value = ".")]
        #[cfg_attr(not(feature = "drupal-themes"), arg(env = "RUPAL_SITE_ROOT"))]
        #[cfg_attr(
            feature = "drupal-themes",
            arg(env = "RUPAL_DRUPAL_ROOT", alias = "drupal-root")
        )]
        site_root: PathBuf,
    },
    /// `drush migrate:status`.
    #[command(name = "migrate:status", aliases = ["ms", "migrate-status"])]
    MigrateStatus {
        /// Migration IDs (comma separated).
        ids: Option<String>,
        /// The migrations with these tags.
        #[arg(long)]
        tag: Option<String>,
        /// `table` or `json`.
        #[arg(long, default_value = "table")]
        format: String,
        /// The site root (the site's modules with `migrations/`, the file paths).
        #[arg(long = "site-root", default_value = ".")]
        #[cfg_attr(not(feature = "drupal-themes"), arg(env = "RUPAL_SITE_ROOT"))]
        #[cfg_attr(
            feature = "drupal-themes",
            arg(env = "RUPAL_DRUPAL_ROOT", alias = "drupal-root")
        )]
        site_root: PathBuf,
    },
    /// `drush migrate:messages`.
    #[command(name = "migrate:messages", aliases = ["mmsg", "migrate-messages"])]
    MigrateMessages {
        /// The migration ID.
        id: String,
        /// Only the messages of these source ID values.
        #[arg(long)]
        idlist: Option<String>,
        /// `table` or `json`.
        #[arg(long, default_value = "table")]
        format: String,
        /// The site root (the site's modules with `migrations/`, the file paths).
        #[arg(long = "site-root", default_value = ".")]
        #[cfg_attr(not(feature = "drupal-themes"), arg(env = "RUPAL_SITE_ROOT"))]
        #[cfg_attr(
            feature = "drupal-themes",
            arg(env = "RUPAL_DRUPAL_ROOT", alias = "drupal-root")
        )]
        site_root: PathBuf,
    },
    /// `drush migrate:reset-status`.
    #[command(name = "migrate:reset-status", aliases = ["mrs", "migrate-reset-status"])]
    MigrateResetStatus {
        /// The migration ID.
        id: String,
        /// The site root (the site's modules with `migrations/`, the file paths).
        #[arg(long = "site-root", default_value = ".")]
        #[cfg_attr(not(feature = "drupal-themes"), arg(env = "RUPAL_SITE_ROOT"))]
        #[cfg_attr(
            feature = "drupal-themes",
            arg(env = "RUPAL_DRUPAL_ROOT", alias = "drupal-root")
        )]
        site_root: PathBuf,
    },
    /// `drush migrate:stop`.
    #[command(name = "migrate:stop", aliases = ["mst", "migrate-stop"])]
    MigrateStop {
        /// The migration ID.
        id: String,
        /// The site root (the site's modules with `migrations/`, the file paths).
        #[arg(long = "site-root", default_value = ".")]
        #[cfg_attr(not(feature = "drupal-themes"), arg(env = "RUPAL_SITE_ROOT"))]
        #[cfg_attr(
            feature = "drupal-themes",
            arg(env = "RUPAL_DRUPAL_ROOT", alias = "drupal-root")
        )]
        site_root: PathBuf,
    },
    /// Serve the site over HTTP (rupal-http, docs/guides/http.md).
    Serve {
        /// The site root: the folder of the relative file paths of the
        /// settings (`sites/default/files`); its public files are served.
        /// With the `drupal-themes` feature also a Drupal docroot (`--docroot`,
        /// a site on a Drupal theme).
        /// Default `.`; with the feature no default (a
        /// site without a docroot).
        #[arg(long = "site-root")]
        #[cfg_attr(
            not(feature = "drupal-themes"),
            arg(env = "RUPAL_SITE_ROOT", default_value = ".")
        )]
        #[cfg_attr(
            feature = "drupal-themes",
            arg(env = "RUPAL_DOCROOT", alias = "docroot")
        )]
        site_root: Option<PathBuf>,
        /// Address to listen on.
        #[arg(long, default_value = "127.0.0.1:8088")]
        listen: String,
        /// Enable `/_rupal/debug/login?name=<user>` and `/_rupal/debug/logout`
        /// (parity runs and tests only; never on a public server).
        #[arg(long)]
        debug_login: bool,
        /// The most templates that render at once, one thread each
        /// (rupal-theme; nested templates share the thread of their page).
        /// More renders wait for a thread. 0: no limit. Default: 8 per CPU,
        /// at least 16.
        #[arg(long, env = "RUPAL_TEMPLATE_THREADS")]
        template_threads: Option<usize>,
        /// How often (ms) to check `core.extension` for a module install or
        /// uninstall by another process; the site is swapped without a
        /// restart. 0: never.
        #[arg(long, env = "RUPAL_EXTENSION_POLL_MS", default_value_t = 1000)]
        extension_poll_ms: u64,
    },
}

/// The stack of the runtime's worker threads: leaf templates render on the
/// worker (rupal-theme's bridge, so the
/// workers get the stack of a template thread (tokio's default is 2 MiB).
const WORKER_STACK_SIZE: usize = 16 * 1024 * 1024;

fn main() -> Result<()> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_stack_size(WORKER_STACK_SIZE)
        .build()?
        .block_on(run())
}

async fn run() -> Result<()> {
    let cli = Cli::parse();
    // Needs no site.
    if let Command::LocaleExtract { source, output } = &cli.command {
        let pot = rupal_cli::catalog::extract(source.as_deref())?;
        match output {
            Some(path) => std::fs::write(path, pot)?,
            None => print!("{pot}"),
        }
        return Ok(());
    }
    let settings = load_settings(cli.settings.as_deref())?;
    if let Command::Serve {
        site_root,
        listen,
        debug_login,
        template_threads,
        extension_poll_ms,
    } = cli.command
    {
        if let Some(n) = template_threads {
            rupal_theme::set_template_thread_limit((n > 0).then_some(n));
        }
        return rupal_cli::serve(
            settings,
            site_root,
            &listen,
            debug_login,
            std::time::Duration::from_millis(extension_poll_ms),
        )
        .await;
    }
    if let Command::SiteInstall {
        profile,
        db_url,
        site_name,
        site_mail,
        account_name,
        account_pass,
        account_mail,
        drupal_defaults,
    } = cli.command
    {
        let conn = match db_url {
            Some(url) => rupal_database::Connection::connect(&url, Default::default()).await?,
            None => connect(&settings).await?,
        };
        let mut opts = rupal_installer::InstallOptions::new(&profile);
        let defaults = if drupal_defaults {
            rupal_installer::Defaults::Drupal
        } else {
            rupal_installer::Defaults::Rupal
        };
        opts.site_name =
            site_name.unwrap_or_else(|| rupal_installer::default_site_name(defaults).to_owned());
        opts.site_mail = site_mail;
        opts.account_name = account_name;
        opts.account_pass = account_pass;
        opts.account_mail = account_mail;
        opts.defaults = defaults;
        // `public://` for the file copies of hook_install() (media icons)
        // and of the demo content: only an explicit `file_public_path` (a
        // relative path is relative to the current folder).
        opts.public_files.clone_from(&settings.file_public_path);
        let report = rupal_installer::install(&conn, &opts).await?;
        let conn = std::sync::Arc::new(conn);
        if opts.defaults == rupal_installer::Defaults::Rupal
            && let Some(count) = rupal_cli::import_profile_content(
                &conn,
                &profile,
                &opts.langcode,
                opts.public_files.clone(),
            )
            .await?
        {
            println!(" [OK] {profile}: imported {count} demo content entities");
        }
        // install_finished(): drupal_flush_all_caches() rebuilds the menu
        // links. The router itself stays in memory.
        let site = rupal_http::HttpSite::boot(
            settings,
            std::sync::Arc::clone(&conn),
            rupal_http::SiteOptions::default(),
        )
        .await?;
        let menu_rows = site
            .rebuild_menu_tree()
            .await
            .map_err(|e| anyhow::anyhow!("menu_tree rebuild: {e}"))?;
        println!(" [OK] menu_tree: {menu_rows} links");
        println!(
            "[OK] Installed {profile}: {} modules ({}), themes {}, {} tables, {} config objects",
            report.modules.len(),
            report.modules.join(", "),
            report.themes.join(", "),
            report.tables.len(),
            report.config.len()
        );
        return Ok(());
    }
    let conn = connect(&settings).await?;
    if let Command::ImportPhpSite {
        dry_run,
        report,
        yes,
        keep_php_format,
        site_root,
        copy_files,
    } = cli.command
    {
        return import_php_site(
            &conn,
            &settings,
            cli.settings.as_deref(),
            ImportArgs {
                dry_run,
                report,
                yes,
                keep_php_format,
                site_root,
                copy_files,
            },
        )
        .await;
    }
    if let Command::ImportVerify {
        original,
        report,
        site_root,
        files,
    } = cli.command
    {
        return import_verify(
            &conn,
            &settings,
            cli.settings.as_deref(),
            &original,
            report,
            site_root,
            files,
        )
        .await;
    }
    match cli.command {
        Command::SiteInstall { .. }
        | Command::ImportPhpSite { .. }
        | Command::ImportVerify { .. } => {}
        Command::Serve { .. } | Command::LocaleExtract { .. } => {}
        Command::UpdatedbStatus { format } => {
            let site = update_site(conn, &settings);
            let registry = rupal_update::Registry::collect()?;
            let report = rupal_update::updatedb::status(&site, &registry).await?;
            for (module, warning) in &report.warnings {
                eprintln!(" [warning] {module}: {warning}");
            }
            if report.rows.is_empty() {
                println!(" [OK] No database updates required.");
            } else if format == "json" {
                println!("{}", rupal_update::updatedb::status_json(&report.rows));
            } else {
                print!("{}", rupal_update::updatedb::status_table(&report.rows));
            }
        }
        Command::Updatedb {
            no_cache_clear,
            force,
            yes: _,
        } => {
            let site = update_site(conn, &settings);
            let registry = rupal_update::Registry::collect()?;
            let options = rupal_update::updatedb::UpdateDbOptions {
                cache_clear: !no_cache_clear,
                force,
            };
            let report = rupal_update::updatedb::updatedb(&site, &registry, options).await?;
            if !report.status.rows.is_empty() {
                print!(
                    "{}",
                    rupal_update::updatedb::status_table(&report.status.rows)
                );
                println!();
            }
            for line in &report.log {
                match line.level {
                    "success" => println!(" [OK] {}", line.text),
                    level => println!(">  [{level}] {}", line.text),
                }
            }
            if !report.success {
                std::process::exit(1);
            }
        }
        Command::MigrateImport {
            ids,
            all,
            tag,
            limit,
            idlist,
            update,
            force,
            execute_dependencies,
            continue_on_failure,
            sync,
            site_root,
        } => {
            use rupal_cli::migrate::{MigrateCommand, run};
            let options = rupal_module_migrate::drush::ImportOptions {
                all,
                tag,
                limit,
                update,
                force,
                execute_dependencies,
                idlist,
                continue_on_failure,
                sync,
            };
            let code = run(
                conn,
                &settings,
                site_root,
                MigrateCommand::Import { ids, options },
            )
            .await?;
            std::process::exit(code);
        }
        Command::MigrateRollback {
            ids,
            all,
            tag,
            idlist,
            site_root,
        } => {
            use rupal_cli::migrate::{MigrateCommand, run};
            let command = MigrateCommand::Rollback {
                ids,
                all,
                tag,
                idlist,
            };
            std::process::exit(run(conn, &settings, site_root, command).await?);
        }
        Command::MigrateStatus {
            ids,
            tag,
            format,
            site_root,
        } => {
            use rupal_cli::migrate::{MigrateCommand, run};
            let command = MigrateCommand::Status { ids, tag, format };
            std::process::exit(run(conn, &settings, site_root, command).await?);
        }
        Command::MigrateMessages {
            id,
            idlist,
            format,
            site_root,
        } => {
            use rupal_cli::migrate::{MigrateCommand, run};
            let command = MigrateCommand::Messages { id, idlist, format };
            std::process::exit(run(conn, &settings, site_root, command).await?);
        }
        Command::MigrateResetStatus { id, site_root } => {
            use rupal_cli::migrate::{MigrateCommand, run};
            let command = MigrateCommand::ResetStatus { id };
            std::process::exit(run(conn, &settings, site_root, command).await?);
        }
        Command::MigrateStop { id, site_root } => {
            use rupal_cli::migrate::{MigrateCommand, run};
            let command = MigrateCommand::Stop { id };
            std::process::exit(run(conn, &settings, site_root, command).await?);
        }
        Command::ThemeEnable {
            theme,
            default,
            admin,
        } => {
            let options = rupal_cli::theme::EnableOptions { default, admin };
            rupal_cli::theme::enable(&conn, &theme, options).await?;
        }
        Command::PmInstall {
            modules,
            yes: _,
            site_root,
        } => {
            rupal_cli::pm::install(conn, settings, &modules, site_root).await?;
        }
        Command::PmUninstall {
            modules,
            yes: _,
            site_root,
        } => {
            rupal_cli::pm::uninstall(conn, settings, &modules, site_root).await?;
        }
        Command::Recipe {
            path,
            input,
            verbose,
            site_root,
        } => {
            rupal_cli::recipe::recipe(conn, settings, &path, &input, site_root, verbose > 0)
                .await?;
        }
        Command::LocaleImport {
            langcode,
            file,
            r#type,
            r#override,
            uri,
        } => {
            use rupal_module_locale::import;
            let data = std::fs::read(&file)?;
            if data.is_empty() {
                anyhow::bail!("File {} not found or empty.", file.display());
            }
            let conn = std::sync::Arc::new(conn);
            let mut options = import::ImportOptions::defaults(&conn, &langcode).await?;
            options.customized = match r#type.as_str() {
                "customized" => import::CUSTOMIZED,
                _ => import::NOT_CUSTOMIZED,
            };
            if let Some(o) = r#override {
                options.set_override(&o);
            }
            let source = import::LogSource {
                location: format!("{}/", uri.trim_end_matches('/')),
                ip: "127.0.0.1".into(),
                timestamp: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0)),
                uid: 0,
            };
            let mut manager = rupal_module_locale::config::LocaleConfigManager::load(&conn).await?;
            let report = import::import_po(
                &conn,
                &file.to_string_lossy(),
                data,
                &options,
                &source,
                Some(&mut manager),
            )
            .await?;
            import::config_batch(
                &conn,
                &mut manager,
                std::slice::from_ref(&langcode),
                &source,
            )
            .await?;
            println!(
                " [notice] Message: 1 translation file imported. {} translations were added, {} translations were updated and {} translations were removed.",
                report.additions, report.updates, report.deletes
            );
        }
        Command::NodeAccessRebuild => {
            let ext = rupal_cli::core_extension(&conn).await?;
            let boot =
                rupal_kernel::Kernel::boot_available(&ext, std::sync::Arc::new(settings.clone()))?;
            let snapshot = boot.kernel.snapshot();
            let conn = std::sync::Arc::new(conn);
            let n = rupal_module_node::updates::node_access_rebuild(&conn, Some(snapshot.hooks()))
                .await?;
            println!(" [OK] Content permissions have been rebuilt ({n} nodes with module grants).");
        }
        Command::Status => {
            let s = status(&settings, &conn).await?;
            println!(
                "Rupal version      : {}",
                rupal_kernel::version::RUPAL_VERSION
            );
            println!(
                "Drupal reference   : {}",
                rupal_kernel::version::DRUPAL_CORE_VERSION
            );
            println!("DB driver          : {:?}", s.driver);
            println!("DB name            : {}", s.database);
            println!("Site name          : {}", s.site_name.unwrap_or_default());
            println!("Install profile    : {}", s.profile.unwrap_or_default());
            println!(
                "Default theme      : {}",
                s.default_theme.unwrap_or_default()
            );
            println!("Admin theme        : {}", s.admin_theme.unwrap_or_default());
            println!("Enabled modules    : {}", s.modules.len());
            println!("Modules            : {}", s.modules.join(", "));
            println!("Enabled themes     : {}", s.themes.join(", "));
            let ext = rupal_cli::core_extension(&conn).await?;
            let boot =
                rupal_kernel::Kernel::boot_available(&ext, std::sync::Arc::new(settings.clone()))?;
            let total = ext.modules().len();
            println!(
                "Rupal kernel       : {} of {} enabled modules compiled in (snapshot generation {})",
                total - boot.missing.len(),
                total,
                boot.kernel.snapshot().generation()
            );
        }
        Command::SqlQuery { sql } => {
            for row in conn.fetch_all(&sql, &Default::default()).await? {
                let cells: Vec<String> = row
                    .to_strings()
                    .into_iter()
                    .map(|(_, v)| v.unwrap_or_else(|| "NULL".to_string()))
                    .collect();
                println!("{}", cells.join("\t"));
            }
        }
        Command::Cron { uri, site_root } => {
            let ext = rupal_cli::core_extension(&conn).await?;
            let settings = std::sync::Arc::new(settings.clone());
            let time: std::sync::Arc<dyn rupal_kernel::TimeInterface> =
                std::sync::Arc::new(rupal_kernel::ManualTime::new(
                    rupal_kernel::Clock::from_settings(settings.parity_clock).now(),
                ));
            let base_url = uri.trim_end_matches('/').to_owned();
            let ctx = rupal_cron::CronContext::new(
                std::sync::Arc::new(conn),
                settings,
                time,
                &ext,
                site_root,
                rupal_cron::CronRequest {
                    location: format!("{base_url}/"),
                    referer: String::new(),
                    ip: "127.0.0.1".into(),
                    base_url,
                },
            );
            if rupal_cron::Cron::run(&ctx).await? {
                println!(" [success] Cron run successful.");
            } else {
                anyhow::bail!("Cron run failed: cron is already running.");
            }
        }
        Command::CoreRoute { format } => {
            let site = rupal_http::HttpSite::boot(
                settings,
                std::sync::Arc::new(conn),
                rupal_http::SiteOptions::default(),
            )
            .await?;
            if format == "json" {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&rupal_cli::route::routes_json(&site))?
                );
            } else {
                print!("{}", rupal_cli::route::routes_table(&site));
            }
        }
        Command::CacheRebuild => {
            let tables = cache_rebuild(&conn).await?;
            println!(
                "[OK] Emptied {} tables: {}",
                tables.len(),
                tables.join(", ")
            );
            // drupal_flush_all_caches(): the router rebuild rebuilds the
            // menu links (`MenuLinkManager::rebuild()`). A site that does
            // not boot keeps its menu_tree (the caches are emptied).
            let conn = std::sync::Arc::new(conn);
            let site = rupal_http::HttpSite::boot(
                settings,
                std::sync::Arc::clone(&conn),
                rupal_http::SiteOptions::default(),
            )
            .await;
            match site {
                Ok(site) => match site.rebuild_menu_links().await {
                    Ok(c) => println!(
                        "[OK] menu_tree: {} added, {} updated, {} removed",
                        c.added, c.updated, c.removed
                    ),
                    Err(e) => println!("[warning] menu_tree not rebuilt: {e}"),
                },
                Err(e) => println!("[warning] menu_tree not rebuilt: the site does not boot: {e}"),
            }
        }
        Command::ConfigExport {
            destination,
            archive,
        } => {
            let active = rupal_config::DatabaseStorage::new(&conn);
            if let Some(file) = archive {
                let out = std::fs::File::create(&file)
                    .with_context(|| format!("create {}", file.display()))?;
                let n = rupal_config::archive::export_archive(&active, out).await?;
                println!("[OK] Exported {n} config objects to {}", file.display());
            } else if let Some(destination) = destination {
                let mut sync = rupal_config::FileStorage::new(destination.clone());
                let report = rupal_config::export(&active, &mut sync).await?;
                println!(
                    "[OK] Exported {} config objects to {}",
                    report.written.len(),
                    destination.display()
                );
            }
        }
        Command::ConfigImport {
            source,
            archive,
            data_only: false,
            site_root,
        } => {
            rupal_cli::config_sync::import(conn, settings, source, archive, site_root).await?;
        }
        Command::ConfigImport {
            source, archive, ..
        } => {
            let active = rupal_config::DatabaseStorage::new(&conn);
            let report = if let Some(file) = archive {
                let input = std::fs::File::open(&file)
                    .with_context(|| format!("open {}", file.display()))?;
                rupal_config::archive::import_archive(input, &active).await?
            } else {
                let source = source.context("--source or --archive is required")?;
                let sync = rupal_config::FileStorage::new(source);
                rupal_config::import(&sync, &active).await?
            };
            println!(
                "[OK] Import: {} written, {} deleted",
                report.written.len(),
                report.deleted.len()
            );
        }
        Command::ConfigGet { name } => match config_get(&conn, &name).await? {
            Some(v) => println!("{}", serde_json::to_string_pretty(&php_to_json(&v))?),
            None => anyhow::bail!("config {name} does not exist"),
        },
        Command::ConfigInspect {
            name,
            types,
            site_root,
        } => {
            let failed =
                rupal_cli::config_inspect(&conn, &site_root, name.as_deref(), types).await?;
            if failed {
                std::process::exit(1);
            }
        }
    }
    Ok(())
}

/// Options of `import:php-site`.
struct ImportArgs {
    dry_run: bool,
    report: Option<PathBuf>,
    yes: bool,
    keep_php_format: bool,
    site_root: Option<PathBuf>,
    copy_files: Option<PathBuf>,
}

async fn import_php_site(
    conn: &rupal_database::Connection,
    settings: &rupal_kernel::Settings,
    settings_file: Option<&std::path::Path>,
    args: ImportArgs,
) -> Result<()> {
    if args.copy_files.is_some() && args.dry_run {
        anyhow::bail!("--copy-files copies files: it does not run with --dry-run");
    }
    if !args.dry_run && !args.yes {
        anyhow::bail!(
            "import:php-site changes the database (one-way): run it on a copy \
             and pass --yes, or pass --dry-run for the report only"
        );
    }
    let ext = rupal_cli::core_extension(conn).await?;
    let boot = rupal_kernel::Kernel::boot_available(&ext, std::sync::Arc::new(settings.clone()))?;
    let missing: std::collections::BTreeSet<String> = boot.missing.into_iter().collect();
    let ported = |m: &str| !missing.contains(m);
    let app_root = args
        .site_root
        .clone()
        .or_else(|| settings_file.and_then(rupal_import::app_root_of));
    let inputs = rupal_import::Inputs {
        settings,
        settings_file,
        app_root,
        ported: &ported,
        rupal_version: rupal_kernel::version::RUPAL_VERSION,
    };
    let mut report = rupal_import::inspect(conn, &inputs).await?;
    if args.keep_php_format && report.themes.status == "planned" {
        // The theme step is one-way (PHP does not boot with Rupal's themes in
        // `core.extension`).
        report.themes.status = "skipped".to_string();
        report.themes.reason = "--keep-php-format: the PHP themes stay the site's themes; serve them with the PHP site's code as document root, or import without --keep-php-format".to_string();
    }
    if !args.dry_run {
        let options = rupal_import::ApplyOptions {
            convert: !args.keep_php_format,
        };
        let steps = rupal_import::apply(conn, &report, options).await?;
        let mut themes = report.themes.clone();
        report = rupal_import::inspect(conn, &inputs).await?;
        if themes.status == "planned" {
            themes.status = "applied".to_string();
        }
        if !themes.status.is_empty() {
            report.themes = themes;
            report
                .problems
                .retain(|p| p.item != "themes" && !p.item.starts_with("themes/"));
        }
        report.mode = "import".to_string();
        report.applied = steps;
        if let Some(dest) = &args.copy_files {
            let root = inputs.app_root.as_deref().ok_or_else(|| {
                anyhow::anyhow!("--copy-files needs the PHP site's site root: pass --site-root")
            })?;
            let copy =
                rupal_import::files::copy_files(conn, settings, settings_file, root, dest).await?;
            if !copy.problems.is_empty() {
                report.problem(
                    rupal_import::Severity::Warning,
                    "files",
                    format!(
                        "{} problems while copying the files (see file_copy)",
                        copy.problems.len()
                    ),
                );
            }
            println!(
                " [OK] copy files to {}: {} files ({} bytes), {} skipped, {} checksums equal, file_managed URIs resolved {}/{}, {} problems",
                copy.destination,
                copy.files,
                copy.bytes,
                copy.skipped,
                copy.checksum_equal,
                copy.managed_resolved,
                copy.managed,
                copy.problems.len()
            );
            report.file_copy = Some(copy);
        }
        // On Rupal's themes the site boots without the PHP site's code, as
        // `rupal serve` runs it after the import: an empty root.
        let rupal_themes =
            report.themes.status == "applied" || report.themes.status == "nothing to map";
        let site_code = if rupal_themes {
            Some(std::path::Path::new(""))
        } else {
            inputs.app_root.as_deref()
        };
        if let Some(root) = site_code {
            let checks = import_rebuild_check(settings, root).await;
            for (step, problem) in checks {
                if let Some(message) = problem {
                    report.problem(rupal_import::Severity::Warning, step.step.clone(), message);
                }
                report.applied.push(step);
            }
            report.sort_problems();
        }
    }
    if let Some(path) = &args.report {
        let text = if path.extension().is_some_and(|e| e == "json") {
            report.to_json()?
        } else {
            report.to_markdown()
        };
        std::fs::write(path, text).with_context(|| format!("write {}", path.display()))?;
    }
    let count = |s| report.problems.iter().filter(|p| p.severity == s).count();
    println!(
        " [{}] {} tables, {} collections; {} errors, {} warnings, {} notes{}",
        if args.dry_run { "dry-run" } else { "OK" },
        report.tables.len(),
        report.collections.len(),
        count(rupal_import::Severity::Error),
        count(rupal_import::Severity::Warning),
        count(rupal_import::Severity::Info),
        args.report
            .as_ref()
            .map(|p| format!("; report: {}", p.display()))
            .unwrap_or_default()
    );
    for p in report.errors() {
        println!(" [error] {}: {}", p.item, p.message);
    }
    for s in &report.applied {
        println!(" [OK] {}: {} rows ({})", s.step, s.rows, s.detail);
    }
    if report.errors().next().is_some() {
        std::process::exit(1);
    }
    Ok(())
}

/// `import:verify`: the zero data loss check of an import
/// (`rupal_import::verify`).
async fn import_verify(
    conn: &rupal_database::Connection,
    settings: &rupal_kernel::Settings,
    settings_file: Option<&std::path::Path>,
    original: &str,
    report: Option<PathBuf>,
    site_root: Option<PathBuf>,
    files: Option<PathBuf>,
) -> Result<()> {
    let prefix = settings.default_database()?.prefix.clone();
    let orig = rupal_database::Connection::connect(
        original,
        rupal_database::ConnectionOptions {
            prefix,
            max_connections: Some(2),
        },
    )
    .await
    .with_context(|| "connect to the original database")?;
    let mut result = rupal_import::verify::verify(&orig, conn).await?;
    if let Some(dest) = &files {
        let root = site_root
            .or_else(|| settings_file.and_then(rupal_import::app_root_of))
            .ok_or_else(|| {
                anyhow::anyhow!("--files needs the PHP site's site root: pass --site-root")
            })?;
        let (public, _) = rupal_import::files::public_files_of(settings, settings_file);
        result.files = Some(
            rupal_import::verify::verify_files(
                conn,
                &public,
                settings.file_private_path.as_deref(),
                &root,
                dest,
            )
            .await?,
        );
    }
    if let Some(path) = &report {
        let text = if path.extension().is_some_and(|e| e == "json") {
            serde_json::to_string_pretty(&result)?
        } else {
            result.to_markdown()
        };
        std::fs::write(path, text).with_context(|| format!("write {}", path.display()))?;
    }
    let t = &result.totals;
    println!(
        " [{}] {} rows in {} tables: {} equal, {} converted (lossless), {} emptied (rule), {} lost; {} added",
        if result.zero_loss() { "OK" } else { "error" },
        t.rows,
        result.tables.len(),
        t.equal,
        t.converted,
        t.emptied,
        t.lost,
        t.added
    );
    if let Some(f) = &result.files {
        println!(
            " [{}] files: {}/{} copied with an equal SHA-256 ({} missing, {} differ, {} not copied by rule); file_managed URIs resolved {}/{}",
            if f.complete() { "OK" } else { "error" },
            f.equal,
            f.files,
            f.missing.len(),
            f.differ.len(),
            f.not_copied,
            f.managed_resolved,
            f.managed
        );
    }
    for l in result.losses.iter().take(20) {
        println!(" [lost] {} {}: {}", l.table, l.row, l.reason);
    }
    if !result.zero_loss() {
        std::process::exit(1);
    }
    Ok(())
}

/// What Rupal rebuilds after the import, as `rupal
/// serve` does at boot. The route table, the theme
/// registries and the menu definitions are built in memory; the cache bins
/// fill on demand. The `menu_tree` rows are shared data that the import
/// keeps: Rupal's `MenuLinkManager::rebuild()` (what PHP's `drush cr` also
/// runs) is run in a transaction that is rolled back, and the report says
/// how many rows it would change (0: the stored tree is the one Rupal
/// builds). Each step comes with a problem message when it failed.
async fn import_rebuild_check(
    settings: &rupal_kernel::Settings,
    site_root: &std::path::Path,
) -> Vec<(rupal_import::StepReport, Option<String>)> {
    let step = |name: &str, rows: u64, detail: String| rupal_import::StepReport {
        step: name.to_string(),
        rows,
        detail,
    };
    let conn = match connect(settings).await {
        Ok(c) => std::sync::Arc::new(c),
        Err(e) => {
            let msg = format!("cannot connect: {e}");
            return vec![(step("rebuild: boot", 0, msg.clone()), Some(msg))];
        }
    };
    let site = match rupal_http::HttpSite::boot(
        settings.clone(),
        std::sync::Arc::clone(&conn),
        rupal_http::SiteOptions {
            site_root: (!site_root.as_os_str().is_empty()).then(|| site_root.to_path_buf()),
            ..rupal_http::SiteOptions::default()
        },
    )
    .await
    {
        Ok(s) => s,
        Err(e) => {
            let msg = format!("Rupal does not boot on the imported database: {e}");
            return vec![(step("rebuild: boot", 0, msg.clone()), Some(msg))];
        }
    };
    let mut out = Vec::new();
    let missing = site.missing_modules();
    out.push((
        step(
            "rebuild: route table (in memory)",
            site.routes().len() as u64,
            format!(
                "routes of {} enabled modules ({} without a module crate)",
                site.enabled_modules().len(),
                missing.len()
            ),
        ),
        None,
    ));
    let page_problem = site
        .page_error()
        .map(|e| format!("HTML pages are not rendered: {e}"))
        .or_else(|| {
            site.admin_page_error().map(|e| {
                format!("the admin theme did not boot (admin routes use the default theme): {e}")
            })
        });
    out.push((
        step(
            "rebuild: theme registries and page assembly (in memory)",
            0,
            page_problem
                .clone()
                .unwrap_or_else(|| "default and admin theme booted".to_string()),
        ),
        page_problem,
    ));
    let menu_problem = site
        .menu_error()
        .map(|e| format!("menu blocks, local tasks and actions are not served: {e}"));
    out.push((
        step(
            "rebuild: local tasks and actions (in memory)",
            0,
            menu_problem
                .clone()
                .unwrap_or_else(|| "definitions loaded".to_string()),
        ),
        menu_problem,
    ));
    // The menu tree: Rupal's rebuild, rolled back.
    let menu = async {
        let tx = conn
            .start_transaction(None)
            .await
            .map_err(|e| e.to_string())?;
        let counts = site.rebuild_menu_links().await;
        tx.rollback(&conn).await.map_err(|e| e.to_string())?;
        counts
    }
    .await;
    out.push(match menu {
        Ok(c) => {
            let changed = (c.added + c.updated + c.removed) as u64;
            let mut detail = format!(
                "Rupal's MenuLinkManager::rebuild() (rolled back) would add {}, update {} and remove {} rows",
                c.added, c.updated, c.removed
            );
            if !c.removed_ids.is_empty() {
                // For example `views_view:*` links: their deriver is not
                // ported.
                detail.push_str(&format!(" ({})", c.removed_ids.join(", ")));
            }
            let problem = (changed > 0).then(|| {
                format!("{detail}: the stored menu tree differs from the one Rupal builds (kept as it is)")
            });
            (step("rebuild: menu_tree check", changed, detail), problem)
        }
        Err(e) => {
            let msg = format!("Rupal cannot rebuild the menu tree (kept as it is): {e}");
            (step("rebuild: menu_tree check", 0, msg.clone()), Some(msg))
        }
    });
    out
}

fn update_site(
    conn: rupal_database::Connection,
    settings: &rupal_kernel::Settings,
) -> rupal_update::updatedb::Site {
    rupal_update::updatedb::Site {
        conn: std::sync::Arc::new(conn),
        settings: settings.clone(),
    }
}

#[cfg(all(test, not(feature = "drupal-themes")))]
mod tests {
    use super::*;

    /// `rupal serve` without `--site-root` serves the public files of `.`;
    /// before, it served none.
    #[test]
    fn serve_site_root_defaults_to_the_current_folder() {
        let cli = Cli::try_parse_from(["rupal", "serve"]).expect("parse");
        match cli.command {
            Command::Serve { site_root, .. } => {
                assert_eq!(site_root, Some(PathBuf::from(".")));
            }
            other => panic!("not serve: {other:?}"),
        }
    }
}
