//! Templates of the handler options forms (`form_tpl.rs`), one per PHP method
//! (the comments of the original YAML: `FilterPluginBase::showExposeButton()`,
//! `showBuildGroupButton()` (a single filter), `operatorForm()` +
//! `showOperatorForm()`, `StringFilter::valueForm()` + `showValueForm()`,
//! `buildExposeForm()` (+ StringFilter's placeholder)). Rupal's declaration,
//! written by hand from the PHP methods and maintained here.

use rupal_php_compat::val::Val::{self, Bool, Int, List, Map, Str};

pub(crate) static HANDLER_OPTIONS: Val = Map(&[
    ("handler_base", HANDLER_BASE),
    ("field_base", FIELD_BASE),
    ("entity_field", ENTITY_FIELD),
    ("filter_expose_button", FILTER_EXPOSE_BUTTON),
    ("filter_group_button", FILTER_GROUP_BUTTON),
    ("filter_operator", FILTER_OPERATOR),
    ("filter_value_string", FILTER_VALUE_STRING),
    ("filter_expose", FILTER_EXPOSE),
    ("formatter_string", FORMATTER_STRING),
    ("formatter_basic_string", List(&[])),
    ("formatter_number_unformatted", List(&[])),
    ("formatter_entity_reference_entity_id", List(&[])),
    (
        "formatter_entity_reference_label",
        FORMATTER_ENTITY_REFERENCE_LABEL,
    ),
    ("formatter_number_integer", FORMATTER_NUMBER_INTEGER),
    // `UserNameFormatter::settingsForm()`.
    ("formatter_user_name", FORMATTER_USER_NAME),
]);

const FORMATTER_USER_NAME: Val = Map(&[(
    "link_to_entity",
    Map(&[
        ("#type", Str("checkbox")),
        ("#title", Map(&[("$t", Str("Link to the user"))])),
        (
            "#default_value",
            Map(&[("$v", Str("settings.link_to_entity"))]),
        ),
    ]),
)]);

const HANDLER_BASE: Val = Map(&[
    (
        "fieldsets",
        Map(&[
            ("#type", Str("value")),
            ("#value", List(&[Str("more"), Str("admin_label")])),
        ]),
    ),
    (
        "admin_label",
        Map(&[
            ("#type", Str("details")),
            ("#title", Map(&[("$t", Str("Administrative title"))])),
            ("#weight", Int(150)),
            (
                "admin_label",
                Map(&[
                    ("#type", Str("textfield")),
                    ("#title", Map(&[("$t", Str("Administrative title"))])),
                    (
                        "#description",
                        Map(&[(
                            "$t",
                            Str(
                                "This title will be displayed on the views edit page instead of the default one. This might be useful if you have the same item twice.",
                            ),
                        )]),
                    ),
                    ("#default_value", Map(&[("$v", Str("opt.admin_label"))])),
                    ("#parents", List(&[Str("options"), Str("admin_label")])),
                ]),
            ),
        ]),
    ),
    (
        "more",
        Map(&[
            ("#type", Str("details")),
            ("#title", Map(&[("$t", Str("More"))])),
            ("#weight", Int(200)),
            ("#optional", Bool(true)),
        ]),
    ),
]);

