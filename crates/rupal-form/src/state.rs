//! `FormState` (`Drupal\Core\Form\FormState`): the state of one form across
//! build, process, validation and submission.

use crate::php::{self, implode_parents, key_str};
use rupal_component::nested_array;
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_routing::Url;

/// A response that a form handler set (`$form_state->setResponse()`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FormResponse {
    /// HTTP status.
    pub status: u16,
    /// The body (for example a bare HTML page).
    pub content: String,
    /// The `Location` header of a redirect.
    pub location: Option<String>,
    /// A file download (a `BinaryFileResponse`, `ExportForm::submitForm()`):
    /// its headers and bytes are sent as they are, instead of `content`.
    pub file: Option<FileDownload>,
}

/// The headers and bytes of a file that a submit handler sends
/// ([`FormResponse::file`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FileDownload {
    /// The headers (lower-case names), in order.
    pub headers: Vec<(String, String)>,
    /// The file's bytes.
    pub body: Vec<u8>,
}

impl FormResponse {
    /// A redirect (`RedirectResponse`) to the absolute URL `location`.
    #[must_use]
    pub fn redirect(status: u16, location: String) -> Self {
        Self {
            status,
            location: Some(location),
            ..Self::default()
        }
    }

    /// A `BinaryFileResponse` of a form submit (a POST) with
    /// `setContentDisposition('attachment', $filename)`: status 200, the
    /// content type, `Cache-Control: public` and `Last-Modified` (the
    /// constructor's defaults; `last_modified` is the file's time as an HTTP
    /// date), `Accept-Ranges: none` (`prepare()` for an unsafe method), the
    /// disposition (Symfony's `HeaderUtils::makeDisposition()` quotes a name
    /// with a character outside ``[-!#$%&'*+.^_`|~0-9A-Za-z]``) and the bytes.
    #[must_use]
    pub fn attachment(
        content_type: &str,
        filename: &str,
        last_modified: &str,
        body: Vec<u8>,
    ) -> Self {
        let token = filename
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-!#$%&'*+.^_`|~".contains(&b));
        let disposition = if token {
            format!("attachment; filename={filename}")
        } else {
            let quoted = filename.replace('\\', "\\\\").replace('"', "\\\"");
            format!("attachment; filename=\"{quoted}\"")
        };
        Self {
            status: 200,
            file: Some(FileDownload {
                headers: vec![
                    ("content-type".into(), content_type.into()),
                    ("cache-control".into(), "public".into()),
                    ("last-modified".into(), last_modified.into()),
                    ("content-disposition".into(), disposition),
                    ("accept-ranges".into(), "none".into()),
                ],
                body,
            }),
            ..Self::default()
        }
    }
}

