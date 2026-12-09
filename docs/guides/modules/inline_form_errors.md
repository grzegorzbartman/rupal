# inline_form_errors

Crate `modules/inline_form_errors` (`rupal-module-inline-form-errors`), linked into rupal-cli.
PHP: `core/modules/inline_form_errors/src/{FormErrorHandler.php,RenderElementHelper.php,
InlineFormErrorsServiceProvider.php,Hook/*.php}`.

## What is ported

| Part | Rust | Notes |
|---|---|---|
| `InlineFormErrorsServiceProvider` (replaces the `form_error_handler` class) | `rupal_form::error_handler::DisplayErrorMessages` | a hook that `FormBuilder` calls instead of core's `displayErrorMessages()` when an enabled module implements it (the first one, like a replaced service class); `setElementErrorsFromFormState()` runs after it either way |
| `FormErrorHandler::displayErrorMessages()` | `display_error_messages()` | `getElementByName()`, `getElementTitle()` (`element_by_name()`, `element_title()`), `Element::isVisibleElement()` (`rupal_form::error_handler::is_visible_element()`); errors of elements with `#error_no_message` are dropped; a visible element with a title and an `#id` becomes a link, every other error stays a plain message (added first); the summary message last |
| `inline_form_errors_summary` | `summary_markup()` | the plural heading `<span>@count error(s) have been found:</span>` (`formatPlural()`, translatable) and the comma list of links, PHP's markup with its default admin theme. Built in Rust: Rupal's form validation is synchronous and has no renderer, so there is no Jinja template for this hook |
| `RenderElementHelper::processElement()` | `mark_error_no_message()` | a form with `#disable_inline_form_errors`: every element with a `#type` gets `#error_no_message`, the messages are core's |
| `preprocessFormElement()`, `preprocessDetails()`, `preprocessFieldset()`, `preprocessDatetimeWrapper()` | `inline_form_errors_preprocess_<hook>` (`RegisterPreprocess`) | `errors` = `#errors` unless `#error_no_message`; Rupal's templates `form-element`, `details`, `fieldset`, `datetime-wrapper` (`themes/rupal_base`) print it as `<div class="r-form-item__error" role="alert">` |
| `hook_help()` | `help()` | `help.page.inline_form_errors` |

No config, no schema, no tables: the install writes `core.extension` and `system.schema`
(8000) only.

## Proofs

- `cargo test -p rupal-module-inline-form-errors`: the summary markup against PHP's (the message
  of the node form on the PHP scratch site `pm-sys-php`), element lookup and title, the
  preprocess.
- `crates/rupal-cli/tests/inline_form_errors_syslog.rs`: on a SQLite `standard` site, the article
  form with an empty title before the install (a plain message, no inline error) and after
  `rupal pm:install inline_form_errors syslog` (the summary byte-equal to PHP's message markup, the
  error printed once, next to the field).
- `crates/rupal-installer/tests/fixtures/pm_syslog_ife.sh`: `pm:install inline_form_errors` = drush.

## Differences

- The summary is in PHP's admin theme markup (`item-list--comma-list`), styled by
  `rupal_admin`'s `pages.css`; Rupal's front-end theme has no comma list rule.
- The theme hook `inline_form_errors_summary` and its `__FORM_ID` suggestion are not registered.