const FIELD_BASE: Val = Map(&[
    (
        "custom_label",
        Map(&[
            ("#type", Str("checkbox")),
            ("#title", Map(&[("$t", Str("Create a label"))])),
            ("#default_value", Map(&[("$v", Str("has_label"))])),
            ("#weight", Int(-103)),
        ]),
    ),
    (
        "label",
        Map(&[
            ("#type", Str("textfield")),
            ("#title", Map(&[("$t", Str("Label"))])),
            ("#default_value", Map(&[("$v", Str("label"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[custom_label]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
            ("#weight", Int(-102)),
        ]),
    ),
    (
        "element_label_colon",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[("$t", Str("Place a colon after the label"))]),
            ),
            (
                "#default_value",
                Map(&[("$v", Str("opt.element_label_colon"))]),
            ),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[custom_label]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
            ("#weight", Int(-101)),
        ]),
    ),
    (
        "exclude",
        Map(&[
            ("#type", Str("checkbox")),
            ("#title", Map(&[("$t", Str("Exclude from display"))])),
            ("#default_value", Map(&[("$v", Str("opt.exclude"))])),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "Enable to load this field as hidden. Often used to group fields, or to use as token in another field.",
                    ),
                )]),
            ),
            ("#weight", Int(-100)),
        ]),
    ),
    (
        "style_settings",
        Map(&[
            ("#type", Str("details")),
            ("#title", Map(&[("$t", Str("Style settings"))])),
            ("#weight", Int(99)),
        ]),
    ),
    (
        "element_type_enable",
        Map(&[
            ("#type", Str("checkbox")),
            ("#title", Map(&[("$t", Str("Customize field HTML"))])),
            ("#default_value", Map(&[("$v", Str("enable.element_type"))])),
            ("#fieldset", Str("style_settings")),
        ]),
    ),
    (
        "element_type",
        Map(&[
            ("#title", Map(&[("$t", Str("HTML element"))])),
            ("#options", Map(&[("$v", Str("elements"))])),
            ("#type", Str("select")),
            ("#default_value", Map(&[("$v", Str("opt.element_type"))])),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str("Choose the HTML element to wrap around this field, e.g. H1, H2, etc."),
                )]),
            ),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[element_type_enable]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
            ("#fieldset", Str("style_settings")),
        ]),
    ),
    (
        "element_class_enable",
        Map(&[
            ("#type", Str("checkbox")),
            ("#title", Map(&[("$t", Str("Add HTML class"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[element_type_enable]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
            (
                "#default_value",
                Map(&[("$v", Str("enable.element_class"))]),
            ),
            ("#fieldset", Str("style_settings")),
        ]),
    ),
    (
        "element_class",
        Map(&[
            ("#title", Map(&[("$t", Str("CSS class"))])),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "You may use token substitutions from the rewriting section in this class.",
                    ),
                )]),
            ),
            ("#type", Str("textfield")),
            ("#default_value", Map(&[("$v", Str("opt.element_class"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[
                        (
                            ":input[name=\"options[element_type_enable]\"]",
                            Map(&[("checked", Bool(true))]),
                        ),
                        (
                            ":input[name=\"options[element_class_enable]\"]",
                            Map(&[("checked", Bool(true))]),
                        ),
                    ]),
                )]),
            ),
            ("#fieldset", Str("style_settings")),
        ]),
    ),
    (
        "element_label_type_enable",
        Map(&[
            ("#type", Str("checkbox")),
            ("#title", Map(&[("$t", Str("Customize label HTML"))])),
            (
                "#default_value",
                Map(&[("$v", Str("enable.element_label_type"))]),
            ),
            ("#fieldset", Str("style_settings")),
        ]),
    ),
    (
        "element_label_type",
        Map(&[
            ("#title", Map(&[("$t", Str("Label HTML element"))])),
            ("#options", Map(&[("$v", Str("elements"))])),
            ("#type", Str("select")),
            (
                "#default_value",
                Map(&[("$v", Str("opt.element_label_type"))]),
            ),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str("Choose the HTML element to wrap around this label, e.g. H1, H2, etc."),
                )]),
            ),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[element_label_type_enable]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
            ("#fieldset", Str("style_settings")),
        ]),
    ),
    (
        "element_label_class_enable",
        Map(&[
            ("#type", Str("checkbox")),
            ("#title", Map(&[("$t", Str("Add HTML class"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[element_label_type_enable]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
            (
                "#default_value",
                Map(&[("$v", Str("enable.element_label_class"))]),
            ),
            ("#fieldset", Str("style_settings")),
        ]),
    ),
    (
        "element_label_class",
        Map(&[
            ("#title", Map(&[("$t", Str("CSS class"))])),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "You may use token substitutions from the rewriting section in this class.",
                    ),
                )]),
            ),
            ("#type", Str("textfield")),
            (
                "#default_value",
                Map(&[("$v", Str("opt.element_label_class"))]),
            ),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[
                        (
                            ":input[name=\"options[element_label_type_enable]\"]",
                            Map(&[("checked", Bool(true))]),
                        ),
                        (
                            ":input[name=\"options[element_label_class_enable]\"]",
                            Map(&[("checked", Bool(true))]),
                        ),
                    ]),
                )]),
            ),
            ("#fieldset", Str("style_settings")),
        ]),
    ),
    (
        "element_wrapper_type_enable",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[("$t", Str("Customize field and label wrapper HTML"))]),
            ),
            (
                "#default_value",
                Map(&[("$v", Str("enable.element_wrapper_type"))]),
            ),
            ("#fieldset", Str("style_settings")),
        ]),
    ),
    (
        "element_wrapper_type",
        Map(&[
            ("#title", Map(&[("$t", Str("Wrapper HTML element"))])),
            ("#options", Map(&[("$v", Str("elements"))])),
            ("#type", Str("select")),
            (
                "#default_value",
                Map(&[("$v", Str("opt.element_wrapper_type"))]),
            ),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "Choose the HTML element to wrap around this field and label, e.g. H1, H2, etc. This may not be used if the field and label are not rendered together, such as with a table.",
                    ),
                )]),
            ),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[element_wrapper_type_enable]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
            ("#fieldset", Str("style_settings")),
        ]),
    ),
    (
        "element_wrapper_class_enable",
        Map(&[
            ("#type", Str("checkbox")),
            ("#title", Map(&[("$t", Str("Add HTML class"))])),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        ":input[name=\"options[element_wrapper_type_enable]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
            (
                "#default_value",
                Map(&[("$v", Str("enable.element_wrapper_class"))]),
            ),
            ("#fieldset", Str("style_settings")),
        ]),
    ),
    (
        "element_wrapper_class",
        Map(&[
            ("#title", Map(&[("$t", Str("CSS class"))])),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "You may use token substitutions from the rewriting section in this class.",
                    ),
                )]),
            ),
            ("#type", Str("textfield")),
            (
                "#default_value",
                Map(&[("$v", Str("opt.element_wrapper_class"))]),
            ),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[
                        (
                            ":input[name=\"options[element_wrapper_class_enable]\"]",
                            Map(&[("checked", Bool(true))]),
                        ),
                        (
                            ":input[name=\"options[element_wrapper_type_enable]\"]",
                            Map(&[("checked", Bool(true))]),
                        ),
                    ]),
                )]),
            ),
            ("#fieldset", Str("style_settings")),
        ]),
    ),
    (
        "element_default_classes",
        Map(&[
            ("#type", Str("checkbox")),
            ("#title", Map(&[("$t", Str("Add default classes"))])),
            (
                "#default_value",
                Map(&[("$v", Str("opt.element_default_classes"))]),
            ),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "Use default Views classes to identify the field, field label and field content.",
                    ),
                )]),
            ),
            ("#fieldset", Str("style_settings")),
        ]),
    ),
    (
        "alter",
        Map(&[
            ("#title", Map(&[("$t", Str("Rewrite results"))])),
            ("#type", Str("details")),
            ("#weight", Int(100)),
            ("#tree", Bool(true)),
            (
                "alter_text",
                Map(&[
                    ("#type", Str("checkbox")),
                    (
                        "#title",
                        Map(&[(
                            "$t",
                            Str("Override the output of this field with custom text"),
                        )]),
                    ),
                    (
                        "#default_value",
                        Map(&[("$v", Str("opt.alter.alter_text"))]),
                    ),
                ]),
            ),
            (
                "text",
                Map(&[
                    ("#title", Map(&[("$t", Str("Text"))])),
                    ("#type", Str("textarea")),
                    ("#default_value", Map(&[("$v", Str("opt.alter.text"))])),
                    (
                        "#description",
                        Map(&[
                            (
                                "$t",
                                Str(
                                    "The text to display for this field. You may enter data from this view as per the \"Replacement patterns\" below. You may include <a href=\"@twig_docs\">Twig</a> or the following allowed HTML tags: <code>@tags</code>",
                                ),
                            ),
                            (
                                "$args",
                                Map(&[
                                    ("@twig_docs", Str("https://twig.symfony.com/doc/3.x")),
                                    ("@tags", Map(&[("$v", Str("admin_tags"))])),
                                ]),
                            ),
                        ]),
                    ),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[alter][alter_text]\"]",
                                Map(&[("checked", Bool(true))]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "make_link",
                Map(&[
                    ("#type", Str("checkbox")),
                    (
                        "#title",
                        Map(&[("$t", Str("Output this field as a custom link"))]),
                    ),
                    ("#default_value", Map(&[("$v", Str("opt.alter.make_link"))])),
                ]),
            ),
            (
                "path",
                Map(&[
                    ("#title", Map(&[("$t", Str("Link path"))])),
                    ("#type", Str("textfield")),
                    ("#default_value", Map(&[("$v", Str("opt.alter.path"))])),
                    (
                        "#description",
                        Map(&[(
                            "$t",
                            Str(
                                "The Drupal path or absolute URL for this link. You may enter data from this view as per the \"Replacement patterns\" below.",
                            ),
                        )]),
                    ),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[alter][make_link]\"]",
                                Map(&[("checked", Bool(true))]),
                            )]),
                        )]),
                    ),
                    ("#maxlength", Int(255)),
                ]),
            ),
            (
                "absolute",
                Map(&[
                    ("#type", Str("checkbox")),
                    ("#title", Map(&[("$t", Str("Use absolute path"))])),
                    ("#default_value", Map(&[("$v", Str("opt.alter.absolute"))])),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[alter][make_link]\"]",
                                Map(&[("checked", Bool(true))]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "replace_spaces",
                Map(&[
                    ("#type", Str("checkbox")),
                    ("#title", Map(&[("$t", Str("Replace spaces with dashes"))])),
                    (
                        "#default_value",
                        Map(&[("$v", Str("opt.alter.replace_spaces"))]),
                    ),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[alter][make_link]\"]",
                                Map(&[("checked", Bool(true))]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "external",
                Map(&[
                    ("#type", Str("checkbox")),
                    ("#title", Map(&[("$t", Str("External server URL"))])),
                    ("#default_value", Map(&[("$v", Str("opt.alter.external"))])),
                    (
                        "#description",
                        Map(&[(
                            "$t",
                            Str(
                                "Links to an external server using a full URL: e.g. 'http://www.example.com' or 'www.example.com'.",
                            ),
                        )]),
                    ),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[alter][make_link]\"]",
                                Map(&[("checked", Bool(true))]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "path_case",
                Map(&[
                    ("#type", Str("select")),
                    ("#title", Map(&[("$t", Str("Transform the case"))])),
                    (
                        "#description",
                        Map(&[(
                            "$t",
                            Str(
                                "When printing URL paths, how to transform the case of the filter value.",
                            ),
                        )]),
                    ),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[alter][make_link]\"]",
                                Map(&[("checked", Bool(true))]),
                            )]),
                        )]),
                    ),
                    (
                        "#options",
                        Map(&[
                            ("none", Map(&[("$t", Str("No transform"))])),
                            ("upper", Map(&[("$t", Str("Upper case"))])),
                            ("lower", Map(&[("$t", Str("Lower case"))])),
                            ("ucfirst", Map(&[("$t", Str("Capitalize first letter"))])),
                            ("ucwords", Map(&[("$t", Str("Capitalize each word"))])),
                        ]),
                    ),
                    ("#default_value", Map(&[("$v", Str("opt.alter.path_case"))])),
                ]),
            ),
            (
                "link_class",
                Map(&[
                    ("#title", Map(&[("$t", Str("Link class"))])),
                    ("#type", Str("textfield")),
                    (
                        "#default_value",
                        Map(&[("$v", Str("opt.alter.link_class"))]),
                    ),
                    (
                        "#description",
                        Map(&[("$t", Str("The CSS class to apply to the link."))]),
                    ),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[alter][make_link]\"]",
                                Map(&[("checked", Bool(true))]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "alt",
                Map(&[
                    ("#title", Map(&[("$t", Str("Title text"))])),
                    ("#type", Str("textfield")),
                    ("#default_value", Map(&[("$v", Str("opt.alter.alt"))])),
                    (
                        "#description",
                        Map(&[(
                            "$t",
                            Str(
                                "Text to place as \"title\" text which most browsers display as a tooltip when hovering over the link.",
                            ),
                        )]),
                    ),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[alter][make_link]\"]",
                                Map(&[("checked", Bool(true))]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "rel",
                Map(&[
                    ("#title", Map(&[("$t", Str("Rel Text"))])),
                    ("#type", Str("textfield")),
                    ("#default_value", Map(&[("$v", Str("opt.alter.rel"))])),
                    (
                        "#description",
                        Map(&[(
                            "$t",
                            Str(
                                "Include Rel attribute for use in lightbox2 or other javascript utility.",
                            ),
                        )]),
                    ),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[alter][make_link]\"]",
                                Map(&[("checked", Bool(true))]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "prefix",
                Map(&[
                    ("#title", Map(&[("$t", Str("Prefix text"))])),
                    ("#type", Str("textfield")),
                    ("#default_value", Map(&[("$v", Str("opt.alter.prefix"))])),
                    (
                        "#description",
                        Map(&[(
                            "$t",
                            Str("Any text to display before this link. You may include HTML."),
                        )]),
                    ),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[alter][make_link]\"]",
                                Map(&[("checked", Bool(true))]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "suffix",
                Map(&[
                    ("#title", Map(&[("$t", Str("Suffix text"))])),
                    ("#type", Str("textfield")),
                    ("#default_value", Map(&[("$v", Str("opt.alter.suffix"))])),
                    (
                        "#description",
                        Map(&[(
                            "$t",
                            Str("Any text to display after this link. You may include HTML."),
                        )]),
                    ),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[alter][make_link]\"]",
                                Map(&[("checked", Bool(true))]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "target",
                Map(&[
                    ("#title", Map(&[("$t", Str("Target"))])),
                    ("#type", Str("textfield")),
                    ("#default_value", Map(&[("$v", Str("opt.alter.target"))])),
                    (
                        "#description",
                        Map(&[(
                            "$t",
                            Str(
                                "Target of the link, such as _blank, _parent or an iframe's name. This field is rarely used.",
                            ),
                        )]),
                    ),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[alter][make_link]\"]",
                                Map(&[("checked", Bool(true))]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "help",
                Map(&[
                    ("#type", Str("details")),
                    ("#title", Map(&[("$t", Str("Replacement patterns"))])),
                    ("#value", Map(&[("$v", Str("token_help"))])),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            List(&[
                                Map(&[(
                                    ":input[name=\"options[alter][make_link]\"]",
                                    Map(&[("checked", Bool(true))]),
                                )]),
                                Map(&[(
                                    ":input[name=\"options[alter][alter_text]\"]",
                                    Map(&[("checked", Bool(true))]),
                                )]),
                                Map(&[(
                                    ":input[name=\"options[alter][more_link]\"]",
                                    Map(&[("checked", Bool(true))]),
                                )]),
                            ]),
                        )]),
                    ),
                ]),
            ),
            (
                "trim",
                Map(&[
                    ("#type", Str("checkbox")),
                    (
                        "#title",
                        Map(&[(
                            "$t",
                            Str("Trim this field to a maximum number of characters"),
                        )]),
                    ),
                    ("#default_value", Map(&[("$v", Str("opt.alter.trim"))])),
                ]),
            ),
            (
                "max_length",
                Map(&[
                    (
                        "#title",
                        Map(&[("$t", Str("Maximum number of characters"))]),
                    ),
                    ("#type", Str("textfield")),
                    (
                        "#default_value",
                        Map(&[("$v", Str("opt.alter.max_length"))]),
                    ),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[alter][trim]\"]",
                                Map(&[("checked", Bool(true))]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "word_boundary",
                Map(&[
                    ("#type", Str("checkbox")),
                    (
                        "#title",
                        Map(&[("$t", Str("Trim only on a word boundary"))]),
                    ),
                    (
                        "#description",
                        Map(&[(
                            "$t",
                            Str(
                                "If checked, this field be trimmed only on a word boundary. This is guaranteed to be the maximum characters stated or less. If there are no word boundaries this could trim a field to nothing.",
                            ),
                        )]),
                    ),
                    (
                        "#default_value",
                        Map(&[("$v", Str("opt.alter.word_boundary"))]),
                    ),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[alter][trim]\"]",
                                Map(&[("checked", Bool(true))]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "ellipsis",
                Map(&[
                    ("#type", Str("checkbox")),
                    (
                        "#title",
                        Map(&[("$t", Str("Add \"…\" at the end of trimmed text"))]),
                    ),
                    ("#default_value", Map(&[("$v", Str("opt.alter.ellipsis"))])),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[alter][trim]\"]",
                                Map(&[("checked", Bool(true))]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "more_link",
                Map(&[
                    ("#type", Str("checkbox")),
                    (
                        "#title",
                        Map(&[("$t", Str("Add a read-more link if output is trimmed"))]),
                    ),
                    ("#default_value", Map(&[("$v", Str("opt.alter.more_link"))])),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[alter][trim]\"]",
                                Map(&[("checked", Bool(true))]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "more_link_text",
                Map(&[
                    ("#type", Str("textfield")),
                    ("#title", Map(&[("$t", Str("More link label"))])),
                    (
                        "#default_value",
                        Map(&[("$v", Str("opt.alter.more_link_text"))]),
                    ),
                    (
                        "#description",
                        Map(&[("$t", Str("You may use the \"Replacement patterns\" above."))]),
                    ),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[
                                (
                                    ":input[name=\"options[alter][trim]\"]",
                                    Map(&[("checked", Bool(true))]),
                                ),
                                (
                                    ":input[name=\"options[alter][more_link]\"]",
                                    Map(&[("checked", Bool(true))]),
                                ),
                            ]),
                        )]),
                    ),
                ]),
            ),
            (
                "more_link_path",
                Map(&[
                    ("#type", Str("textfield")),
                    ("#title", Map(&[("$t", Str("More link path"))])),
                    (
                        "#default_value",
                        Map(&[("$v", Str("opt.alter.more_link_path"))]),
                    ),
                    (
                        "#description",
                        Map(&[(
                            "$t",
                            Str(
                                "This can be an internal Drupal path such as node/add or an external URL such as \"https://www.drupal.org\". You may use the \"Replacement patterns\" above.",
                            ),
                        )]),
                    ),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[
                                (
                                    ":input[name=\"options[alter][trim]\"]",
                                    Map(&[("checked", Bool(true))]),
                                ),
                                (
                                    ":input[name=\"options[alter][more_link]\"]",
                                    Map(&[("checked", Bool(true))]),
                                ),
                            ]),
                        )]),
                    ),
                ]),
            ),
            (
                "html",
                Map(&[
                    ("#type", Str("checkbox")),
                    ("#title", Map(&[("$t", Str("Field can contain HTML"))])),
                    (
                        "#description",
                        Map(&[(
                            "$t",
                            Str(
                                "An HTML corrector will be run to ensure HTML tags are properly closed after trimming.",
                            ),
                        )]),
                    ),
                    ("#default_value", Map(&[("$v", Str("opt.alter.html"))])),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[alter][trim]\"]",
                                Map(&[("checked", Bool(true))]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "strip_tags",
                Map(&[
                    ("#type", Str("checkbox")),
                    ("#title", Map(&[("$t", Str("Strip HTML tags"))])),
                    (
                        "#default_value",
                        Map(&[("$v", Str("opt.alter.strip_tags"))]),
                    ),
                ]),
            ),
            (
                "preserve_tags",
                Map(&[
                    ("#type", Str("textfield")),
                    ("#title", Map(&[("$t", Str("Preserve certain tags"))])),
                    (
                        "#description",
                        Map(&[(
                            "$t",
                            Str(
                                "List the tags that need to be preserved during the stripping process. example &quot;&lt;p&gt; &lt;br&gt;&quot; which will preserve all p and br elements",
                            ),
                        )]),
                    ),
                    (
                        "#default_value",
                        Map(&[("$v", Str("opt.alter.preserve_tags"))]),
                    ),
                    (
                        "#states",
                        Map(&[(
                            "visible",
                            Map(&[(
                                ":input[name=\"options[alter][strip_tags]\"]",
                                Map(&[("checked", Bool(true))]),
                            )]),
                        )]),
                    ),
                ]),
            ),
            (
                "trim_whitespace",
                Map(&[
                    ("#type", Str("checkbox")),
                    ("#title", Map(&[("$t", Str("Remove whitespace"))])),
                    (
                        "#default_value",
                        Map(&[("$v", Str("opt.alter.trim_whitespace"))]),
                    ),
                ]),
            ),
            (
                "nl2br",
                Map(&[
                    ("#type", Str("checkbox")),
                    (
                        "#title",
                        Map(&[("$t", Str("Convert newlines to HTML &lt;br&gt; tags"))]),
                    ),
                    ("#default_value", Map(&[("$v", Str("opt.alter.nl2br"))])),
                ]),
            ),
        ]),
    ),
    (
        "empty_field_behavior",
        Map(&[
            ("#type", Str("details")),
            ("#title", Map(&[("$t", Str("No results behavior"))])),
            ("#weight", Int(100)),
        ]),
    ),
    (
        "empty",
        Map(&[
            ("#type", Str("textarea")),
            ("#title", Map(&[("$t", Str("No results text"))])),
            ("#default_value", Map(&[("$v", Str("opt.empty"))])),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "Provide text to display if this field contains an empty result. You may include HTML. You may enter data from this view as per the \"Replacement patterns\" in the \"Rewrite Results\" section above.",
                    ),
                )]),
            ),
            ("#fieldset", Str("empty_field_behavior")),
        ]),
    ),
    (
        "empty_zero",
        Map(&[
            ("#type", Str("checkbox")),
            ("#title", Map(&[("$t", Str("Count the number 0 as empty"))])),
            ("#default_value", Map(&[("$v", Str("opt.empty_zero"))])),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "Enable to display the \"no results text\" if the field contains the number 0.",
                    ),
                )]),
            ),
            ("#fieldset", Str("empty_field_behavior")),
        ]),
    ),
    (
        "hide_empty",
        Map(&[
            ("#type", Str("checkbox")),
            ("#title", Map(&[("$t", Str("Hide if empty"))])),
            ("#default_value", Map(&[("$v", Str("opt.hide_empty"))])),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "Enable to hide this field if it is empty. Note that the field label or rewritten output may still be displayed. To hide labels, check the style or row style settings for empty fields. To hide rewritten content, check the \"Hide rewriting if empty\" checkbox.",
                    ),
                )]),
            ),
            ("#fieldset", Str("empty_field_behavior")),
        ]),
    ),
    (
        "hide_alter_empty",
        Map(&[
            ("#type", Str("checkbox")),
            ("#title", Map(&[("$t", Str("Hide rewriting if empty"))])),
            (
                "#default_value",
                Map(&[("$v", Str("opt.hide_alter_empty"))]),
            ),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str("Do not display rewritten content if this field is empty."),
                )]),
            ),
            ("#fieldset", Str("empty_field_behavior")),
        ]),
    ),
]);