/// `FormState`.
#[derive(Debug, Clone)]
pub struct FormState {
    /// `build_info`: `args`, `files`, `form_id`, `base_form_id`.
    pub build_info: PhpArray,
    /// `rebuild_info`.
    pub rebuild_info: PhpArray,
    /// `rebuild`.
    pub rebuild: bool,
    /// `invalidToken`.
    pub invalid_token: bool,
    /// `response`.
    pub response: Option<FormResponse>,
    /// `redirect`: the URL of `setRedirect()`; `None` is PHP `NULL`.
    pub redirect: Option<Url>,
    /// `no_redirect` (`disableRedirect()`).
    pub no_redirect: bool,
    /// `ignoreDestination`.
    pub ignore_destination: bool,
    /// `$request->query->set('destination', ...)` of a submit handler
    /// (`UserLoginForm` with a posted `destination`): replaces the request's
    /// `destination` query for the redirect.
    pub destination: Option<String>,
    /// `method`: the form method (`POST` or `GET`).
    pub method: String,
    /// `requestMethod`: the HTTP method of the request.
    pub request_method: String,
    /// `cache`.
    pub cache: bool,
    /// `no_cache`.
    pub no_cache: bool,
    /// `values`.
    pub values: PhpArray,
    /// `cleanValueKeys`.
    pub clean_value_keys: Vec<String>,
    /// `input` (`None`: not set yet).
    pub input: Option<PhpArray>,
    /// `always_process`.
    pub always_process: bool,
    /// `must_validate` (`setValidationEnforced()`).
    pub must_validate: bool,
    /// `programmed`.
    pub programmed: bool,
    /// `programmed_bypass_access_check`.
    pub programmed_bypass_access_check: bool,
    /// `process_input`.
    pub process_input: bool,
    /// `submitted`.
    pub submitted: bool,
    /// `executed`.
    pub executed: bool,
    /// `triggering_element`.
    pub triggering_element: Option<PhpArray>,
    /// `has_file_element`.
    pub has_file_element: bool,
    /// `groups`.
    pub groups: PhpArray,
    /// `storage` (`get()`/`set()`).
    pub storage: PhpArray,
    /// `buttons`.
    pub buttons: Vec<PhpArray>,
    /// `temporary`.
    pub temporary: PhpArray,
    /// `validation_complete`.
    pub validation_complete: bool,
    /// `errors`: element name (`a][b`) => message.
    pub errors: Vec<(String, Value)>,
    /// `limit_validation_errors` (`None` is PHP `NULL`).
    pub limit_validation_errors: Option<Vec<Vec<ArrayKey>>>,
    /// `validate_handlers`.
    pub validate_handlers: Vec<Value>,
    /// `submit_handlers`.
    pub submit_handlers: Vec<Value>,
    /// The static `FormState::$anyErrors` of PHP, per request here.
    pub any_errors: bool,
    /// The `#title` of the parent of the element whose `#element_validate`
    /// callbacks run (`DateElementBase::getElementTitle()` reads the parent
    /// in `$complete_form` by `#array_parents`; Rupal's validation walks
    /// the tree and keeps the parent's title here).
    pub validation_parent_title: Option<Value>,
}

impl Default for FormState {
    fn default() -> Self {
        let mut build_info = PhpArray::new();
        build_info.insert("args", Value::Array(PhpArray::new()));
        build_info.insert("files", Value::Array(PhpArray::new()));
        Self {
            build_info,
            rebuild_info: PhpArray::new(),
            rebuild: false,
            invalid_token: false,
            response: None,
            redirect: None,
            no_redirect: false,
            ignore_destination: false,
            destination: None,
            method: "POST".into(),
            request_method: "GET".into(),
            cache: false,
            no_cache: false,
            values: PhpArray::new(),
            clean_value_keys: ["form_id", "form_token", "form_build_id", "op"]
                .map(String::from)
                .to_vec(),
            input: None,
            always_process: false,
            must_validate: false,
            programmed: false,
            programmed_bypass_access_check: true,
            process_input: false,
            submitted: false,
            executed: false,
            triggering_element: None,
            has_file_element: false,
            groups: PhpArray::new(),
            storage: PhpArray::new(),
            buttons: Vec::new(),
            temporary: PhpArray::new(),
            validation_complete: false,
            errors: Vec::new(),
            limit_validation_errors: None,
            validate_handlers: Vec::new(),
            submit_handlers: Vec::new(),
            any_errors: false,
            validation_parent_title: None,
        }
    }
}

fn path(parents: &[ArrayKey]) -> Vec<ArrayKey> {
    parents.to_vec()
}

impl FormState {
    /// `new FormState()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `isMethodType($type)`.
    pub fn is_method_type(&self, t: &str) -> bool {
        self.method.eq_ignore_ascii_case(t)
    }

    /// `isRequestMethodSafe()`.
    pub fn is_request_method_safe(&self) -> bool {
        matches!(self.request_method.as_str(), "GET" | "HEAD")
    }

    /// `setCached()`: an error on a safe request method (PHP `LogicException`).
    pub fn set_cached(&mut self, cache: bool) -> Result<(), crate::FormError> {
        if cache && self.is_request_method_safe() {
            return Err(crate::FormError::Logic(format!(
                "Form state caching on {} requests is not allowed.",
                self.request_method
            )));
        }
        self.cache = cache;
        Ok(())
    }

    /// `isCached()`.
    pub fn is_cached(&self) -> bool {
        self.cache && !self.no_cache
    }

    /// `get($property)`.
    pub fn get(&self, key: &str) -> Option<&Value> {
        php::get(&self.storage, key)
    }

