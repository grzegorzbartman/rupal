//! Callbacks of the core form element types (`Drupal\Core\Render\Element\*`):
//! `#process`, `#value_callback`, `#element_validate` and `#pre_render`.
//!
//! Process and value callbacks are registered in [`FormCallbacks`] as
//! `core::<Class>::<method>` or `core::<method>` (resolved for every class
//! name in the core element namespace). Pre-render callbacks are registered in
//! the renderer's [`CallbackRegistry`] under each name the element info uses.

use crate::builder::{BuildContext, FormCallbacks, Input, add_defaults};
use crate::php::{self, get, isset, set, t, to_str, truthy};
use crate::state::FormState;
use crate::{FormError, Result};
use rupal_php_compat::{ArrayKey, PhpArray, Value};
use rupal_render::markup::php_empty;
use rupal_render::{CallbackRegistry, Element, RenderError};

/// `FormBuilder::$safeCoreValueCallables`.
const SAFE_VALUE_CALLBACKS: [&str; 22] = [
    "Checkbox",
    "Checkboxes",
    "Email",
    "FormElementBase",
    "MachineName",
    "Number",
    "PathElement",
    "Password",
    "PasswordConfirm",
    "Radio",
    "Radios",
    "Range",
    "Search",
    "Select",
    "Tableselect",
    "Table",
    "Tel",
    "Textarea",
    "Textfield",
    "Token",
    "Url",
    "Weight",
];

/// `valueCallableIsSafe()`.
pub fn is_safe_value_callback(name: &str) -> bool {
    name.strip_prefix("Drupal\\Core\\Render\\Element\\")
        .and_then(|l| l.strip_suffix("::valueCallback"))
        .is_some_and(|c| SAFE_VALUE_CALLBACKS.contains(&c))
}

fn scalar(v: &Value) -> bool {
    matches!(
        v,
        Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::String(_)
    ) || rupal_render::markup::value_as_markup(v).is_some()
}

fn string_input(input: &Input) -> Option<Value> {
    match input {
        Input::Value(v) if !matches!(v, Value::Null) => Some(if scalar(v) {
            Value::str(&to_str(v))
        } else {
            Value::str("")
        }),
        _ => None,
    }
}