const ENTITY_FIELD: Val = Map(&[
    (
        "click_sort_column",
        Map(&[
            ("#type", Str("select")),
            (
                "#title",
                Map(&[("$t", Str("Column used for click sorting"))]),
            ),
            ("#options", Map(&[("$v", Str("columns"))])),
            (
                "#default_value",
                Map(&[("$v", Str("opt.click_sort_column"))]),
            ),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "Used by Style: Table to determine the actual column to click sort the field on. The default is usually fine.",
                    ),
                )]),
            ),
        ]),
    ),
    (
        "type",
        Map(&[
            ("#type", Str("select")),
            ("#title", Map(&[("$t", Str("Formatter"))])),
            ("#options", Map(&[("$v", Str("formatters"))])),
            ("#default_value", Map(&[("$v", Str("opt.type"))])),
            ("#ajax", Map(&[("url", Map(&[("$v", Str("form_url"))]))])),
            ("#submit", List(&[Str("::submitTemporaryForm")])),
            ("#executes_submit_callback", Bool(true)),
        ]),
    ),
    (
        "field_api_classes",
        Map(&[
            ("#title", Map(&[("$t", Str("Use field template"))])),
            ("#type", Str("checkbox")),
            (
                "#default_value",
                Map(&[("$v", Str("opt.field_api_classes"))]),
            ),
            (
                "#description",
                Map(&[(
                    "$t",
                    Str(
                        "If checked, field api classes will be added by field templates. This is not recommended unless your CSS depends upon these classes. If not checked, template will not be used.",
                    ),
                )]),
            ),
            ("#fieldset", Str("style_settings")),
            ("#weight", Int(20)),
        ]),
    ),
]);

