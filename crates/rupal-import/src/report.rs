//! The import report: JSON (`serde`) and Markdown.

use crate::compare::Comparison;
use crate::rules::{Action, Class};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// How serious a problem is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// The import refuses to run.
    Error,
    /// The import runs; a person should check this.
    Warning,
    /// For the record.
    Info,
}

/// One problem: an item that the importer cannot convert, or a fact that a
/// person must check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// Severity.
    pub severity: Severity,
    /// The item (`table`, `table/collection/key`, `settings.php:12`, ...).
    pub item: String,
    /// What is wrong.
    pub message: String,
}

/// The site's settings as the importer read them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SourceReport {
    /// The settings file.
    pub settings_file: Option<String>,
    /// The Drupal root (the directory with `core/`), when known.
    pub app_root: Option<String>,
    /// Database driver, host and name (no password).
    pub database: String,
    /// Table prefix.
    pub prefix: String,
    /// A hash salt is set (its value is not reported).
    pub hash_salt_set: bool,
    /// Statements of `settings.php` that the reader did not run.
    pub skipped_statements: usize,
}

/// The Drupal version of the site.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct VersionReport {
    /// `\Drupal::VERSION` from `core/lib/Drupal.php` of the site's code.
    pub code_version: Option<String>,
    /// The schema version of the system module (`system.schema`).
    pub system_schema: Option<i64>,
    /// The version Rupal ports.
    pub rupal_reference: String,
    /// The site is a Drupal 12 site.
    pub supported: bool,
}

/// Enabled modules and themes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ModuleReport {
    /// The install profile.
    pub profile: Option<String>,
    /// Enabled modules (`core.extension`).
    pub enabled: Vec<String>,
    /// Enabled modules that Rupal compiles in.
    pub ported: Vec<String>,
    /// Enabled modules that Rupal does not port (their routes answer 501,
    /// their hooks do not run).
    pub unported: Vec<String>,
    /// Enabled themes.
    pub themes: Vec<String>,
}

/// One table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TableReport {
    /// Name without prefix.
    pub name: String,
    /// Class.
    pub class: Class,
    /// Action.
    pub action: Action,
    /// Rows.
    pub rows: u64,
    /// Rows the action changes or deletes.
    pub affected: u64,
    /// Details (formats of the rows).
    pub detail: String,
    /// Why.
    pub reason: String,
}

/// One collection of `key_value`, `key_value_expire` or one queue of `queue`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CollectionReport {
    /// `key_value`, `key_value_expire` or `queue`.
    pub table: String,
    /// The collection (queue name for `queue`).
    pub collection: String,
    /// Class.
    pub class: Class,
    /// Action.
    pub action: Action,
    /// Rows.
    pub rows: u64,
    /// Rows in JSON (Rupal format).
    pub json: u64,
    /// Rows in PHP `serialize()` format.
    pub php: u64,
    /// Rows in neither format.
    pub other: u64,
    /// Rows that Rupal's stores read.
    pub rupal_reads: u64,
    /// PHP rows with a lossless JSON form.
    pub convertible: u64,
    /// Rows the action changes or deletes.
    pub affected: u64,
    /// Rows that a key rule keeps as they are although the collection is
    /// converted (`rules::key_rule`: the PHP-format `state` boot keys).
    pub kept_by_key: u64,
    /// PHP classes in the values, with the number of rows.
    pub classes: BTreeMap<String, u64>,
    /// Why.
    pub reason: String,
}

/// The files of the site.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FileReport {
    /// The public files directory.
    pub public_path: Option<String>,
    /// It exists.
    pub public_exists: bool,
    /// The private files directory.
    pub private_path: Option<String>,
    /// It exists.
    pub private_exists: bool,
    /// Rows of `file_managed`.
    pub managed: u64,
    /// Rows by URI scheme.
    pub by_scheme: BTreeMap<String, u64>,
    /// `public://` and `private://` files that are missing on disk.
    pub missing: u64,
}