/// Registers the core process, value and validate callbacks.
pub fn register(c: &mut FormCallbacks) {
    // Value callbacks.
    c.value("core::valueCallback", |_, _, _| None);
    // `File::valueCallback()`: the uploaded file is read by the form that
    // owns the element (`ControllerRequest::files`); the value is NULL.
    c.value("core::File::valueCallback", |_, _, _| None);
    // `ImageButton::valueCallback()`: browsers send `name.x`/`name.y`
    // (`name_x` in the input) instead of the name.
    c.value("core::ImageButton::valueCallback", |el, input, state| {
        let Input::Value(v) = input else {
            return None;
        };
        let return_value = get(el, "#return_value").cloned().unwrap_or(Value::Null);
        if !rupal_render::markup::php_empty(v) {
            return Some(return_value);
        }
        let mut current = Value::Array(state.input.clone().unwrap_or_default());
        for part in php::str_of(el, "#name").split('[') {
            let part = part.strip_suffix(']').unwrap_or(part);
            let Value::Array(a) = &current else {
                return None;
            };
            // `isset()`: the builder has set the missing input to NULL.
            match a.get(part).filter(|v| !matches!(v, Value::Null)) {
                Some(next) => current = next.clone(),
                None => {
                    return a
                        .contains_key(format!("{part}_x").as_str())
                        .then_some(return_value);
                }
            }
        }
        Some(return_value)
    });
    c.value(
        "core::Textfield::valueCallback",
        |_, input, _| match input {
            Input::Value(v) if !matches!(v, Value::Null) => {
                let s = if scalar(v) { to_str(v) } else { String::new() };
                Some(Value::str(&s.replace(['\r', '\n'], "")))
            }
            _ => None,
        },
    );
    for class in ["Password", "Textarea", "Token", "MachineName"] {
        c.value(&format!("core::{class}::valueCallback"), |_, input, _| {
            string_input(input)
        });
    }
    c.value(
        "core::Checkbox::valueCallback",
        |el, input, _| match input {
            Input::None => Some(
                get(el, "#default_value")
                    .filter(|v| !matches!(v, Value::Null))
                    .cloned()
                    .unwrap_or(Value::Int(0)),
            ),
            Input::Value(Value::Null) => Some(Value::Int(0)),
            Input::Value(_) => Some(get(el, "#return_value").cloned().unwrap_or(Value::Null)),
        },
    );
    c.value(
        "core::Checkboxes::valueCallback",
        |el, input, _| match input {
            Input::None => {
                php::set_default(el, "#default_value", Value::Array(PhpArray::new()));
                let mut out = PhpArray::new();
                if let Some(Value::Array(d)) = get(el, "#default_value") {
                    for (_, k) in d.iter() {
                        out.insert(php::value_key(k), k.clone());
                    }
                }
                Some(Value::Array(out))
            }
            Input::Value(Value::Array(input)) => {
                let mut input = input.clone();
                input.retain(|_, v| !matches!(v, Value::Null));
                if let Some(Value::Array(d)) = get(el, "#default_value") {
                    for (_, k) in d.iter() {
                        let key = php::value_key(k);
                        if let Some(Value::Array(child)) = el.get(key.clone())
                            && truthy(child, "#disabled")
                        {
                            input.insert(key, k.clone());
                        }
                    }
                }
                let mut out = PhpArray::new();
                for (_, v) in input.iter() {
                    out.insert(php::value_key(v), v.clone());
                }
                Some(Value::Array(out))
            }
            Input::Value(_) => Some(Value::Array(PhpArray::new())),
        },
    );
    // Tableselect::valueCallback() (multiple): the keys of the default
    // value, or the input as `array_combine($input, $input)`.
    c.value(
        "core::Tableselect::valueCallback",
        |el, input, _| match input {
            Input::None => {
                let mut out = PhpArray::new();
                if let Some(Value::Array(d)) = get(el, "#default_value") {
                    for (k, flag) in d.iter() {
                        if rupal_render::markup::php_empty(flag) {
                            continue;
                        }
                        out.insert(k.clone(), php::key_value(k));
                    }
                }
                Some(Value::Array(out))
            }
            Input::Value(Value::Array(input)) => {
                let mut out = PhpArray::new();
                for (_, v) in input.iter() {
                    out.insert(php::value_key(v), v.clone());
                }
                Some(Value::Array(out))
            }
            Input::Value(_) => Some(Value::Array(PhpArray::new())),
        },
    );
    c.value("core::Radios::valueCallback", |el, input, _| match input {
        Input::Value(v) => {
            if matches!(v, Value::Null) && truthy(el, "#default_value") {
                set(el, "#needs_validation", Value::Bool(true));
            }
            Some(v.clone())
        }
        Input::None => {
            let v = get(el, "#default_value")
                .filter(|v| !matches!(v, Value::Null))
                .cloned();
            if v.is_none() {
                set(el, "#has_garbage_value", Value::Bool(true));
            }
            v
        }
    });
    c.value("core::Select::valueCallback", |el, input, _| match input {
        Input::None => None,
        Input::Value(v) => {
            if truthy(el, "#multiple") {
                if !truthy(el, "#disabled") {
                    let mut out = PhpArray::new();
                    if let Value::Array(a) = v {
                        for (_, x) in a.iter() {
                            out.insert(php::value_key(x), x.clone());
                        }
                    }
                    Some(Value::Array(out))
                } else {
                    Some(match get(el, "#default_value") {
                        Some(Value::Array(d)) => Value::Array(d.clone()),
                        _ => Value::Array(PhpArray::new()),
                    })
                }
            } else if let Some(empty) =
                get(el, "#empty_value").filter(|e| !matches!(e, Value::Null))
                && matches!(v, Value::String(_))
                && to_str(v) == to_str(empty)
            {
                Some(empty.clone())
            } else {
                Some(v.clone())
            }
        }
    });
    c.value("core::PasswordConfirm::valueCallback", |el, input, _| {
        let mut value = PhpArray::new();
        value.insert("pass1", Value::str(""));
        value.insert("pass2", Value::str(""));
        match input {
            Input::None => {
                let mut d = php::arr(el, "#default_value");
                add_defaults(&mut d, &value);
                Some(Value::Array(d))
            }
            Input::Value(v) => {
                if let Value::Array(i) = v {
                    for k in ["pass1", "pass2"] {
                        if let Some(x) = get(i, k).filter(|x| scalar(x)) {
                            value.insert(k, Value::str(&to_str(x)));
                        }
                    }
                }
                Some(Value::Array(value))
            }
        }
    });

    // Process callbacks.
    // FormElementBase::processAutocomplete(): a routed autocomplete path.
    // The route access check is the caller's: `#rupal_autocomplete_access`
    // FALSE leaves the attributes out (the form builder has no access
    // manager); a route the generator does not know adds nothing.
    c.process("core::processAutocomplete", |mut el, _, build| {
        let Some(route) = get(&el, "#autocomplete_route_name")
            .filter(|r| !php_empty(r))
            .map(to_str)
        else {
            return Ok(el);
        };
        if get(&el, "#rupal_autocomplete_access").is_some_and(php_empty) {
            return Ok(el);
        }
        let parameters = match get(&el, "#autocomplete_route_parameters") {
            Some(Value::Array(p)) => p.clone(),
            _ => PhpArray::new(),
        };
        let mut options = PhpArray::new();
        if let Some(q) = get(&el, "#autocomplete_query_parameters").filter(|q| !php_empty(q)) {
            options.insert("query", q.clone());
        }
        let Some(path) = build
            .url
            .generate(&rupal_routing::Url::from_route(&route, parameters, options))
        else {
            return Ok(el);
        };
        php::push(
            php::arr_mut(&mut el, "#attributes"),
            "class",
            Value::str("form-autocomplete"),
        );
        php::push(
            php::arr_mut(&mut el, "#attached"),
            "library",
            Value::str(rupal_template::library_map::core::DRUPAL_AUTOCOMPLETE),
        );
        php::arr_mut(&mut el, "#attributes").insert("data-autocomplete-path", Value::str(&path));
        Ok(el)
    });
    c.process("core::processAjaxForm", |mut el, _, build| {
        crate::ajax::pre_render_ajax_form_with(&mut el, &build.request, Some(&build.url));
        Ok(el)
    });
    // `File::processFile()`.
    c.process("core::File::processFile", |mut el, _, _| {
        if truthy(&el, "#multiple") {
            php::arr_mut(&mut el, "#attributes").insert("multiple", Value::str("multiple"));
            let name = format!("{}[]", php::str_of(&el, "#name"));
            set(&mut el, "#name", Value::str(&name));
        }
        Ok(el)
    });
    c.process("core::processPattern", |mut el, _, _| {
        if let Some(p) = get(&el, "#pattern").cloned()
            && !isset(&php::arr(&el, "#attributes"), "pattern")
        {
            php::arr_mut(&mut el, "#attributes").insert("pattern", p);
            let cb = format!("{}::validatePattern", class_of(&el));
            php::push(&mut el, "#element_validate", Value::str(&cb));
        }
        Ok(el)
    });
    c.process("core::processGroup", |mut el, state, build| {
        let parents = php::implode_parents(&php::parents(&el));
        let g = php::arr_mut(&mut state.groups, &parents);
        g.insert("#group_exists", Value::Bool(true));
        if let Some(group) = get(&el, "#group").map(to_str) {
            php::arr_mut(&mut state.groups, &group).push(Value::Array(el.clone()));
        }
        set(&mut el, "#groups", Value::Array(state.groups.clone()));
        let ap: Vec<ArrayKey> = php::arr(&el, "#array_parents")
            .iter()
            .map(|(_, v)| php::value_key(v))
            .collect();
        build.group_refs.push(ap);
        Ok(el)
    });
    c.process("core::processButton", |mut el, _, _| {
        if get(&el, "#limit_validation_errors").is_some_and(|v| !matches!(v, Value::Bool(false))) {
            php::arr_mut(&mut el, "#attributes")
                .insert("formnovalidate", Value::str("formnovalidate"));
        }
        Ok(el)
    });
    c.process("core::processActions", |mut el, _, _| {
        php::push(
            php::arr_mut(&mut el, "#attributes"),
            "class",
            Value::str("form-actions"),
        );
        Ok(el)
    });
    // Called as a #process callback by the actions element: no element has
    // #dropbutton here, so the element is unchanged.
    c.process("core::preRenderActionsDropbutton", |el, _, _| Ok(el));
    c.process("core::processContainer", |mut el, _, build| {
        if !isset(&el, "#id") {
            let p = php::parents(&el)
                .iter()
                .map(php::key_str)
                .collect::<Vec<_>>()
                .join("-");
            let id = build.ids.get_unique_id(&format!("{p}-wrapper"));
            set(&mut el, "#id", Value::str(&id));
        }
        Ok(el)
    });
    c.process("core::processCheckbox", |mut el, _, _| {
        let value = get(&el, "#value").cloned().unwrap_or(Value::Null);
        let rv = get(&el, "#return_value").cloned().unwrap_or(Value::Null);
        let checked = match value {
            Value::Bool(b) => b,
            Value::Int(0) => false,
            ref v => to_str(v) == to_str(&rv),
        };
        set(&mut el, "#checked", Value::Bool(checked));
        Ok(el)
    });
    c.process("core::processCheckboxes", process_checkboxes);
    c.process("core::processRadios", process_radios);
    c.process("core::processSelect", process_select);
    c.process("core::processWeight", process_weight);
    c.process("core::processMachineName", process_machine_name);
    c.process("core::processPasswordConfirm", process_password_confirm);
    // Table::processTable(): only `#tableselect` changes the element (not
    // ported).
    c.process("core::processTable", |el, _, _| Ok(el));
    c.process("core::processTableselect", |el, _, _| {
        Ok(crate::admin_elements::process_tableselect(el))
    });

    // Element validate.
    c.element_validate("core::validateEmail", |el, state, _| {
        let value = to_str(&get(el, "#value").cloned().unwrap_or(Value::Null))
            .trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
            .to_owned();
        state.set_value_for_element(el, Value::str(&value));
        if !value.is_empty() && !crate::user::email_is_valid(&value) {
            state.set_error(
                el,
                t(
                    "The email address %mail is not valid. Use the format user@example.com.",
                    &[("%mail", Value::str(&value))],
                ),
            )?;
        }
        Ok(())
    });
    // Url::validateUrl() (the homepage of anonymous comments).
    c.element_validate("core::validateUrl", |el, state, _| {
        let value = to_str(&get(el, "#value").cloned().unwrap_or(Value::Null))
            .trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
            .to_owned();
        state.set_value_for_element(el, Value::str(&value));
        if !value.is_empty() && !rupal_component::url_helper::is_valid(&value, true) {
            state.set_error(
                el,
                t(
                    "The URL %url is not valid.",
                    &[("%url", Value::str(&value))],
                ),
            )?;
        }
        Ok(())
    });
    c.element_validate("core::validateNumber", validate_number);
    c.element_validate("core::validateMachineName", validate_machine_name);
    c.element_validate("core::validatePattern", |el, state, _| {
        let value = to_str(&get(el, "#value").cloned().unwrap_or(Value::Null));
        if value.is_empty() {
            return Ok(());
        }
        let pattern = php::str_of(el, "#pattern");
        let ok = regex::Regex::new(&format!("^(?:{pattern})$")).is_ok_and(|r| r.is_match(&value));
        if !ok {
            let name = get(el, "#title").cloned().unwrap_or(Value::Null);
            state.set_error(
                el,
                t(
                    "%name field is not in the right format.",
                    &[("%name", name)],
                ),
            )?;
        }
        Ok(())
    });
    c.element_validate("core::validatePasswordConfirm", |el, state, _| {
        let v = php::arr(el, "#value");
        let p1 = php::str_of(&v, "pass1").trim().to_owned();
        let p2 = php::str_of(&v, "pass2").trim().to_owned();
        if !p1.is_empty() || !p2.is_empty() {
            if p1 != p2 {
                state.set_error(el, t("The specified passwords do not match.", &[]))?;
            }
        } else if truthy(el, "#required") && state.get_value("form_build_id").is_some() {
            state.set_error(el, t("Password field is required.", &[]))?;
        }
        state.set_value_for_element(el, Value::str(&p1));
        Ok(())
    });
}