const FILTER_EXPOSE_BUTTON: Val = Map(&[(
    "expose_button",
    Map(&[
        ("#prefix", Str("<div class=\"views-expose clearfix\">")),
        ("#suffix", Str("</div>")),
        ("#weight", Int(-200)),
        (
            "checkbox",
            Map(&[
                ("#theme_wrappers", List(&[Str("container")])),
                ("#attributes", Map(&[("class", List(&[Str("js-only")]))])),
                (
                    "checkbox",
                    Map(&[
                        (
                            "#title",
                            Map(&[(
                                "$t",
                                Str("Expose this filter to visitors, to allow them to change it"),
                            )]),
                        ),
                        ("#type", Str("checkbox")),
                        ("#default_value", Map(&[("$v", Str("exposed_int"))])),
                    ]),
                ),
            ]),
        ),
        (
            "markup",
            Map(&[
                ("$if", Str("!opt.exposed")),
                (
                    "#markup",
                    Map(&[(
                        "$concat",
                        List(&[
                            Str("<div class=\"description exposed-description\">"),
                            Map(&[(
                                "$t",
                                Str(
                                    "This filter is not exposed. Expose it to allow the users to change it.",
                                ),
                            )]),
                            Str("</div>"),
                        ]),
                    )]),
                ),
            ]),
        ),
        (
            "markup|exposed",
            Map(&[
                ("$if", Str("opt.exposed")),
                (
                    "#markup",
                    Map(&[(
                        "$concat",
                        List(&[
                            Str("<div class=\"description exposed-description\">"),
                            Map(&[(
                                "$t",
                                Str(
                                    "This filter is exposed. If you hide it, users will not be able to change it.",
                                ),
                            )]),
                            Str("</div>"),
                        ]),
                    )]),
                ),
            ]),
        ),
        (
            "button",
            Map(&[
                ("#limit_validation_errors", List(&[])),
                ("#type", Str("submit")),
                ("#value", Map(&[("$v", Str("expose_button_label"))])),
                ("#submit", List(&[Str("::displayExposedForm")])),
            ]),
        ),
    ]),
)]);