/// The installed entity and field definitions (`entity.definitions.installed`)
/// and storage schema (`entity.storage_schema.sql`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DefinitionsReport {
    /// Rows of `entity.definitions.installed`.
    pub rows: u64,
    /// Rows read into typed values (PHP with the class allowlist, or JSON).
    pub read: u64,
    /// Rows in Rupal's JSON format (after an import).
    pub json: u64,
    /// Content entity types.
    pub content_entity_types: u64,
    /// Config entity types.
    pub config_entity_types: u64,
    /// Base field storage definitions.
    pub base_field_storages: u64,
    /// `FieldStorageConfig` storage definitions.
    pub config_field_storages: u64,
    /// Rows of `entity.storage_schema.sql`.
    pub schema_rows: u64,
    /// Of them, read (PHP arrays or JSON).
    pub schema_read: u64,
    /// The comparison with Rupal's definitions.
    pub comparison: Comparison,
}

/// One file of a `--copy-files` run (only the ones with a problem are
/// listed; the counts cover all).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileProblem {
    /// The URI (`public://...`) or the path below the files directory.
    pub item: String,
    /// What is wrong.
    pub message: String,
}

/// The `--copy-files` step.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FileCopyReport {
    /// The destination Drupal root.
    pub destination: String,
    /// The copied directories (`public`, `private`) with source and target.
    pub directories: Vec<(String, String, String)>,
    /// Files copied.
    pub files: u64,
    /// Bytes copied.
    pub bytes: u64,
    /// Files skipped (`php/`: PHP's compiled Twig templates).
    pub skipped: u64,
    /// Files whose SHA-256 is equal in the source and the copy.
    pub checksum_equal: u64,
    /// SHA-256 of the list `<relative path> <sha256>` of all copied files,
    /// sorted (one value to compare two runs).
    pub manifest_sha256: String,
    /// `file_managed` rows whose URI resolves to a copied file.
    pub managed_resolved: u64,
    /// `file_managed` rows of the copied schemes.
    pub managed: u64,
    /// Problems (missing source, checksum differences, unresolved URIs).
    pub problems: Vec<FileProblem>,
}

/// One step of a non-dry-run import.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StepReport {
    /// The step.
    pub step: String,
    /// Rows changed or deleted.
    pub rows: u64,
    /// Details.
    pub detail: String,
}

/// The import report.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Report {
    /// `dry-run` or `import`.
    pub mode: String,
    /// The Rupal version that wrote the report.
    pub rupal_version: String,
    /// Settings.
    pub source: SourceReport,
    /// Version.
    pub drupal: VersionReport,
    /// Modules.
    pub modules: ModuleReport,
    /// Tables, by name.
    pub tables: Vec<TableReport>,
    /// Collections, by table and name.
    pub collections: Vec<CollectionReport>,
    /// Files.
    pub files: FileReport,
    /// Installed entity and field definitions.
    pub definitions: DefinitionsReport,
    /// The file copy (`--copy-files`).
    pub file_copy: Option<FileCopyReport>,
    /// The theme step: the PHP themes and block placements mapped to
    /// Rupal's themes.
    pub themes: crate::themes::ThemeMapping,
    /// Problems: errors first.
    pub problems: Vec<Problem>,
    /// The steps performed (non-dry-run).
    pub applied: Vec<StepReport>,
}

impl Report {
    /// The errors (the import refuses to run when there is one).
    pub fn errors(&self) -> impl Iterator<Item = &Problem> {
        self.problems
            .iter()
            .filter(|p| p.severity == Severity::Error)
    }

    /// Adds a problem.
    pub fn problem(
        &mut self,
        severity: Severity,
        item: impl Into<String>,
        message: impl Into<String>,
    ) {
        self.problems.push(Problem {
            severity,
            item: item.into(),
            message: message.into(),
        });
    }

    /// Sorts the problems: errors first, then by item.
    pub fn sort_problems(&mut self) {
        self.problems
            .sort_by(|a, b| (a.severity, &a.item).cmp(&(b.severity, &b.item)));
    }