fn class_of(el: &PhpArray) -> String {
    let t = php::str_of(el, "#type");
    let class: String = t
        .split('_')
        .map(|p| {
            let mut c = p.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        })
        .collect();
    format!("Drupal\\Core\\Render\\Element\\{class}")
}

fn child_attributes(el: &PhpArray) -> PhpArray {
    let mut a = php::arr(el, "#attributes");
    a.remove("aria-describedby");
    a
}

fn process_checkboxes(
    mut el: PhpArray,
    _: &mut FormState,
    _: &mut BuildContext,
) -> Result<PhpArray> {
    let value = php::arr(&el, "#value");
    set(&mut el, "#tree", Value::Bool(true));
    let options = php::arr(&el, "#options");
    if !options.is_empty() {
        let d = get(&el, "#default_value").cloned();
        if d.is_none_or(|d| matches!(d, Value::Null) || php::loose_eq(&d, &Value::Int(0))) {
            set(&mut el, "#default_value", Value::Array(PhpArray::new()));
        }
        let defaults = php::arr(&el, "#default_value");
        let ca = child_attributes(&el);
        let mut weight = 0.0f64;
        for (key, choice) in options.iter() {
            weight += 0.001;
            let existing = match el.get(key.clone()) {
                Some(Value::Array(c)) => c.clone(),
                _ => PhpArray::new(),
            };
            let key_v = php::key_value(key);
            let default = if value.contains_key(key.clone())
                && !matches!(value.get(key.clone()), Some(Value::Null))
                || (truthy(&existing, "#disabled") && defaults.iter().any(|(_, d)| d == &key_v))
            {
                key_v.clone()
            } else {
                Value::Null
            };
            let mut child = existing;
            let mut d = PhpArray::new();
            d.insert("#type", Value::str("checkbox"));
            d.insert("#title", choice.clone());
            d.insert("#return_value", key_v);
            d.insert("#default_value", default);
            d.insert("#attributes", Value::Array(ca.clone()));
            d.insert("#ajax", get(&el, "#ajax").cloned().unwrap_or(Value::Null));
            d.insert("#error_no_message", Value::Bool(true));
            d.insert("#weight", Value::Float(weight));
            add_defaults(&mut child, &d);
            el.insert(key.clone(), Value::Array(child));
        }
    }
    Ok(el)
}