    /// `set($property, $value)`.
    pub fn set(&mut self, key: &str, value: Value) {
        php::set(&mut self.storage, key, value);
    }

    /// `getValue($key)` for a top-level key.
    pub fn get_value(&self, key: &str) -> Option<&Value> {
        php::get(&self.values, key)
    }

    /// `getValue($parents)`.
    pub fn get_value_at(&self, parents: &[ArrayKey]) -> Option<&Value> {
        let mut cur = &self.values;
        let (last, init) = parents.split_last()?;
        for k in init {
            match cur.get(k.clone()) {
                Some(Value::Array(a)) => cur = a,
                _ => return None,
            }
        }
        cur.get(last.clone())
    }

    /// `isValueEmpty($key)`.
    pub fn is_value_empty(&self, key: &str) -> bool {
        self.get_value(key)
            .is_none_or(rupal_render::markup::php_empty)
    }

    /// `setValue($key, $value)`.
    pub fn set_value(&mut self, key: &str, value: Value) {
        php::set(&mut self.values, key, value);
    }

    /// `setValueForElement($element, $value)`: at `#parents`.
    pub fn set_value_for_element(&mut self, element: &PhpArray, value: Value) {
        self.set_value_at(&php::parents(element), value);
    }

    /// `NestedArray::setValue($values, $parents, $value, TRUE)`.
    pub fn set_value_at(&mut self, parents: &[ArrayKey], value: Value) {
        let mut v = Value::Array(std::mem::take(&mut self.values));
        let _ = nested_array::set_value(&mut v, &path(parents), value, true);
        if let Value::Array(a) = v {
            self.values = a;
        }
    }

    /// `NestedArray::keyExists($values, $parents)`.
    pub fn value_key_exists(&self, parents: &[ArrayKey]) -> bool {
        nested_array::key_exists(&Value::Array(self.values.clone()), parents)
    }

    /// `NestedArray::getValue($input, $parents, $exists)`.
    pub fn input_at(&self, parents: &[ArrayKey]) -> Option<Value> {
        let input = Value::Array(self.input.clone().unwrap_or_default());
        if !nested_array::key_exists(&input, parents) {
            return None;
        }
        Some(
            nested_array::get_value(&input, parents)
                .cloned()
                .unwrap_or(Value::Null),
        )
    }

    /// `NestedArray::setValue($input, $parents, $value)`.
    pub fn set_input_at(&mut self, parents: &[ArrayKey], value: Value) {
        let mut v = Value::Array(self.input.take().unwrap_or_default());
        let _ = nested_array::set_value(&mut v, parents, value, false);
        if let Value::Array(a) = v {
            self.input = Some(a);
        }
    }

    /// `setErrorByName($name, $message)`: the first error of a name wins;
    /// `#limit_validation_errors` sections filter errors.
    pub fn set_error_by_name(
        &mut self,
        name: &str,
        message: Value,
    ) -> Result<(), crate::FormError> {
        if self.validation_complete {
            return Err(crate::FormError::Logic(
                "Form errors cannot be set after form validation has finished.".into(),
            ));
        }
        if self.errors.iter().any(|(n, _)| n == name) {
            return Ok(());
        }
        let mut record = true;
        if let Some(sections) = &self.limit_validation_errors {
            record = false;
            let parts: Vec<&str> = name.split("][").collect();
            for section in sections {
                let s: Vec<String> = section.iter().map(key_str).collect();
                if parts.len() >= s.len() && parts[..s.len()].iter().zip(&s).all(|(a, b)| *a == b) {
                    record = true;
                    break;
                }
            }
        }
        if record {
            self.errors.push((name.to_owned(), message));
            self.any_errors = true;
        }
        Ok(())
    }

    /// `setError($element, $message)`.
    pub fn set_error(
        &mut self,
        element: &PhpArray,
        message: Value,
    ) -> Result<(), crate::FormError> {
        self.set_error_by_name(&implode_parents(&php::parents(element)), message)
    }

    /// `getError($element)`: the error of the element or of a parent.
    pub fn get_error(&self, element: &PhpArray) -> Option<&Value> {
        let parents = php::parents(element);
        for i in 1..=parents.len() {
            let key = implode_parents(&parents[..i]);
            if let Some((_, m)) = self.errors.iter().find(|(n, _)| *n == key) {
                return Some(m);
            }
        }
        None
    }