const FILTER_GROUP_BUTTON: Val = Map(&[(
    "group_button",
    Map(&[
        ("#prefix", Str("<div class=\"views-grouped clearfix\">")),
        ("#suffix", Str("</div>")),
        ("#weight", Int(-190)),
        (
            "radios",
            Map(&[
                ("#theme_wrappers", List(&[Str("container")])),
                ("#attributes", Map(&[("class", List(&[Str("js-only")]))])),
                (
                    "radios",
                    Map(&[
                        ("#title", Map(&[("$t", Str("Filter type to expose"))])),
                        (
                            "#description",
                            Map(&[(
                                "$t",
                                Str(
                                    "Grouped filters allow a choice between predefined operator|value pairs.",
                                ),
                            )]),
                        ),
                        ("#type", Str("radios")),
                        (
                            "#options",
                            List(&[
                                Map(&[("$t", Str("Single filter"))]),
                                Map(&[("$t", Str("Grouped filters"))]),
                            ]),
                        ),
                        ("#default_value", Int(0)),
                    ]),
                ),
            ]),
        ),
        (
            "markup",
            Map(&[(
                "#markup",
                Map(&[(
                    "$concat",
                    List(&[
                        Str("<div class=\"description grouped-description\">"),
                        Map(&[(
                            "$t",
                            Str(
                                "Grouped filters allow a choice between predefined operator|value pairs.",
                            ),
                        )]),
                        Str("</div>"),
                    ]),
                )]),
            )]),
        ),
        (
            "button",
            Map(&[
                ("#limit_validation_errors", List(&[])),
                ("#type", Str("submit")),
                ("#value", Map(&[("$t", Str("Grouped filters"))])),
                ("#submit", List(&[Str("::buildGroupForm")])),
            ]),
        ),
    ]),
)]);