fn process_radios(
    mut el: PhpArray,
    _: &mut FormState,
    build: &mut BuildContext,
) -> Result<PhpArray> {
    let options = php::arr(&el, "#options");
    if !options.is_empty() {
        let ca = child_attributes(&el);
        let parents = php::arr(&el, "#parents");
        let mut weight = 0.0f64;
        for (key, choice) in options.iter() {
            weight += 0.001;
            let mut child = match el.get(key.clone()) {
                Some(Value::Array(c)) => c.clone(),
                _ => PhpArray::new(),
            };
            let mut ids: Vec<String> = parents.iter().map(|(_, v)| to_str(v)).collect();
            ids.push(php::key_str(key));
            let mut d = PhpArray::new();
            d.insert("#type", Value::str("radio"));
            d.insert("#title", choice.clone());
            d.insert("#return_value", php::key_value(key));
            d.insert(
                "#default_value",
                get(&el, "#default_value")
                    .filter(|v| !matches!(v, Value::Null))
                    .cloned()
                    .unwrap_or(Value::Bool(false)),
            );
            d.insert("#attributes", Value::Array(ca.clone()));
            d.insert("#parents", Value::Array(parents.clone()));
            let id = if child.contains_key("#id") {
                Value::Null
            } else {
                Value::str(&build.ids.get_unique_id(&format!("edit-{}", ids.join("-"))))
            };
            d.insert("#id", id);
            d.insert("#ajax", get(&el, "#ajax").cloned().unwrap_or(Value::Null));
            d.insert("#error_no_message", Value::Bool(true));
            d.insert("#weight", Value::Float(weight));
            add_defaults(&mut child, &d);
            el.insert(key.clone(), Value::Array(child));
        }
    }
    Ok(el)
}

fn process_select(mut el: PhpArray, _: &mut FormState, _: &mut BuildContext) -> Result<PhpArray> {
    if truthy(&el, "#multiple") {
        let name = php::str_of(&el, "#name");
        let attrs = php::arr_mut(&mut el, "#attributes");
        attrs.insert("multiple", Value::str("multiple"));
        attrs.insert("name", Value::str(&format!("{name}[]")));
    } else {
        let required = truthy(&el, "#required");
        if (required && !isset(&el, "#default_value"))
            || isset(&el, "#empty_value")
            || isset(&el, "#empty_option")
        {
            php::set_default(&mut el, "#empty_value", Value::str(""));
            php::set_default(
                &mut el,
                "#empty_option",
                if required {
                    t("- Select -", &[])
                } else {
                    t("- None -", &[])
                },
            );
            let mut options = PhpArray::new();
            options.insert(
                php::value_key(&get(&el, "#empty_value").cloned().unwrap_or(Value::Null)),
                get(&el, "#empty_option").cloned().unwrap_or(Value::Null),
            );
            add_defaults(&mut options, &php::arr(&el, "#options"));
            set(&mut el, "#options", Value::Array(options));
        }
    }
    let start = get(&el, "#sort_start")
        .filter(|v| !matches!(v, Value::Null))
        .cloned()
        .unwrap_or(Value::Int(i64::from(isset(&el, "#empty_value"))));
    set(&mut el, "#sort_start", start);
    Ok(el)
}

fn process_weight(
    mut el: PhpArray,
    _: &mut FormState,
    build: &mut BuildContext,
) -> Result<PhpArray> {
    let delta =
        rupal_render::markup::php_number(get(&el, "#delta").unwrap_or(&Value::Int(10))) as i64;
    let ty = if delta <= build.weight_select_max {
        "select"
    } else {
        "number"
    };
    // array_merge($element, getInfo($type)): the info overwrites.
    for (k, v) in build.element_info.get_info(ty).iter() {
        el.insert(k.clone(), v.clone());
    }
    set(&mut el, "#is_weight", Value::Bool(true));
    if ty == "select" {
        let mut weights: Vec<i64> = (-delta..=delta).collect();
        let d = get(&el, "#default_value")
            .map(|v| rupal_render::markup::php_number(v) as i64)
            .unwrap_or(0);
        if !weights.contains(&d) {
            weights.push(d);
            weights.sort_unstable();
        }
        let mut options = PhpArray::new();
        for w in weights {
            options.insert(ArrayKey::Int(w), Value::Int(w));
        }
        set(&mut el, "#options", Value::Array(options));
    } else {
        set(&mut el, "#size", Value::Int(10));
    }
    Ok(el)
}