    /// The report as pretty JSON.
    ///
    /// # Errors
    ///
    /// Never in practice (all fields serialize).
    pub fn to_json(&self) -> serde_json::Result<String> {
        serde_json::to_string_pretty(self)
    }

    /// What the import does not convert: the PHP-format rows
    /// that stay after the conversion and the emptied tables, one line per
    /// table or collection, with the rule. Rows that the import deletes or
    /// keeps on purpose are listed too, so that the list is complete: an
    /// empty list means every PHP value ends in Rupal's format.
    #[must_use]
    pub fn not_converted(&self) -> Vec<String> {
        let mut out = Vec::new();
        for t in &self.tables {
            if t.rows == 0 {
                continue;
            }
            match (t.class, t.action) {
                (Class::Unknown, _) => out.push(format!(
                    "table `{}`: {} rows kept as they are (not in the import rules)",
                    t.name, t.rows
                )),
                (Class::Unread, Action::Keep) => out.push(format!(
                    "table `{}`: {} rows kept as they are (Rupal does not read the table)",
                    t.name, t.rows
                )),
                (Class::Dropped, _) if t.affected > 0 => out.push(format!(
                    "table `{}`: {} rows deleted ({})",
                    t.name, t.affected, t.reason
                )),
                _ => {}
            }
        }
        for c in &self.collections {
            let what = format!("{} `{}`", c.table, c.collection);
            let left = c.php.saturating_sub(c.convertible);
            match (c.class, c.action) {
                (Class::Unknown, _) => out.push(format!(
                    "{what}: {} rows kept as they are (not in the import rules; {} PHP, {} read by Rupal)",
                    c.rows, c.php, c.rupal_reads
                )),
                (_, Action::ConvertToJson | Action::ConvertDefinitions) if left > 0 => {
                    out.push(format!(
                        "{what}: {left} of {} PHP rows kept in PHP format (not convertible{})",
                        c.php,
                        if c.classes.is_empty() {
                            String::new()
                        } else {
                            format!(
                                ": {}",
                                c.classes.keys().cloned().collect::<Vec<_>>().join(", ")
                            )
                        }
                    ));
                }
                (_, Action::ConvertTempstore) if left > 0 => out.push(format!(
                    "{what}: {left} PHP edit sessions deleted (PHP objects Rupal cannot resume)"
                )),
                (_, Action::Keep) if c.php > 0 => out.push(format!(
                    "{what}: {} rows kept in PHP format by rule ({} read by Rupal): {}",
                    c.php, c.rupal_reads, c.reason
                )),
                (_, Action::Empty | Action::EmptyOneWay | Action::DeletePhpRows) if c.affected > 0 => {
                    out.push(format!(
                        "{what}: {} rows deleted ({})",
                        c.affected, c.reason
                    ));
                }
                _ => {}
            }
            if c.kept_by_key > 0 && c.action != Action::Keep {
                out.push(format!(
                    "{what}: {} rows kept in PHP format by key (boot keys that Rupal writes in PHP format)",
                    c.kept_by_key
                ));
            }
        }
        let d = &self.definitions.comparison;
        if !d.mismatches.is_empty() || !d.not_in_rupal.is_empty() {
            out.push(format!(
                "installed definitions: {} differ from Rupal's and {} are not in Rupal (converted as they are; Rupal uses its own)",
                d.mismatches.len(),
                d.not_in_rupal.len()
            ));
        }
        if !self.modules.unported.is_empty() {
            out.push(format!(
                "modules without a module crate (their data is kept, their hooks do not run): {}",
                self.modules.unported.join(", ")
            ));
        }
        let m = &self.themes;
        if !m.themes_kept.is_empty() && m.status != "nothing to map" {
            let php_blocks: BTreeSet<&str> = m
                .blocks
                .iter()
                .filter(|b| !b.source.is_empty())
                .map(|b| b.source.as_str())
                .collect();
            out.push(format!(
                "themes {}: kept installed with their config ({} block placements, theme settings), not rendered by Rupal without the PHP site's code{}",
                m.themes_kept.join(", "),
                php_blocks.len(),
                if m.status == "skipped" {
                    format!(" ({})", m.reason)
                } else {
                    format!(
                        "; replaced by {}/{} (`system.theme`; the replaced values are in state `{}`)",
                        m.target_default,
                        m.target_admin,
                        crate::themes::ORIGINALS_STATE_KEY
                    )
                }
            ));
        }
        out
    }

