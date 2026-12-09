//! `inline_form_errors` (module): the definitions of Drupal 12.0.0-rc1 `core/modules/inline_form_errors`.

use crate::Val::Str;
use crate::{Extension, ExtensionKind, ExtensionPath, HelpHook};

pub(crate) const EXTENSION: Extension = Extension::new(
    "inline_form_errors",
    ExtensionKind::Module,
    ExtensionPath::Core("modules/inline_form_errors"),
    INFO,
)
.with_help(HelpHook::Class("InlineFormErrorsHooks"));

const INFO: crate::Pairs = &[
    ("type", Str("module")),
    ("name", Str("Inline Form Errors")),
    (
        "description",
        Str(
            "Places error messages adjacent to form inputs, for improved usability and accessibility.",
        ),
    ),
    ("version", Str("VERSION")),
    ("package", Str("Core")),
];