fn process_machine_name(
    mut el: PhpArray,
    state: &mut FormState,
    build: &mut BuildContext,
) -> Result<PhpArray> {
    php::set_default(&mut el, "#title", t("Machine-readable name", &[]));
    php::set_default(
        &mut el,
        "#description",
        t(
            "A unique machine-readable name. Can only contain lowercase letters, numbers, and underscores.",
            &[],
        ),
    );
    php::set_default(&mut el, "#machine_name", Value::Array(PhpArray::new()));
    php::set_default(&mut el, "#field_prefix", Value::str(""));
    php::set_default(&mut el, "#field_suffix", Value::str(""));
    php::set_default(&mut el, "#suffix", Value::str(""));
    let id = php::str_of(&el, "#id");
    let fp = get(&el, "#field_prefix").cloned().unwrap_or(Value::Null);
    let fs = get(&el, "#field_suffix").cloned().unwrap_or(Value::Null);
    let mut d = PhpArray::new();
    d.insert("source", php::list(&["label"]));
    d.insert("target", Value::str(&format!("#{id}")));
    d.insert("label", t("Machine name", &[]));
    d.insert("replace_pattern", Value::str("[^a-z0-9_]+"));
    d.insert("replace", Value::str("_"));
    d.insert("standalone", Value::Bool(false));
    d.insert("field_prefix", fp);
    d.insert("field_suffix", fs);
    add_defaults(php::arr_mut(&mut el, "#machine_name"), &d);
    let name = php::str_of(&el, "#name");
    let mut initial = match state.get("machine_name.initial_values") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    if !initial.contains_key(ArrayKey::php(name.as_bytes())) {
        initial.insert(
            ArrayKey::php(name.as_bytes()),
            get(&el, "#default_value").cloned().unwrap_or(Value::Null),
        );
        state.set("machine_name.initial_values", Value::Array(initial));
    }
    php::set_default(&mut el, "#attributes", Value::Array(PhpArray::new()));
    php::set_default(
        php::arr_mut(&mut el, "#attributes"),
        "dir",
        Value::str("ltr"),
    );
    // The source element lives in the complete form: its `#id` is the
    // unique ID of its parents (`edit-<parents>`, it is built before the
    // machine name element); the live preview is appended to its
    // `#field_suffix` after the build (BuildContext::field_suffixes).
    let source: Vec<ArrayKey> = php::arr(&php::arr(&el, "#machine_name"), "source")
        .iter()
        .map(|(_, v)| php::value_key(v))
        .collect();
    if source.is_empty() {
        return Ok(el);
    }
    // PHP returns here when the source is not in the complete form: the
    // rest runs after the build (BuildContext::machine_names).
    let parents: Vec<ArrayKey> = php::arr(&el, "#array_parents")
        .iter()
        .map(|(_, v)| php::value_key(v))
        .collect();
    build.machine_names.push((parents, source));
    Ok(el)
}

fn process_password_confirm(
    mut el: PhpArray,
    _: &mut FormState,
    _: &mut BuildContext,
) -> Result<PhpArray> {
    let value = get(&el, "#value").cloned().unwrap_or(Value::Null);
    let required = get(&el, "#required").cloned().unwrap_or(Value::Bool(false));
    for (key, title, classes) in [
        ("pass1", "Password", ["password-field", "js-password-field"]),
        (
            "pass2",
            "Confirm password",
            ["password-confirm", "js-password-confirm"],
        ),
    ] {
        let mut p = PhpArray::new();
        p.insert("#type", Value::str("password"));
        p.insert("#title", t(title, &[]));
        p.insert(
            "#value",
            if php_empty(&value) {
                Value::Null
            } else {
                value
                    .as_array()
                    .and_then(|a| php::get(a, key))
                    .cloned()
                    .unwrap_or(Value::Null)
            },
        );
        p.insert("#required", required.clone());
        let mut a = PhpArray::new();
        a.insert("class", php::list(&classes));
        a.insert("autocomplete", php::list(&["new-password"]));
        p.insert("#attributes", Value::Array(a));
        p.insert("#error_no_message", Value::Bool(true));
        if let Some(size) = get(&el, "#size") {
            p.insert("#size", size.clone());
        }
        set(&mut el, key, Value::Array(p));
    }
    set(
        &mut el,
        "#element_validate",
        php::list(&["Drupal\\Core\\Render\\Element\\PasswordConfirm::validatePasswordConfirm"]),
    );
    set(&mut el, "#tree", Value::Bool(true));
    Ok(el)
}

fn validate_number(el: &mut PhpArray, state: &mut FormState, _: &crate::FormContext) -> Result<()> {
    let value = get(el, "#value").cloned().unwrap_or(Value::Null);
    if matches!(&value, Value::String(s) if s.is_empty()) {
        return Ok(());
    }
    let name = if truthy(el, "#title") {
        get(el, "#title").cloned().unwrap_or(Value::Null)
    } else {
        php::parents(el)
            .first()
            .map(php::key_value)
            .unwrap_or(Value::Null)
    };
    let Some(n) = (match &value {
        Value::Int(i) => Some(*i as f64),
        Value::Float(f) => Some(*f),
        v => php::num(&to_str(v)),
    }) else {
        state.set_error(el, t("%name must be a number.", &[("%name", name)]))?;
        return Ok(());
    };
    if let Some(min) = get(el, "#min")
        .filter(|v| !matches!(v, Value::Null))
        .cloned()
        && n < rupal_render::markup::php_number(&min)
    {
        state.set_error(
            el,
            t(
                "%name must be higher than or equal to %min.",
                &[("%name", name.clone()), ("%min", min)],
            ),
        )?;
    }
    if let Some(max) = get(el, "#max")
        .filter(|v| !matches!(v, Value::Null))
        .cloned()
        && n > rupal_render::markup::php_number(&max)
    {
        state.set_error(
            el,
            t(
                "%name must be lower than or equal to %max.",
                &[("%name", name.clone()), ("%max", max)],
            ),
        )?;
    }
    if let Some(step) = get(el, "#step")
        .filter(|v| !matches!(v, Value::Null))
        .cloned()
        && to_str(&step).to_lowercase() != "any"
    {
        let step_n = rupal_render::markup::php_number(&step);
        let offset = get(el, "#min").map_or(0.0, rupal_render::markup::php_number);
        if !valid_step(n, step_n, offset) {
            state.set_error(el, t("%name is not a valid number.", &[("%name", name)]))?;
        }
    }
    Ok(())
}