    /// The report as Markdown.
    #[must_use]
    pub fn to_markdown(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "# PHP site import report ({})\n", self.mode);
        let _ = writeln!(s, "- Rupal: {}", self.rupal_version);
        let _ = writeln!(
            s,
            "- Settings: {} (skipped statements: {})",
            self.source.settings_file.as_deref().unwrap_or("-"),
            self.source.skipped_statements
        );
        let _ = writeln!(
            s,
            "- Database: {} (prefix `{}`), hash salt set: {}",
            self.source.database, self.source.prefix, self.source.hash_salt_set
        );
        let _ = writeln!(
            s,
            "- Drupal: code {}, system schema {}, Rupal reference {}, supported: {}",
            self.drupal.code_version.as_deref().unwrap_or("unknown"),
            self.drupal
                .system_schema
                .map_or_else(|| "unknown".to_string(), |v| v.to_string()),
            self.drupal.rupal_reference,
            self.drupal.supported
        );
        let _ = writeln!(
            s,
            "- Modules: {} enabled, {} ported, {} not ported{}",
            self.modules.enabled.len(),
            self.modules.ported.len(),
            self.modules.unported.len(),
            if self.modules.unported.is_empty() {
                String::new()
            } else {
                format!(" ({})", self.modules.unported.join(", "))
            }
        );
        let _ = writeln!(
            s,
            "- Files: {} managed, {} missing on disk; public {} ({}), private {} ({})",
            self.files.managed,
            self.files.missing,
            self.files.public_path.as_deref().unwrap_or("-"),
            if self.files.public_exists {
                "exists"
            } else {
                "missing"
            },
            self.files.private_path.as_deref().unwrap_or("-"),
            if self.files.private_exists {
                "exists"
            } else {
                "missing"
            },
        );
        let d = &self.definitions;
        let _ = writeln!(
            s,
            "- Entity definitions: {}/{} rows read ({} JSON): {} content and {} config entity types, {} base and {} configurable field storages; storage schema {}/{} rows read; compared with Rupal: {} entity types, {} field storages, {} schema rows, {} differences, {} not in Rupal",
            d.read,
            d.rows,
            d.json,
            d.content_entity_types,
            d.config_entity_types,
            d.base_field_storages,
            d.config_field_storages,
            d.schema_read,
            d.schema_rows,
            d.comparison.entity_types,
            d.comparison.field_storages,
            d.comparison.schema_rows,
            d.comparison.mismatches.len(),
            d.comparison.not_in_rupal.len(),
        );
        if let Some(c) = &self.file_copy {
            let _ = writeln!(
                s,
                "- File copy to {}: {} files ({} bytes), {} skipped, {} checksums equal, managed URIs resolved {}/{}, manifest sha256 {}, {} problems",
                c.destination,
                c.files,
                c.bytes,
                c.skipped,
                c.checksum_equal,
                c.managed_resolved,
                c.managed,
                c.manifest_sha256,
                c.problems.len()
            );
        }
        if !self.applied.is_empty() {
            let _ = writeln!(s, "\n## Steps performed\n");
            let _ = writeln!(s, "| Step | Rows | Detail |\n|---|---:|---|");
            for st in &self.applied {
                let _ = writeln!(s, "| {} | {} | {} |", st.step, st.rows, st.detail);
            }
        }
        let _ = writeln!(s, "\n## Problems ({})\n", self.problems.len());
        for p in &self.problems {
            let _ = writeln!(s, "- **{:?}** `{}`: {}", p.severity, p.item, p.message);
        }
        self.themes_markdown(&mut s);
        let not_converted = self.not_converted();
        let _ = writeln!(s, "\n## Not converted ({})\n", not_converted.len());
        for line in &not_converted {
            let _ = writeln!(s, "- {line}");
        }
        if !d.comparison.mismatches.is_empty() {
            let _ = writeln!(
                s,
                "\n## Installed definitions that differ from Rupal's ({})\n",
                d.comparison.mismatches.len()
            );
            for m in &d.comparison.mismatches {
                let _ = writeln!(s, "- {m}");
            }
        }
        let _ = writeln!(s, "\n## Tables ({})\n", self.tables.len());
        let _ = writeln!(
            s,
            "| Table | Class | Action | Rows | Affected | Detail |\n|---|---|---|---:|---:|---|"
        );
        for t in &self.tables {
            let _ = writeln!(
                s,
                "| `{}` | {} | {} | {} | {} | {} |",
                t.name,
                name(&t.class),
                name(&t.action),
                t.rows,
                t.affected,
                t.detail
            );
        }
        let _ = writeln!(s, "\n## Collections ({})\n", self.collections.len());
        let _ = writeln!(
            s,
            "| Table | Collection | Class | Action | Rows | JSON | PHP | Rupal reads | Convertible | Affected | Classes |\n|---|---|---|---|---:|---:|---:|---:|---:|---:|---|"
        );
        for c in &self.collections {
            let classes: Vec<String> = c
                .classes
                .iter()
                .map(|(k, n)| format!("{k} ({n})"))
                .collect();
            let _ = writeln!(
                s,
                "| {} | `{}` | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                c.table,
                c.collection,
                name(&c.class),
                name(&c.action),
                c.rows,
                c.json,
                c.php,
                c.rupal_reads,
                c.convertible,
                c.affected,
                classes.join(", ")
            );
        }
        s
    }
}