const FILTER_OPERATOR: Val = Map(&[(
    "operator",
    Map(&[
        ("#type", Map(&[("$v", Str("operator_type"))])),
        ("#title", Map(&[("$t", Str("Operator"))])),
        ("#default_value", Map(&[("$v", Str("opt.operator"))])),
        ("#options", Map(&[("$v", Str("operators"))])),
        (
            "#prefix",
            Str("<div class=\"views-group-box views-left-30\">"),
        ),
        ("#suffix", Str("</div>")),
    ]),
)]);

const FILTER_VALUE_STRING: Val = Map(&[(
    "value",
    Map(&[
        ("#type", Str("textfield")),
        ("#title", Map(&[("$t", Str("Value"))])),
        ("#size", Int(30)),
        ("#default_value", Map(&[("$v", Str("opt.value"))])),
        ("#states", Map(&[("$v", Str("value_states"))])),
        (
            "#prefix",
            Str("<div class=\"views-group-box views-right-70\">"),
        ),
        ("#suffix", Str("</div>")),
    ]),
)]);

const FILTER_EXPOSE: Val = Map(&[(
    "expose",
    Map(&[
        ("#flatten", Bool(true)),
        (
            "required",
            Map(&[
                ("$if", Str("!always_required")),
                ("#type", Str("checkbox")),
                ("#title", Map(&[("$t", Str("Required"))])),
                ("#default_value", Map(&[("$v", Str("opt.expose.required"))])),
            ]),
        ),
        (
            "required|value",
            Map(&[
                ("$if", Str("always_required")),
                ("#type", Str("value")),
                ("#value", Bool(true)),
            ]),
        ),
        (
            "label",
            Map(&[
                ("#type", Str("textfield")),
                ("#default_value", Map(&[("$v", Str("opt.expose.label"))])),
                ("#title", Map(&[("$t", Str("Label"))])),
                ("#size", Int(40)),
            ]),
        ),
        (
            "description",
            Map(&[
                ("#type", Str("textfield")),
                (
                    "#default_value",
                    Map(&[("$v", Str("opt.expose.description"))]),
                ),
                ("#title", Map(&[("$t", Str("Description"))])),
                ("#size", Int(60)),
            ]),
        ),
        (
            "use_operator",
            Map(&[
                ("$if", Str("has_operator")),
                ("#type", Str("checkbox")),
                ("#title", Map(&[("$t", Str("Expose operator"))])),
                (
                    "#description",
                    Map(&[("$t", Str("Allow the user to choose the operator."))]),
                ),
                ("#default_value", Map(&[("$v", Str("use_operator"))])),
            ]),
        ),
        (
            "operator_limit_selection",
            Map(&[
                ("$if", Str("many_operators")),
                ("#type", Str("checkbox")),
                (
                    "#title",
                    Map(&[("$t", Str("Limit the available operators"))]),
                ),
                (
                    "#description",
                    Map(&[(
                        "$t",
                        Str("Limit the available operators to be shown on the exposed filter."),
                    )]),
                ),
                (
                    "#default_value",
                    Map(&[("$v", Str("operator_limit_selection"))]),
                ),
                (
                    "#states",
                    Map(&[(
                        "visible",
                        Map(&[(
                            ":input[name=\"options[expose][use_operator]\"]",
                            Map(&[("checked", Bool(true))]),
                        )]),
                    )]),
                ),
            ]),
        ),
        (
            "operator_list",
            Map(&[
                ("$if", Str("many_operators")),
                ("#type", Str("select")),
                ("#title", Map(&[("$t", Str("Restrict operators to"))])),
                (
                    "#default_value",
                    Map(&[("$v", Str("opt.expose.operator_list"))]),
                ),
                ("#options", Map(&[("$v", Str("operators"))])),
                ("#multiple", Bool(true)),
                (
                    "#description",
                    Map(&[("$t", Str("Selecting none will make all of them available."))]),
                ),
                (
                    "#states",
                    Map(&[(
                        "visible",
                        Map(&[
                            (
                                ":input[name=\"options[expose][operator_limit_selection]\"]",
                                Map(&[("checked", Bool(true))]),
                            ),
                            (
                                ":input[name=\"options[expose][use_operator]\"]",
                                Map(&[("checked", Bool(true))]),
                            ),
                        ]),
                    )]),
                ),
            ]),
        ),
        (
            "operator_id",
            Map(&[
                ("$if", Str("has_operator")),
                ("#type", Str("textfield")),
                (
                    "#default_value",
                    Map(&[("$v", Str("opt.expose.operator_id"))]),
                ),
                ("#title", Map(&[("$t", Str("Operator identifier"))])),
                ("#size", Int(40)),
                (
                    "#description",
                    Map(&[(
                        "$t",
                        Str("This will appear in the URL after the ? to identify this operator."),
                    )]),
                ),
                (
                    "#states",
                    Map(&[(
                        "visible",
                        Map(&[(
                            ":input[name=\"options[expose][use_operator]\"]",
                            Map(&[("checked", Bool(true))]),
                        )]),
                    )]),
                ),
            ]),
        ),
        (
            "operator_id|value",
            Map(&[
                ("$if", Str("!has_operator")),
                ("#type", Str("value")),
                ("#value", Str("")),
            ]),
        ),
        (
            "multiple",
            Map(&[
                ("$if", Str("!always_multiple")),
                ("#type", Str("checkbox")),
                ("#title", Map(&[("$t", Str("Allow multiple selections"))])),
                (
                    "#description",
                    Map(&[("$t", Str("Enable to allow users to select multiple items."))]),
                ),
                ("#default_value", Map(&[("$v", Str("opt.expose.multiple"))])),
            ]),
        ),
        (
            "remember",
            Map(&[
                ("#type", Str("checkbox")),
                ("#title", Map(&[("$t", Str("Remember the last selection"))])),
                (
                    "#description",
                    Map(&[(
                        "$t",
                        Str("Enable to remember the last selection made by the user."),
                    )]),
                ),
                ("#default_value", Map(&[("$v", Str("opt.expose.remember"))])),
            ]),
        ),
        (
            "remember_roles",
            Map(&[
                ("#type", Str("checkboxes")),
                ("#title", Map(&[("$t", Str("User roles"))])),
                (
                    "#description",
                    Map(&[(
                        "$t",
                        Str(
                            "Remember exposed selection only for the selected user role(s). If you select no roles, the exposed data will never be stored.",
                        ),
                    )]),
                ),
                (
                    "#default_value",
                    Map(&[("$v", Str("opt.expose.remember_roles"))]),
                ),
                ("#options", Map(&[("$v", Str("roles"))])),
                (
                    "#states",
                    Map(&[(
                        "invisible",
                        Map(&[(
                            ":input[name=\"options[expose][remember]\"]",
                            Map(&[("checked", Bool(false))]),
                        )]),
                    )]),
                ),
            ]),
        ),
        (
            "identifier",
            Map(&[
                ("#type", Str("textfield")),
                (
                    "#default_value",
                    Map(&[("$v", Str("opt.expose.identifier"))]),
                ),
                ("#title", Map(&[("$t", Str("Filter identifier"))])),
                ("#size", Int(40)),
                (
                    "#description",
                    Map(&[
                        (
                            "$t",
                            Str(
                                "This will appear in the URL after the ? to identify this filter. Cannot be blank. Only letters, digits and the dot (\".\"), hyphen (\"-\"), underscore (\"_\"), and tilde (\"~\") characters are allowed. @reserved_identifiers are reserved words and cannot be used.",
                            ),
                        ),
                        (
                            "$args",
                            Map(&[(
                                "@reserved_identifiers",
                                Str(
                                    "\"value\", \"q\", \"destination\", \"_format\", \"_wrapper_format\", \"token\"",
                                ),
                            )]),
                        ),
                    ]),
                ),
            ]),
        ),
        (
            "placeholder",
            Map(&[
                ("$if", Str("is_string")),
                ("#type", Str("textfield")),
                (
                    "#default_value",
                    Map(&[("$v", Str("opt.expose.placeholder"))]),
                ),
                ("#title", Map(&[("$t", Str("Placeholder"))])),
                ("#size", Int(40)),
                (
                    "#description",
                    Map(&[(
                        "$t",
                        Str("Hint text that appears inside the field when empty."),
                    )]),
                ),
            ]),
        ),
    ]),
)]);

