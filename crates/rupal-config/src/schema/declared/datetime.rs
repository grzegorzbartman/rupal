//! Config schema of `datetime` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

crate::config_schema! {
    provider: "datetime",
    kind: Module,
    file: "datetime.schema",
    types: {
        "field.storage_settings.datetime": {
            type: "mapping",
            label: "Datetime settings",
            mapping: {
                datetime_type: { type: "string", label: "Date type" },
            },
        },
        "field.value.datetime": {
            type: "mapping",
            label: "Default value",
            mapping: {
                default_date_type: { type: "string", label: "Default date type" },
                default_date: { type: "string", label: "Default date value" },
            },
        },
        "field.formatter.settings.datetime_base": {
            type: "mapping",
            mapping: {
                timezone_override: { type: "string", label: "Time zone override" },
            },
        },
        "field.formatter.settings.datetime_default": {
            type: "field.formatter.settings.datetime_base",
            label: "Datetime default display format settings",
            mapping: {
                format_type: { type: "string", label: "Date format" },
            },
        },
        "field.formatter.settings.datetime_plain": {
            type: "field.formatter.settings.datetime_base",
            label: "Datetime plain display format settings",
        },
        "field.formatter.settings.datetime_custom": {
            type: "field.formatter.settings.datetime_base",
            label: "Datetime custom display format settings",
            mapping: {
                date_format: { type: "date_format", label: "Date/time format" },
            },
        },
        "field.formatter.settings.datetime_time_ago": {
            type: "mapping",
            label: "Datetime time ago display format settings",
            mapping: {
                future_format: { type: "required_label", label: "Future format" },
                past_format: { type: "required_label", label: "Past format" },
                granularity: { type: "integer", label: "Granularity" },
            },
        },
        "field.widget.settings.datetime_datelist": {
            type: "mapping",
            label: "Datetime select list display format settings",
            mapping: {
                increment: { type: "integer", label: "Time increments" },
                date_order: { type: "string", label: "Date part order" },
                time_type: { type: "string", label: "Time type" },
            },
        },
        "field.widget.settings.datetime_default": { type: "mapping", label: "Datetime default display format settings" },
    },
}

crate::config_schema! {
    provider: "datetime",
    kind: Module,
    file: "datetime.views.schema",
    types: {
        "views.argument.datetime": { type: "views.argument.date" },
        "views.argument.datetime_day": { type: "views.argument.datetime" },
        "views.argument.datetime_full_date": { type: "views.argument.datetime" },
        "views.argument.datetime_month": { type: "views.argument.datetime" },
        "views.argument.datetime_week": { type: "views.argument.datetime" },
        "views.argument.datetime_year": { type: "views.argument.datetime" },
        "views.argument.datetime_year_month": { type: "views.argument.datetime" },
        "views.filter.datetime": { type: "views.filter.date" },
        "views.filter_value.datetime": { type: "views.filter_value.date" },
        "views.sort.datetime": { type: "views.sort.date" },
        "views.sort_expose.datetime": { type: "views.sort_expose.date" },
    },
}