/// `Number::validStep()`.
fn valid_step(value: f64, step: f64, offset: f64) -> bool {
    if step == 0.0 {
        return false;
    }
    let double_value = ((value - offset) / step).abs();
    let computed_value = double_value.round();
    let precision = 1e-10_f64.max(double_value * f64::EPSILON);
    (double_value - computed_value).abs() < precision
}

fn validate_machine_name(
    el: &mut PhpArray,
    state: &mut FormState,
    ctx: &crate::FormContext,
) -> Result<()> {
    let mn = php::arr(el, "#machine_name");
    let value = to_str(&get(el, "#value").cloned().unwrap_or(Value::Null));
    let replace = php::str_of(&mn, "replace");
    let pattern = php::str_of(&mn, "replace_pattern");
    if regex::Regex::new(&format!("^(?:{})+$", regex::escape(&replace)))
        .is_ok_and(|r| r.is_match(&value))
    {
        state.set_error(
            el,
            t(
                "The machine-readable name must contain unique characters.",
                &[],
            ),
        )?;
    }
    if regex::Regex::new(&pattern).is_ok_and(|r| r.is_match(&value)) {
        let msg = if let Some(e) = php::get(&mn, "error") {
            e.clone()
        } else if replace == "-" {
            t(
                "The machine-readable name must contain only lowercase letters, numbers, and hyphens.",
                &[],
            )
        } else {
            t(
                "The machine-readable name must contain only lowercase letters, numbers, and underscores.",
                &[],
            )
        };
        state.set_error(el, msg)?;
    }
    let name = php::str_of(el, "#name");
    let initial = match state.get("machine_name.initial_values") {
        Some(Value::Array(a)) => a.clone(),
        _ => PhpArray::new(),
    };
    let changed = match initial.get(ArrayKey::php(name.as_bytes())) {
        None => true,
        Some(v) => v != &Value::str(&value),
    };
    if changed {
        let exists = php::get(&mn, "exists")
            .and_then(crate::builder::callback_name)
            .ok_or_else(|| FormError::UnknownCallback("#machine_name exists".into()))?;
        let f = ctx.callbacks.machine_name_exists(&exists)?;
        if f(&value) {
            state.set_error(
                el,
                t(
                    "The machine-readable name is already in use. It must be unique.",
                    &[],
                ),
            )?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Pre-render callbacks (renderer side).
// ---------------------------------------------------------------------------

type PhpPreRender = fn(PhpArray) -> PhpArray;

fn wrap(
    f: PhpPreRender,
) -> impl Fn(Element, &rupal_render::Renderer) -> std::result::Result<Element, RenderError>
+ Send
+ Sync
+ 'static {
    move |el, _| Element::from_php(&f(el.to_php()))
}

/// `Element::setAttributes($element, $map)`: `(property, attribute)` pairs.
fn element_set_attributes(el: &mut PhpArray, map: &[(&str, &str)]) {
    for (prop, attr) in map {
        if let Some(v) = get(el, prop).filter(|v| !matches!(v, Value::Null)).cloned() {
            let attrs = php::arr_mut(el, "#attributes");
            if !isset(attrs, attr) {
                attrs.insert(ArrayKey::php(attr.as_bytes()), v);
            }
        }
    }
}

fn props(names: &[&'static str]) -> Vec<(&'static str, &'static str)> {
    names
        .iter()
        .map(|n| match *n {
            "id" => ("#id", "id"),
            "name" => ("#name", "name"),
            "value" => ("#value", "value"),
            "size" => ("#size", "size"),
            "maxlength" => ("#maxlength", "maxlength"),
            "placeholder" => ("#placeholder", "placeholder"),
            "step" => ("#step", "step"),
            "min" => ("#min", "min"),
            "max" => ("#max", "max"),
            "type" => ("#type", "type"),
            other => (other, other),
        })
        .collect()
}

/// `RenderElementBase::setAttributes($element, $class)`.
fn base_set_attributes(el: &mut PhpArray, classes: &[&str]) {
    if !classes.is_empty() {
        let attrs = php::arr_mut(el, "#attributes");
        let c = php::arr_mut(attrs, "class");
        for x in classes {
            c.push(Value::str(x));
        }
    }
    if truthy(el, "#required") {
        let attrs = php::arr_mut(el, "#attributes");
        php::push(attrs, "class", Value::str("required"));
        attrs.insert("required", Value::str("required"));
    }
    if isset(el, "#parents") && isset(el, "#errors") && truthy(el, "#validated") {
        let attrs = php::arr_mut(el, "#attributes");
        php::push(attrs, "class", Value::str("error"));
        attrs.insert("aria-invalid", Value::str("true"));
    }
}

fn input_pre_render(el: &mut PhpArray, ty: &str, map: &[&'static str], class: &str) {
    php::arr_mut(el, "#attributes").insert("type", Value::str(ty));
    element_set_attributes(el, &props(map));
    base_set_attributes(el, &[class]);
}

fn pre_render_group(mut el: PhpArray) -> PhpArray {
    if !isset(&el, "#parents") || !isset(&el, "#groups") {
        return el;
    }
    let parents = php::implode_parents(&php::parents(&el));
    let groups = php::arr(&el, "#groups");
    let mine = php::arr(&groups, &parents);
    let kids = php::children(&mine, false);
    if !kids.is_empty() {
        for k in kids {
            if let Some(Value::Array(c)) = mine.get(k) {
                let mut c = c.clone();
                set(&mut c, "#group_details", Value::Bool(true));
                // The member's `#groups` is the same reference in PHP.
                set_groups_deep(&mut c, &groups);
                el.push(Value::Array(c));
            }
        }
        set(&mut el, "#sorted", Value::Bool(false));
    }
    if let Some(group) = get(&el, "#group").map(to_str) {
        php::push(
            php::arr_mut(&mut el, "#attached"),
            "library",
            Value::str(rupal_template::library_map::core::DRUPAL_FORM),
        );
        let g = php::arr(&groups, &group);
        if isset(&g, "#group_exists")
            && !truthy(&el, "#group_details")
            && !php::children(&g, false).is_empty()
        {
            set(&mut el, "#printed", Value::Bool(true));
        }
    }
    el
}

fn pre_render_button(mut el: PhpArray) -> PhpArray {
    let ty = if truthy(&el, "#submit_button") {
        "submit"
    } else {
        "button"
    };
    php::arr_mut(&mut el, "#attributes").insert("type", Value::str(ty));
    element_set_attributes(&mut el, &props(&["id", "name", "value"]));
    let bt = php::str_of(&el, "#button_type");
    let disabled = truthy(&php::arr(&el, "#attributes"), "disabled");
    let attrs = php::arr_mut(&mut el, "#attributes");
    php::push(attrs, "class", Value::str("button"));
    if !bt.is_empty() && bt != "0" {
        php::push(attrs, "class", Value::str(&format!("button--{bt}")));
    }
    php::push(attrs, "class", Value::str("js-form-submit"));
    php::push(attrs, "class", Value::str("form-submit"));
    if disabled {
        php::push(attrs, "class", Value::str("is-disabled"));
    }
    el
}

fn pre_render_checkbox(mut el: PhpArray) -> PhpArray {
    php::arr_mut(&mut el, "#attributes").insert("type", Value::str("checkbox"));
    element_set_attributes(
        &mut el,
        &[("#id", "id"), ("#name", "name"), ("#return_value", "value")],
    );
    if truthy(&el, "#checked") {
        php::arr_mut(&mut el, "#attributes").insert("checked", Value::str("checked"));
    }
    base_set_attributes(&mut el, &["form-checkbox"]);
    el
}

fn pre_render_radio(mut el: PhpArray) -> PhpArray {
    php::arr_mut(&mut el, "#attributes").insert("type", Value::str("radio"));
    element_set_attributes(
        &mut el,
        &[("#id", "id"), ("#name", "name"), ("#return_value", "value")],
    );
    let value = get(&el, "#value").cloned().unwrap_or(Value::Null);
    let rv = get(&el, "#return_value").cloned();
    if let Some(rv) = rv.filter(|v| !matches!(v, Value::Null))
        && value != Value::Bool(false)
        && !matches!(value, Value::Array(_))
        && ((php_empty(&value) && php_empty(&rv)) || to_str(&value) == to_str(&rv))
    {
        php::arr_mut(&mut el, "#attributes").insert("checked", Value::str("checked"));
    }
    base_set_attributes(&mut el, &["form-radio"]);
    el
}

fn pre_render_details(mut el: PhpArray) -> PhpArray {
    element_set_attributes(&mut el, &[("#id", "id")]);
    base_set_attributes(&mut el, &["js-form-wrapper", "form-wrapper"]);
    php::push(
        php::arr_mut(&mut el, "#attached"),
        "library",
        Value::str(rupal_template::library_map::core::DRUPAL_COLLAPSE),
    );
    if truthy(&el, "#open") || truthy(&el, "#children_errors") {
        php::arr_mut(&mut el, "#attributes").insert("open", Value::str("open"));
    }
    // Optional details without visible group members are not rendered.
    if isset(&el, "#parents") && truthy(&el, "#optional") {
        let group = php::implode_parents(&php::parents(&el));
        let members = php::arr(&php::arr(&el, "#groups"), &group);
        let visible = php::children(&members, false)
            .into_iter()
            .any(|k| match members.get(k) {
                Some(Value::Array(c)) => !matches!(get(c, "#access"), Some(Value::Bool(false))),
                _ => false,
            });
        if !visible {
            set(&mut el, "#printed", Value::Bool(true));
        }
    }
    el
}

/// Sets `#groups` on an element and on every descendant that has one (PHP:
/// one shared reference).
fn set_groups_deep(el: &mut PhpArray, groups: &PhpArray) {
    if el.contains_key("#groups") || el.contains_key("#parents") {
        set(el, "#groups", Value::Array(groups.clone()));
    }
    for k in php::children(el, false) {
        if let Some(Value::Array(c)) = el.get_mut(k) {
            set_groups_deep(c, groups);
        }
    }
}

fn pre_render_composite(mut el: PhpArray) -> PhpArray {
    if isset(&el, "#title") && php::str_of(&el, "#title_display") == "attribute" {
        let mut title = to_str(&get(&el, "#title").cloned().unwrap_or(Value::Null));
        if truthy(&el, "#required") {
            title.push_str(" (Required)");
        }
        php::arr_mut(&mut el, "#attributes").insert("title", Value::str(&title));
    }
    if isset(&el, "#title") || isset(&el, "#description") {
        let id = php::str_of(&el, "#id");
        php::arr_mut(&mut el, "#attributes").insert("id", Value::str(&format!("{id}--wrapper")));
        php::push(&mut el, "#theme_wrappers", Value::str("fieldset"));
        let attrs = php::arr_mut(&mut el, "#attributes");
        php::push(attrs, "class", Value::str("fieldgroup"));
        php::push(attrs, "class", Value::str("form-composite"));
    }
    el
}

fn pre_render_container(mut el: PhpArray) -> PhpArray {
    if !truthy(&el, "#printed") && truthy(&el, "#optional") {
        let visible = php::children(&el, false)
            .into_iter()
            .any(|k| match el.get(k) {
                Some(Value::Array(c)) => !matches!(get(c, "#access"), Some(Value::Bool(false))),
                _ => false,
            });
        if !visible {
            set(&mut el, "#printed", Value::Bool(true));
        }
    }
    el
}

fn pre_render_date(mut el: PhpArray) -> PhpArray {
    if !truthy(&php::arr(&el, "#attributes"), "type") {
        php::arr_mut(&mut el, "#attributes").insert("type", Value::str("date"));
    }
    let ty = php::str_of(&php::arr(&el, "#attributes"), "type");
    element_set_attributes(
        &mut el,
        &props(&["id", "name", "type", "min", "max", "step", "value", "size"]),
    );
    base_set_attributes(&mut el, &[&format!("form-{ty}")]);
    el
}

/// Registers the pre-render callbacks of the form elements under each name
/// the element info uses.
pub fn register_pre_render(r: &mut CallbackRegistry, info: &rupal_render::ElementInfoManager) {
    register_pre_render_with(r, info, &crate::admin_elements::TabledragCounter::default());
}

/// [`register_pre_render`] with the request's tabledrag counter
/// (`Table::preRenderTable()` numbers the tabledrag settings per request).
pub fn register_pre_render_with(
    r: &mut CallbackRegistry,
    info: &rupal_render::ElementInfoManager,
    tabledrag: &crate::admin_elements::TabledragCounter,
) {
    let mut names: Vec<String> = Vec::new();
    for t in info.types() {
        if let Some(Value::Array(list)) = info.get_info(t).get("#pre_render") {
            for (_, v) in list.iter() {
                if let Some(n) = crate::builder::callback_name(v)
                    && (n.starts_with("Drupal\\Core\\Render\\Element\\")
                        || n.starts_with("Drupal\\Core\\Datetime\\Element\\")
                        || n.starts_with("Drupal\\Core\\Entity\\Element\\"))
                    && !names.contains(&n)
                {
                    names.push(n);
                }
            }
        }
    }
    for name in names {
        let method = name.rsplit("::").next().unwrap_or_default().to_owned();
        let f: Option<PhpPreRender> = match method.as_str() {
            "preRenderTextfield" => Some(|mut el| {
                input_pre_render(
                    &mut el,
                    "text",
                    &["id", "name", "value", "size", "maxlength", "placeholder"],
                    "form-text",
                );
                el
            }),
            "preRenderSearch" => Some(|mut el| {
                input_pre_render(
                    &mut el,
                    "search",
                    &["id", "name", "value", "size", "maxlength", "placeholder"],
                    "form-search",
                );
                el
            }),
            "preRenderPassword" => Some(|mut el| {
                input_pre_render(
                    &mut el,
                    "password",
                    &["id", "name", "size", "maxlength", "placeholder"],
                    "form-text",
                );
                el
            }),
            "preRenderEmail" => Some(|mut el| {
                input_pre_render(
                    &mut el,
                    "email",
                    &["id", "name", "value", "size", "maxlength", "placeholder"],
                    "form-email",
                );
                el
            }),
            "preRenderUrl" => Some(|mut el| {
                input_pre_render(
                    &mut el,
                    "url",
                    &["id", "name", "value", "size", "maxlength", "placeholder"],
                    "form-url",
                );
                el
            }),
            "preRenderNumber" => Some(|mut el| {
                input_pre_render(
                    &mut el,
                    "number",
                    &[
                        "id",
                        "name",
                        "value",
                        "step",
                        "min",
                        "max",
                        "placeholder",
                        "size",
                    ],
                    "form-number",
                );
                el
            }),
            "preRenderFile" => Some(|mut el| {
                php::arr_mut(&mut el, "#attributes").insert("type", Value::str("file"));
                element_set_attributes(&mut el, &props(&["id", "name", "size"]));
                base_set_attributes(&mut el, &["js-form-file", "form-file"]);
                el
            }),
            "preRenderHidden" => Some(|mut el| {
                php::arr_mut(&mut el, "#attributes").insert("type", Value::str("hidden"));
                element_set_attributes(&mut el, &props(&["name", "value"]));
                el
            }),
            "preRenderSelect" => Some(|mut el| {
                element_set_attributes(&mut el, &props(&["id", "name", "size"]));
                base_set_attributes(&mut el, &["form-select"]);
                el
            }),
            "preRenderAttachments" => Some(|mut el| {
                php::push(
                    php::arr_mut(&mut el, "#attached"),
                    "library",
                    Value::str(rupal_template::library_map::core::DRUPAL_TEXTAREA_RESIZE),
                );
                el
            }),
            "preRenderButton" => Some(pre_render_button),
            "preRenderCheckbox" => Some(pre_render_checkbox),
            "preRenderRadio" => Some(pre_render_radio),
            "preRenderDetails" => Some(pre_render_details),
            "preRenderCompositeFormElement" => Some(pre_render_composite),
            "preRenderGroup" => Some(pre_render_group),
            "preRenderContainer" => Some(pre_render_container),
            "preRenderDate" => Some(pre_render_date),
            "preRenderTable" => {
                let counter = tabledrag.clone();
                r.pre_render(name, move |el, _| {
                    Element::from_php(&crate::admin_elements::pre_render_table_with(
                        el.to_php(),
                        &counter,
                    ))
                });
                continue;
            }
            "preRenderDropbutton" => Some(crate::admin_elements::pre_render_dropbutton),
            "preRenderTableselect" => Some(crate::admin_elements::pre_render_tableselect),
            "preRenderVerticalTabs" => Some(crate::vertical_tabs::pre_render),
            _ => None,
        };
        // ImageButton overrides preRenderButton().
        let f = if name == crate::field_ui_table::IMAGE_BUTTON_PRE_RENDER {
            Some(crate::field_ui_table::image_button_pre_render as PhpPreRender)
        } else {
            f
        };
        if let Some(f) = f {
            r.pre_render(name, wrap(f));
        }
    }
    r.pre_render(
        crate::admin_elements::DEFAULT_ADMIN_OPERATIONS,
        wrap(crate::admin_elements::default_admin_operations),
    );
    r.pre_render(
        crate::vertical_tabs::DEFAULT_ADMIN_PRE_RENDER,
        wrap(crate::vertical_tabs::default_admin_pre_render),
    );
    r.pre_render(
        crate::entity_elements::PROCESS_STATES,
        wrap(crate::entity_elements::process_states_pre_render),
    );
    let counter = tabledrag.clone();
    r.pre_render(crate::field_ui_table::TABLE_PRE_RENDER, move |el, _| {
        Element::from_php(&crate::field_ui_table::table_pre_render_with(
            el.to_php(),
            &counter,
        ))
    });
    r.pre_render(
        crate::field_ui_table::PRE_RENDER_REGION_ROWS,
        wrap(crate::field_ui_table::pre_render_region_rows),
    );
}
