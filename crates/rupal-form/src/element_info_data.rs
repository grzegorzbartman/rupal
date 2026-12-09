//! Element info of the core form element types (`#[FormElement]` plugins'
//! `getInfo()` plus the `#value_callback` that `ElementInfoManager` adds), in
//! registration order. Rupal's declaration: drafted
//! once from PHP Drupal 12.0.0-rc1's element info (the `site` info of
//! `tests/fixtures/element_info.json`, without the theme's alter) and
//! maintained here; `tests/element_info.rs` compares it with PHP.

use rupal_php_compat::val::Val::{self, Bool, Int, List, Map, Null, Str};

pub(crate) static ELEMENT_INFO: Val = Map(&[
    (
        "form",
        Map(&[
            ("#method", Str("post")),
            ("#theme_wrappers", List(&[Str("form")])),
        ]),
    ),
    (
        "textfield",
        Map(&[
            ("#input", Bool(true)),
            ("#size", Int(60)),
            ("#maxlength", Int(128)),
            ("#autocomplete_route_name", Bool(false)),
            (
                "#process",
                List(&[
                    Str("Drupal\\Core\\Render\\Element\\Textfield::processAutocomplete"),
                    Str("Drupal\\Core\\Render\\Element\\Textfield::processAjaxForm"),
                    Str("Drupal\\Core\\Render\\Element\\Textfield::processPattern"),
                    Str("Drupal\\Core\\Render\\Element\\Textfield::processGroup"),
                ]),
            ),
            (
                "#pre_render",
                List(&[
                    Str("Drupal\\Core\\Render\\Element\\Textfield::preRenderTextfield"),
                    Str("Drupal\\Core\\Render\\Element\\Textfield::preRenderGroup"),
                ]),
            ),
            ("#theme", Str("input__textfield")),
            ("#theme_wrappers", List(&[Str("form_element")])),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\Textfield::valueCallback"),
            ),
        ]),
    ),
    (
        "textarea",
        Map(&[
            ("#input", Bool(true)),
            ("#cols", Int(60)),
            ("#rows", Int(5)),
            ("#resizable", Str("vertical")),
            (
                "#process",
                List(&[
                    Str("Drupal\\Core\\Render\\Element\\Textarea::processAjaxForm"),
                    Str("Drupal\\Core\\Render\\Element\\Textarea::processGroup"),
                ]),
            ),
            (
                "#pre_render",
                List(&[
                    Str("Drupal\\Core\\Render\\Element\\Textarea::preRenderGroup"),
                    Str("Drupal\\Core\\Render\\Element\\Textarea::preRenderAttachments"),
                ]),
            ),
            ("#theme", Str("textarea")),
            ("#theme_wrappers", List(&[Str("form_element")])),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\Textarea::valueCallback"),
            ),
        ]),
    ),
    (
        "password",
        Map(&[
            ("#input", Bool(true)),
            ("#size", Int(60)),
            ("#maxlength", Int(128)),
            (
                "#process",
                List(&[
                    Str("Drupal\\Core\\Render\\Element\\Password::processAjaxForm"),
                    Str("Drupal\\Core\\Render\\Element\\Password::processPattern"),
                ]),
            ),
            (
                "#pre_render",
                List(&[Str(
                    "Drupal\\Core\\Render\\Element\\Password::preRenderPassword",
                )]),
            ),
            ("#theme", Str("input__password")),
            ("#theme_wrappers", List(&[Str("form_element")])),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\Password::valueCallback"),
            ),
        ]),
    ),
    (
        "password_confirm",
        Map(&[
            ("#input", Bool(true)),
            ("#markup", Str("")),
            (
                "#process",
                List(&[
                    Str("Drupal\\Core\\Render\\Element\\PasswordConfirm::processPasswordConfirm"),
                    Str("Drupal\\user\\Hook\\UserThemeHooks:processPasswordConfirm"),
                ]),
            ),
            ("#theme_wrappers", List(&[Str("form_element")])),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\PasswordConfirm::valueCallback"),
            ),
        ]),
    ),
    (
        "email",
        Map(&[
            ("#input", Bool(true)),
            ("#size", Int(60)),
            ("#maxlength", Int(254)),
            ("#autocomplete_route_name", Bool(false)),
            (
                "#process",
                List(&[
                    Str("Drupal\\Core\\Render\\Element\\Email::processAutocomplete"),
                    Str("Drupal\\Core\\Render\\Element\\Email::processAjaxForm"),
                    Str("Drupal\\Core\\Render\\Element\\Email::processPattern"),
                ]),
            ),
            (
                "#element_validate",
                List(&[Str("Drupal\\Core\\Render\\Element\\Email::validateEmail")]),
            ),
            (
                "#pre_render",
                List(&[Str("Drupal\\Core\\Render\\Element\\Email::preRenderEmail")]),
            ),
            ("#theme", Str("input__email")),
            ("#theme_wrappers", List(&[Str("form_element")])),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\Email::valueCallback"),
            ),
        ]),
    ),
    (
        "url",
        Map(&[
            ("#input", Bool(true)),
            ("#size", Int(60)),
            ("#maxlength", Int(255)),
            ("#autocomplete_route_name", Bool(false)),
            (
                "#process",
                List(&[
                    Str("Drupal\\Core\\Render\\Element\\Url::processAutocomplete"),
                    Str("Drupal\\Core\\Render\\Element\\Url::processAjaxForm"),
                    Str("Drupal\\Core\\Render\\Element\\Url::processPattern"),
                ]),
            ),
            (
                "#element_validate",
                List(&[Str("Drupal\\Core\\Render\\Element\\Url::validateUrl")]),
            ),
            (
                "#pre_render",
                List(&[Str("Drupal\\Core\\Render\\Element\\Url::preRenderUrl")]),
            ),
            ("#theme", Str("input__url")),
            ("#theme_wrappers", List(&[Str("form_element")])),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\Url::valueCallback"),
            ),
        ]),
    ),
    (
        "number",
        Map(&[
            ("#input", Bool(true)),
            ("#step", Int(1)),
            (
                "#process",
                List(&[Str(
                    "Drupal\\Core\\Render\\Element\\Number::processAjaxForm",
                )]),
            ),
            (
                "#element_validate",
                List(&[Str("Drupal\\Core\\Render\\Element\\Number::validateNumber")]),
            ),
            (
                "#pre_render",
                List(&[Str(
                    "Drupal\\Core\\Render\\Element\\Number::preRenderNumber",
                )]),
            ),
            ("#theme", Str("input__number")),
            ("#theme_wrappers", List(&[Str("form_element")])),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\Number::valueCallback"),
            ),
        ]),
    ),
    (
        "select",
        Map(&[
            ("#input", Bool(true)),
            ("#multiple", Bool(false)),
            ("#sort_options", Bool(false)),
            ("#sort_start", Null),
            (
                "#process",
                List(&[
                    Str("Drupal\\Core\\Render\\Element\\Select::processSelect"),
                    Str("Drupal\\Core\\Render\\Element\\Select::processAjaxForm"),
                ]),
            ),
            (
                "#pre_render",
                List(&[Str(
                    "Drupal\\Core\\Render\\Element\\Select::preRenderSelect",
                )]),
            ),
            ("#theme", Str("select")),
            ("#theme_wrappers", List(&[Str("form_element")])),
            ("#options", List(&[])),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\Select::valueCallback"),
            ),
        ]),
    ),
    (
        "checkbox",
        Map(&[
            ("#input", Bool(true)),
            ("#return_value", Int(1)),
            (
                "#process",
                List(&[
                    Str("Drupal\\Core\\Render\\Element\\Checkbox::processCheckbox"),
                    Str("Drupal\\Core\\Render\\Element\\Checkbox::processAjaxForm"),
                    Str("Drupal\\Core\\Render\\Element\\Checkbox::processGroup"),
                ]),
            ),
            (
                "#pre_render",
                List(&[
                    Str("Drupal\\Core\\Render\\Element\\Checkbox::preRenderCheckbox"),
                    Str("Drupal\\Core\\Render\\Element\\Checkbox::preRenderGroup"),
                ]),
            ),
            ("#theme", Str("input__checkbox")),
            ("#theme_wrappers", List(&[Str("form_element")])),
            ("#title_display", Str("after")),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\Checkbox::valueCallback"),
            ),
        ]),
    ),
    (
        "checkboxes",
        Map(&[
            ("#input", Bool(true)),
            (
                "#process",
                List(&[Str(
                    "Drupal\\Core\\Render\\Element\\Checkboxes::processCheckboxes",
                )]),
            ),
            (
                "#pre_render",
                List(&[Str(
                    "Drupal\\Core\\Render\\Element\\Checkboxes::preRenderCompositeFormElement",
                )]),
            ),
            ("#theme_wrappers", List(&[Str("checkboxes")])),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\Checkboxes::valueCallback"),
            ),
        ]),
    ),
    (
        "radio",
        Map(&[
            ("#input", Bool(true)),
            ("#default_value", Null),
            (
                "#process",
                List(&[Str("Drupal\\Core\\Render\\Element\\Radio::processAjaxForm")]),
            ),
            (
                "#pre_render",
                List(&[Str("Drupal\\Core\\Render\\Element\\Radio::preRenderRadio")]),
            ),
            ("#theme", Str("input__radio")),
            ("#theme_wrappers", List(&[Str("form_element")])),
            ("#title_display", Str("after")),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\Radio::valueCallback"),
            ),
        ]),
    ),
    (
        "radios",
        Map(&[
            ("#input", Bool(true)),
            (
                "#process",
                List(&[Str("Drupal\\Core\\Render\\Element\\Radios::processRadios")]),
            ),
            ("#theme_wrappers", List(&[Str("radios")])),
            (
                "#pre_render",
                List(&[Str(
                    "Drupal\\Core\\Render\\Element\\Radios::preRenderCompositeFormElement",
                )]),
            ),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\Radios::valueCallback"),
            ),
        ]),
    ),
    (
        "hidden",
        Map(&[
            ("#input", Bool(true)),
            (
                "#process",
                List(&[Str(
                    "Drupal\\Core\\Render\\Element\\Hidden::processAjaxForm",
                )]),
            ),
            (
                "#pre_render",
                List(&[Str(
                    "Drupal\\Core\\Render\\Element\\Hidden::preRenderHidden",
                )]),
            ),
            ("#theme", Str("input__hidden")),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\Hidden::valueCallback"),
            ),
        ]),
    ),
    (
        "value",
        Map(&[
            ("#input", Bool(true)),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\Value::valueCallback"),
            ),
        ]),
    ),
    (
        "token",
        Map(&[
            ("#input", Bool(true)),
            (
                "#pre_render",
                List(&[Str("Drupal\\Core\\Render\\Element\\Token::preRenderHidden")]),
            ),
            ("#theme", Str("input__hidden")),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\Token::valueCallback"),
            ),
        ]),
    ),
    (
        "submit",
        Map(&[
            ("#executes_submit_callback", Bool(true)),
            ("#input", Bool(true)),
            ("#name", Str("op")),
            ("#is_button", Bool(true)),
            ("#submit_button", Bool(true)),
            ("#limit_validation_errors", Bool(false)),
            (
                "#process",
                List(&[
                    Str("Drupal\\Core\\Render\\Element\\Submit::processButton"),
                    Str("Drupal\\Core\\Render\\Element\\Submit::processAjaxForm"),
                ]),
            ),
            (
                "#pre_render",
                List(&[Str(
                    "Drupal\\Core\\Render\\Element\\Submit::preRenderButton",
                )]),
            ),
            ("#theme_wrappers", List(&[Str("input__submit")])),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\Submit::valueCallback"),
            ),
        ]),
    ),
    (
        "button",
        Map(&[
            ("#input", Bool(true)),
            ("#name", Str("op")),
            ("#is_button", Bool(true)),
            ("#submit_button", Bool(true)),
            ("#executes_submit_callback", Bool(false)),
            ("#limit_validation_errors", Bool(false)),
            (
                "#process",
                List(&[
                    Str("Drupal\\Core\\Render\\Element\\Button::processButton"),
                    Str("Drupal\\Core\\Render\\Element\\Button::processAjaxForm"),
                ]),
            ),
            (
                "#pre_render",
                List(&[Str(
                    "Drupal\\Core\\Render\\Element\\Button::preRenderButton",
                )]),
            ),
            ("#theme_wrappers", List(&[Str("input__submit")])),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\Button::valueCallback"),
            ),
        ]),
    ),
    (
        "actions",
        Map(&[
            (
                "#process",
                List(&[
                    Str("Drupal\\Core\\Render\\Element\\Actions::preRenderActionsDropbutton"),
                    Str("Drupal\\Core\\Render\\Element\\Actions::processActions"),
                    Str("Drupal\\Core\\Render\\Element\\Actions::processContainer"),
                ]),
            ),
            ("#weight", Int(100)),
            ("#theme_wrappers", List(&[Str("container")])),
        ]),
    ),
    (
        "fieldset",
        Map(&[
            (
                "#process",
                List(&[
                    Str("Drupal\\Core\\Render\\Element\\Fieldset::processGroup"),
                    Str("Drupal\\Core\\Render\\Element\\Fieldset::processAjaxForm"),
                ]),
            ),
            (
                "#pre_render",
                List(&[Str(
                    "Drupal\\Core\\Render\\Element\\Fieldset::preRenderGroup",
                )]),
            ),
            ("#value", Null),
            ("#theme_wrappers", List(&[Str("fieldset")])),
        ]),
    ),
    (
        "details",
        Map(&[
            ("#open", Bool(false)),
            ("#summary_attributes", List(&[])),
            ("#value", Null),
            (
                "#process",
                List(&[
                    Str("Drupal\\Core\\Render\\Element\\Details::processGroup"),
                    Str("Drupal\\Core\\Render\\Element\\Details::processAjaxForm"),
                ]),
            ),
            (
                "#pre_render",
                List(&[
                    Str("Drupal\\Core\\Render\\Element\\Details::preRenderDetails"),
                    Str("Drupal\\Core\\Render\\Element\\Details::preRenderGroup"),
                ]),
            ),
            ("#theme_wrappers", List(&[Str("details")])),
        ]),
    ),
    (
        "container",
        Map(&[
            ("#optional", Bool(false)),
            (
                "#process",
                List(&[
                    Str("Drupal\\Core\\Render\\Element\\Container::processGroup"),
                    Str("Drupal\\Core\\Render\\Element\\Container::processContainer"),
                ]),
            ),
            (
                "#pre_render",
                List(&[
                    Str("Drupal\\Core\\Render\\Element\\Container::preRenderGroup"),
                    Str("Drupal\\Core\\Render\\Element\\Container::preRenderContainer"),
                ]),
            ),
            ("#theme_wrappers", List(&[Str("container")])),
        ]),
    ),
    (
        "item",
        Map(&[
            ("#input", Bool(true)),
            ("#markup", Str("")),
            ("#theme_wrappers", List(&[Str("form_element")])),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\Item::valueCallback"),
            ),
        ]),
    ),
    (
        "machine_name",
        Map(&[
            ("#input", Bool(true)),
            ("#default_value", Null),
            ("#required", Bool(true)),
            ("#maxlength", Int(64)),
            ("#size", Int(60)),
            ("#autocomplete_route_name", Bool(false)),
            (
                "#process",
                List(&[
                    Str("Drupal\\Core\\Render\\Element\\MachineName::processMachineName"),
                    Str("Drupal\\Core\\Render\\Element\\MachineName::processAutocomplete"),
                    Str("Drupal\\Core\\Render\\Element\\MachineName::processAjaxForm"),
                ]),
            ),
            (
                "#element_validate",
                List(&[Str(
                    "Drupal\\Core\\Render\\Element\\MachineName::validateMachineName",
                )]),
            ),
            (
                "#pre_render",
                List(&[Str(
                    "Drupal\\Core\\Render\\Element\\MachineName::preRenderTextfield",
                )]),
            ),
            ("#theme", Str("input__textfield")),
            ("#theme_wrappers", List(&[Str("form_element")])),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\MachineName::valueCallback"),
            ),
        ]),
    ),
    (
        "weight",
        Map(&[
            ("#input", Bool(true)),
            ("#delta", Int(10)),
            ("#default_value", Int(0)),
            (
                "#process",
                List(&[
                    Str("Drupal\\Core\\Render\\Element\\Weight::processWeight"),
                    Str("Drupal\\Core\\Render\\Element\\Weight::processAjaxForm"),
                ]),
            ),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\Weight::valueCallback"),
            ),
        ]),
    ),
    (
        "date",
        Map(&[
            ("#input", Bool(true)),
            ("#theme", Str("input__date")),
            (
                "#process",
                List(&[Str("Drupal\\Core\\Render\\Element\\Date::processAjaxForm")]),
            ),
            (
                "#pre_render",
                List(&[Str("Drupal\\Core\\Render\\Element\\Date::preRenderDate")]),
            ),
            ("#theme_wrappers", List(&[Str("form_element")])),
            ("#attributes", Map(&[("type", Str("date"))])),
            ("#date_date_format", Str("Y-m-d")),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\Date::valueCallback"),
            ),
        ]),
    ),
    (
        "search",
        Map(&[
            ("#input", Bool(true)),
            ("#size", Int(60)),
            ("#maxlength", Int(128)),
            ("#autocomplete_route_name", Bool(false)),
            (
                "#process",
                List(&[
                    Str("Drupal\\Core\\Render\\Element\\Search::processAutocomplete"),
                    Str("Drupal\\Core\\Render\\Element\\Search::processAjaxForm"),
                ]),
            ),
            (
                "#pre_render",
                List(&[Str(
                    "Drupal\\Core\\Render\\Element\\Search::preRenderSearch",
                )]),
            ),
            ("#theme", Str("input__search")),
            ("#theme_wrappers", List(&[Str("form_element")])),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\Search::valueCallback"),
            ),
        ]),
    ),
    (
        "file",
        Map(&[
            ("#input", Bool(true)),
            ("#multiple", Bool(false)),
            (
                "#process",
                List(&[Str("Drupal\\Core\\Render\\Element\\File::processFile")]),
            ),
            ("#size", Int(60)),
            (
                "#pre_render",
                List(&[Str("Drupal\\Core\\Render\\Element\\File::preRenderFile")]),
            ),
            ("#theme", Str("input__file")),
            ("#theme_wrappers", List(&[Str("form_element")])),
            (
                "#value_callback",
                Str("Drupal\\Core\\Render\\Element\\File::valueCallback"),
            ),
        ]),
    ),
]);