    /// `clearErrors()`.
    pub fn clear_errors(&mut self) {
        self.errors.clear();
        self.any_errors = false;
    }

    /// `getRedirect()`: `None` for programmed or rebuilt forms and with
    /// `disableRedirect()`; `Some(None)` is PHP `NULL` (redirect to the
    /// current page).
    pub fn get_redirect(&self) -> Option<Option<&Url>> {
        if self.programmed || self.rebuild || self.no_redirect {
            return None;
        }
        Some(self.redirect.as_ref())
    }

    /// `setRedirect($route_name, $route_parameters)`.
    pub fn set_redirect(&mut self, route: &str, params: PhpArray) {
        self.redirect = Some(Url::from_route(route, params, PhpArray::new()));
    }

    /// `getCacheableArray()` in Rust format (JSON-safe PHP array).
    pub fn cacheable_array(&self) -> PhpArray {
        let mut a = PhpArray::new();
        let mut build_info = self.build_info.clone();
        build_info.remove("callback_object");
        a.insert("build_info", Value::Array(build_info));
        a.insert("response", Value::Null);
        a.insert("programmed", Value::Bool(self.programmed));
        a.insert(
            "programmed_bypass_access_check",
            Value::Bool(self.programmed_bypass_access_check),
        );
        a.insert("process_input", Value::Bool(self.process_input));
        a.insert(
            "has_file_element",
            if self.has_file_element {
                Value::Bool(true)
            } else {
                Value::Null
            },
        );
        a.insert("storage", Value::Array(self.storage.clone()));
        a.insert("cache", Value::Bool(self.cache));
        a.insert(
            "no_cache",
            if self.no_cache {
                Value::Bool(true)
            } else {
                Value::Null
            },
        );
        a
    }

    /// `setFormState($additions)` for the keys of [`Self::cacheable_array`].
    pub fn restore_cacheable(&mut self, a: &PhpArray) {
        if let Some(Value::Array(b)) = php::get(a, "build_info") {
            for (k, v) in b.iter() {
                self.build_info.insert(k.clone(), v.clone());
            }
        }
        let flag = |k: &str| php::truthy(a, k);
        self.programmed = flag("programmed");
        self.programmed_bypass_access_check = flag("programmed_bypass_access_check");
        self.process_input = flag("process_input");
        self.has_file_element = flag("has_file_element");
        self.storage = php::arr(a, "storage");
        self.cache = flag("cache");
        self.no_cache = flag("no_cache");
    }

    /// The form ID (`build_info['form_id']`).
    pub fn form_id(&self) -> String {
        php::str_of(&self.build_info, "form_id")
    }

    /// The errors as a PHP array (name => message).
    pub fn errors_array(&self) -> PhpArray {
        let mut a = PhpArray::new();
        for (k, v) in &self.errors {
            a.insert(ArrayKey::php(k.as_bytes()), v.clone());
        }
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attachment_headers_like_binary_file_response() {
        let r = FormResponse::attachment(
            "application/octet-stream",
            "es.po",
            "Thu, 01 Jan 2026 00:00:00 GMT",
            b"msgid".to_vec(),
        );
        assert_eq!(r.status, 200);
        let file = r.file.unwrap_or_default();
        assert_eq!(file.body, b"msgid");
        let header = |n: &str| {
            file.headers
                .iter()
                .find(|(k, _)| k == n)
                .map(|(_, v)| v.clone())
        };
        assert_eq!(
            header("content-disposition").as_deref(),
            Some("attachment; filename=es.po")
        );
        assert_eq!(header("cache-control").as_deref(), Some("public"));
        assert_eq!(header("accept-ranges").as_deref(), Some("none"));
        // HeaderUtils::makeDisposition() quotes a name that is not a token.
        let quoted = FormResponse::attachment("text/plain", "a b\".po", "", Vec::new());
        assert_eq!(
            quoted.file.unwrap_or_default().headers[3].1,
            "attachment; filename=\"a b\\\".po\""
        );
    }
}
