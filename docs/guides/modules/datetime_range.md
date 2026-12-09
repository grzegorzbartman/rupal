# Module `datetime_range`

No crate: a framework module (`FRAMEWORK_MODULES` in `crates/rupal-installer/src/module_installer.rs`). Source:
`core/modules/datetime_range` of Drupal 12.0.0-rc1. Info: `crates/rupal-extension/src/defs/datetime_range.rs`;
config schema: `crates/rupal-config/src/schema/declared/datetime_range.rs`; removed
post updates: `crates/rupal-update/src/core_modules.rs`.

## Inventory of the PHP module

| Item | PHP | Rupal | Status |
|---|---|---|---|
| Install (`drush pm:install datetime_range`): `core.extension`, `system.schema`, `post_update` | `datetime_range.info.yml`, `.post_update.php` | `rupal pm:install datetime_range` | Done: = drush (`pm_datetime_range.sh`). |
| Field type `daterange` (`DateRangeItem`): properties `value`, `start_date`, `end_value`, `end_date`; columns `value`/`end_value` varchar 20, indexes; storage setting `datetime_type` (`datetime`, `date`, `allday`); `isEmpty()` | `src/Plugin/Field/FieldType/DateRangeItem.php` | `rupal-entity` `field_type.rs` (`FIELD_TYPES`), `save.rs` (`item_is_empty`); plugin line in `rupal-field` `field_types.rs` | Done (`field_types_parity.rs`). |
| `DateRangeItem::storageSettingsForm()` ("All Day") | same | `modules/field_ui/src/field_settings.rs` | Done. |
| `generateSampleValue()`, `onChange()` | same | none | Not ported (no sample values; computed dates are derived on read). |
| `DateRangeFieldItemList` (default value form, `processDefaultValue()`) | `DateRangeFieldItemList.php` | none | Not ported: "Set default value" answers 501 on save, as for every field type. |
| Widget `daterange_default` (`DateRangeDefaultWidget` + `DateRangeWidgetBase` + `DateTimeWidgetBase`): `formElement()`, `massageFormValues()`, `validateStartEnd()` | `src/Plugin/Field/FieldWidget/` | `rupal-field` `widget.rs` (`DateRangeDefault`), `rupal-form` `entity_elements.rs` (`DATERANGE_VALIDATE_START_END`, `#date_time_element` `none`) | Done. |
| Widget `daterange_datelist` | `DateRangeDatelistWidget.php` | `rupal-field` `widget.rs` (`DateRangeDatelist`), the `datelist` element `rupal-form` `datelist.rs`; settings form and summary in `modules/field_ui/src/plugin_settings.rs` | Done. |
| Formatters `daterange_default`, `daterange_plain`, `daterange_custom` (`DateTimeRangeTrait`: `from_to`, `separator`) and the datetime formatters they extend (`timezone_override`, `format_type`, `date_format`) | `src/Plugin/Field/FieldFormatter/`, `src/DateTimeRangeTrait.php` | `rupal-field` `formatter.rs` (`DateFormatter`); settings forms and summaries in `plugin_settings.rs` | Done. The `datetime_default`, `datetime_plain`, `datetime_custom` formatters of `datetime` fields render too. |
| `hook_field_views_data()` | `src/Hook/DatetimeRangeViewsHooks.php` | none | Not ported (the datetime Views handlers are not ported either). |
| `hook_help()` | `src/Hook/DatetimeRangeHooks.php` | `modules/system/src/datetime_help.rs` | Done (`datetime`'s too): golden `crates/rupal-cli/tests/help_texts_golden.rs`. |

## Behaviour notes

- Date-only ranges are stored as `Y-m-d`; the widget's elements use UTC, the computed dates are
  12:00:00 UTC (`setDefaultDateTime()`), so `<time datetime>` is `...T12:00:00Z`.
- All-day ranges are stored like date and time ranges: the start at 00:00:00 and the end at
  23:59:59 of the chosen days in the user's time zone, in UTC.
- The formatters format in the time zone override, else UTC for date-only fields, else the site's
  default time zone (PHP: the user's; equal when the user has the site's zone).
- The `datetime` widgets of `datetime` fields are ported (section below).

## The `datetime` widgets (module `datetime`)

`datetime` has no crate either: its field type is in `rupal-entity`/`rupal-field`, its widgets
in `rupal-field` `widget.rs`, its form elements in `rupal-form`.

| Item | PHP | Rupal | Status |
|---|---|---|---|
| Widget `datetime_default` (`DateTimeDefaultWidget` + `DateTimeWidgetBase`) | `core/modules/datetime/src/Plugin/Field/FieldWidget/` | `DateTimeDefault` | Done: a `datetime` element; date-only fields have no time element and carry the field's title and description, date and time fields a fieldset. |
| Widget `datetime_datelist` (`DateTimeDatelistWidget`) | same | `DateTimeDatelist`; settings form and summary in `modules/field_ui/src/plugin_settings.rs` | Done: a `datelist` element in a fieldset; `date_order` (YMD, MDY, DMY), `time_type` (24, 12 with `ampm`) and `increment` for date and time fields. |
| `massageFormValues()` | `DateTimeWidgetBase` | `massage_datetime_values()` | Done: UTC, `Y-m-d` or `Y-m-d\TH:i:s`. |
| `datelist` element (`Datelist`: value callback, `processDatelist()`, `validateDatelist()`, `incrementRound()`, `DateHelper` options) | `core/lib/Drupal/Core/Datetime/Element/Datelist.php` | `rupal-form` `datelist.rs` | Done; `#date_date_callbacks` answer 501 (none in core). |
| `datetime` element: year range check, parent title of messages (`getElementTitle()`) | `Datetime::validateDatetime()`, `DateElementBase` | `rupal-form` `entity_elements.rs`, `FormState::validation_parent_title` | Done. |
| Default value form (`DateTimeFieldItemList`) | `src/Plugin/Field/FieldType/DateTimeFieldItemList.php` | none | Not ported: "Set default value" answers 501 on save (all field types). |

Behaviour: the element time zone is UTC for date-only fields and the user's time zone
(`users_field_data.timezone`, else the site's) for the others; stored values are UTC. Messages:
"The %field date is invalid. Enter a date in the correct format.", "... Date should be in the
1900-2050 year range.", "The %field date is required.", "The %field date is incomplete." with
"A value must be selected for %part." per missing part, "Selected combination of day and month
is not valid.", "The %field date is invalid."; `%field` is the element's title, else its
parent's (the field label of a widget in a fieldset).

## Proof

- `crates/rupal-cli/tests/datetime_range.rs`: SQLite `standard`, `pm:install`, three fields on
  `article` through the Field UI (date, datetime, allday), display settings with the cog, node add
  and edit, the end-before-start error, the table rows and the rendered dates.
- `crates/rupal-installer/tests/fixtures/pm_datetime_range.sh golden|<rupal>|cleanup`: the
  install delta = drush (config 1/1, key_value 2/2).
- `parity/journeys/datetime_range/run.sh php <out>`, `run.sh rupal <out> <rupal> <port>`,
  `run.sh cleanup` (scratch databases `pm_drange_php`, `pm_drange_rj`): the same Field UI and
  node steps over HTTP on PHP and on Rupal (default build, Rupal's themes); `compare.py` compares
  the field and display config rows (decoded and serialized, UUIDs masked), `SHOW CREATE TABLE`
  and the rows of the dedicated tables (node IDs as positions, `revision_id` masked), the
  formatter texts, the error message and the requests with their status messages. Result
  2026-12-05: config 56/56 and 56/56, tables 84/84, texts 8/8, requests 30/30. The `dt-*` steps
 add the `datetime` widgets: the admin's time zone Europe/Berlin, five fields
  (`datetime_default` of a date and a datetime field, `datetime_datelist` of both, a
  `daterange_datelist`), the widgets and the cog of `dt_list` (DMY, 12 hour, 5 minutes) on
  Manage form display, the node form's controls and select options, six invalid submissions
  and their messages, add and edit. Result 2026-12-06 (all steps): config 164/164 and 164/164,
  tables 276/276, texts 14/14, requests 69/69.
- `crates/rupal-cli/tests/datetime_widgets.rs`: the same widgets on SQLite `standard` (controls,
  options, the error messages, the rows in UTC, the edit form's values).