const FORMATTER_STRING: Val = Map(&[
    (
        "link_to_entity",
        Map(&[
            ("#type", Str("checkbox")),
            (
                "#title",
                Map(&[
                    ("$t", Str("Link to the @entity_label")),
                    (
                        "$args",
                        Map(&[("@entity_label", Map(&[("$v", Str("entity_label"))]))]),
                    ),
                ]),
            ),
            (
                "#default_value",
                Map(&[("$v", Str("settings.link_to_entity"))]),
            ),
        ]),
    ),
    (
        "link_rel",
        Map(&[
            ("#type", Str("radios")),
            ("#title", Map(&[("$t", Str("Link destination"))])),
            (
                "#options",
                Map(&[
                    (
                        "canonical",
                        Map(&[
                            ("$t", Str("Link to view the @entity_label")),
                            (
                                "$args",
                                Map(&[("@entity_label", Map(&[("$v", Str("entity_label"))]))]),
                            ),
                        ]),
                    ),
                    (
                        "edit-form",
                        Map(&[
                            ("$t", Str("Link to edit the @entity_label")),
                            (
                                "$args",
                                Map(&[("@entity_label", Map(&[("$v", Str("entity_label"))]))]),
                            ),
                        ]),
                    ),
                ]),
            ),
            (
                "#states",
                Map(&[(
                    "visible",
                    Map(&[(
                        "input[name=\"options[settings][link_to_entity]\"]",
                        Map(&[("checked", Bool(true))]),
                    )]),
                )]),
            ),
            ("#default_value", Map(&[("$v", Str("settings.link_rel"))])),
            ("#access", Bool(true)),
        ]),
    ),
]);

