//! `FormErrorHandler::displayErrorMessages()` as a replaceable step
//! (the `form_error_handler` service that inline_form_errors overrides in
//! its service provider).
//!
//! [`FormBuilder`](crate::FormBuilder) calls the first implementation of
//! [`DisplayErrorMessages`] of an enabled module when the form has errors;
//! without one it runs [`display_error_messages`] (core: every error as an
//! `error` message). `setElementErrorsFromFormState()` runs after it in both
//! cases (`#errors`, `#children_errors`).

use rupal_php_compat::{PhpArray, Value};

use crate::builder::FormContext;
use crate::state::FormState;

/// What a replacement of `displayErrorMessages()` gets (`$form`,
/// `$form_state` and the form services: the messenger, the hook registry).
/// `form` is mutable: inline_form_errors marks the elements of a form with
/// `#disable_inline_form_errors` (its `processElement()`).
pub struct FormErrorArgs<'a> {
    /// `$form`.
    pub form: &'a mut PhpArray,
    /// `$form_state`.
    pub state: &'a FormState,
    /// The form services of the request.
    pub ctx: &'a FormContext,
}

impl std::fmt::Debug for FormErrorArgs<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FormErrorArgs")
            .field("errors", &self.state.errors.len())
            .finish_non_exhaustive()
    }
}

rupal_hook::declare_hook! {
    /// Rupal: the `form_error_handler` service override of a module
    /// (inline_form_errors' `FormErrorHandler::displayErrorMessages()`).
    /// Only the first implementation of the enabled modules runs, like a
    /// service class replaced by a service provider.
    pub struct DisplayErrorMessages: "rupal_form_display_error_messages" {
        context<'a> = FormErrorArgs<'a>;
        output = ();
    }
}

/// Core `FormErrorHandler::displayErrorMessages()`: each error as an
/// `error` message, in the order they were set.
pub fn display_error_messages(ctx: &FormContext, state: &FormState) {
    for (_, message) in &state.errors {
        ctx.messenger.add_message(message.clone(), "error");
    }
}

/// `displayErrorMessages()` of the `form_error_handler` of the request:
/// a module's replacement ([`DisplayErrorMessages`]) or the core one.
pub(crate) fn handle(form: &mut PhpArray, state: &FormState, ctx: &FormContext) {
    let replacement = ctx.hooks.as_ref().and_then(|snapshot| {
        snapshot
            .hooks()
            .implementations::<DisplayErrorMessages>()
            .next()
            .map(|imp| imp.callback)
    });
    match replacement {
        Some(callback) => callback(&mut FormErrorArgs { form, state, ctx }),
        None => display_error_messages(ctx, state),
    }
}

/// `Element::isVisibleElement()`: not `value`, `hidden` or `token`, and
/// `#access` unset or `TRUE`.
#[must_use]
pub fn is_visible_element(element: &PhpArray) -> bool {
    let hidden_type = matches!(
        element.get("#type").and_then(Value::as_str),
        Some("value" | "hidden" | "token")
    );
    let access = match element.get("#access") {
        None => true,
        Some(v) => matches!(v, Value::Bool(true)),
    };
    !hidden_type && access
}