impl Report {
    fn themes_markdown(&self, s: &mut String) {
        let m = &self.themes;
        if m.status.is_empty() {
            return;
        }
        let _ = writeln!(s, "\n## Themes ({})\n", m.status);
        if !m.reason.is_empty() {
            let _ = writeln!(s, "- {}", m.reason);
        }
        let _ = writeln!(
            s,
            "- `system.theme`: default {} -> {}, admin {} -> {}",
            m.source_default,
            m.target_default,
            if m.source_admin.is_empty() {
                "(none)"
            } else {
                &m.source_admin
            },
            m.target_admin
        );
        if !m.themes_added.is_empty() {
            let _ = writeln!(s, "- Themes added: {}", m.themes_added.join(", "));
        }
        if !m.themes_kept.is_empty() {
            let _ = writeln!(s, "- PHP themes kept: {}", m.themes_kept.join(", "));
        }
        if let Some(logo) = &m.logo {
            let _ = writeln!(s, "- Custom logo: {logo} -> `system.theme.global:logo`");
        }
        if !m.unknown_regions.is_empty() {
            let _ = writeln!(
                s,
                "- Regions without an equivalent (blocks placed in `content`): {}",
                m.unknown_regions.join(", ")
            );
        }
        if m.blocks.is_empty() {
            return;
        }
        let _ = writeln!(
            s,
            "\n| PHP block | PHP region | Rupal block | Rupal region | Action | Plugin | Detail |\n|---|---|---|---|---|---|---|"
        );
        for b in &m.blocks {
            let _ = writeln!(
                s,
                "| {} | {} | `{}` | {} | {} | `{}` | {} |",
                if b.source.is_empty() {
                    "-".to_owned()
                } else {
                    format!("`{}`", b.source)
                },
                if b.source_region.is_empty() {
                    "-"
                } else {
                    &b.source_region
                },
                b.target,
                b.target_region,
                name(&b.action),
                b.plugin,
                b.detail
            );
        }
    }
}

fn name<T: Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|j| j.as_str().map(str::to_string))
        .unwrap_or_default()
}