const FORMATTER_ENTITY_REFERENCE_LABEL: Val = Map(&[(
    "link",
    Map(&[
        (
            "#title",
            Map(&[("$t", Str("Link label to the referenced entity"))]),
        ),
        ("#type", Str("checkbox")),
        ("#default_value", Map(&[("$v", Str("settings.link"))])),
    ]),
)]);

const FORMATTER_NUMBER_INTEGER: Val = Map(&[
    (
        "thousand_separator",
        Map(&[
            ("#type", Str("select")),
            ("#title", Map(&[("$t", Str("Thousand marker"))])),
            (
                "#options",
                Map(&[
                    ("", Map(&[("$t", Str("- None -"))])),
                    (".", Map(&[("$t", Str("Decimal point"))])),
                    (",", Map(&[("$t", Str("Comma"))])),
                    (" ", Map(&[("$t", Str("Space"))])),
                    ("\u{2009}", Map(&[("$t", Str("Thin space"))])),
                    ("'", Map(&[("$t", Str("Apostrophe"))])),
                ]),
            ),
            (
                "#default_value",
                Map(&[("$v", Str("settings.thousand_separator"))]),
            ),
            ("#weight", Int(0)),
        ]),
    ),
    (
        "prefix_suffix",
        Map(&[
            ("#type", Str("checkbox")),
            ("#title", Map(&[("$t", Str("Display prefix and suffix"))])),
            (
                "#default_value",
                Map(&[("$v", Str("settings.prefix_suffix"))]),
            ),
            ("#weight", Int(10)),
        ]),
    ),
]);
