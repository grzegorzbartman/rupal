//! Config schema of `core` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

crate::config_schema! {
    provider: "core",
    kind: Core,
    file: "core.data_types.schema",
    types: {
        undefined: { label: "Undefined", class: "\\Drupal\\Core\\Config\\Schema\\Undefined" },
        ignore: { label: "Ignore", class: "\\Drupal\\Core\\Config\\Schema\\Ignore" },
        boolean: {
            label: "Boolean",
            class: "\\Drupal\\Core\\TypedData\\Plugin\\DataType\\BooleanData",
        },
        enum: {
            label: "Enum",
            class: "\\Drupal\\Core\\TypedData\\Plugin\\DataType\\Enum",
        },
        email: {
            label: "Email",
            class: "\\Drupal\\Core\\TypedData\\Plugin\\DataType\\Email",
            constraints: {
                Email: { message: "%value is not a valid email address." },
            },
        },
        integer: {
            label: "Integer",
            class: "\\Drupal\\Core\\TypedData\\Plugin\\DataType\\IntegerData",
        },
        timestamp: {
            label: "Timestamp",
            class: "\\Drupal\\Core\\TypedData\\Plugin\\DataType\\Timestamp",
        },
        float: {
            label: "Float",
            class: "\\Drupal\\Core\\TypedData\\Plugin\\DataType\\FloatData",
        },
        string: {
            label: "String",
            class: "\\Drupal\\Core\\TypedData\\Plugin\\DataType\\StringData",
        },
        uri: { label: "Uri", class: "\\Drupal\\Core\\TypedData\\Plugin\\DataType\\Uri" },
        mapping: {
            label: "Mapping",
            class: "\\Drupal\\Core\\Config\\Schema\\Mapping",
            definition_class: "\\Drupal\\Core\\TypedData\\MapDataDefinition",
            mapping: {},
            constraints: {
                ValidKeys: { allowedKeys: "<infer>" },
            },
        },
        sequence: {
            label: "Sequence",
            class: "\\Drupal\\Core\\Config\\Schema\\Sequence",
            definition_class: "\\Drupal\\Core\\Config\\Schema\\SequenceDataDefinition",
        },
        label: {
            type: "string",
            label: "Optional label",
            translatable: true,
            constraints: {
                Regex: {
                    pattern: "/([^\\PC])/u",
                    match: false,
                    message: "Labels are not allowed to span multiple lines or contain control characters.",
                },
            },
        },
        required_label: {
            type: "label",
            label: "Label",
            constraints: {
                NotBlank: {},
            },
        },
        plural_label: {
            type: "label",
            label: "Plural variants",
            constraints: {
                Regex: {
                    pattern: "/([^\\PC\\x03])/u",
                    match: false,
                    message: "Labels are not allowed to span multiple lines or contain control characters.",
                },
            },
        },
        path: { type: "string", label: "Path" },
        text: {
            type: "string",
            label: "Text",
            translatable: true,
            constraints: {
                Regex: {
                    pattern: "/([^\\PC\\x09\\x0a\\x0d])/u",
                    match: false,
                    message: "Text is not allowed to contain control characters, only visible characters.",
                },
            },
        },
        uuid: {
            type: "string",
            label: "UUID",
            constraints: {
                Uuid: {},
            },
        },
        date_format: {
            type: "string",
            label: "Date format",
            translatable: true,
            "translation context": "PHP date format",
        },
        color_hex: {
            type: "string",
            label: "Color",
            constraints: {
                Regex: {
                    pattern: "/^[#]?([0-9a-fA-F]{3}){1,2}$/",
                    message: "%value is not a valid hexadecimal color.",
                },
            },
        },
        machine_name: {
            type: "string",
            label: "Machine name",
            constraints: {
                Regex: {
                    pattern: "/^[a-z0-9_]+$/",
                    message: "The %value machine name is not valid.",
                },
                Length: { max: 166 },
            },
        },
        langcode: {
            type: "string",
            label: "Language code",
            constraints: {
                NotNull: {},
                Choice: {
                    callback: "Drupal\\Core\\TypedData\\Plugin\\DataType\\LanguageReference::getAllValidLangcodes",
                },
            },
        },
        bytes: {
            type: "string",
            label: "Bytes",
            constraints: {
                Callback: {
                    callback: ["\\Drupal\\Component\\Utility\\Bytes", "validateConstraint"],
                },
            },
        },
        weight: {
            type: "integer",
            label: "Weight",
            constraints: {
                Range: { min: (-2147483648), max: 2147483647 },
                FullyValidatable: null,
            },
        },
        _core_config_info: {
            type: "mapping",
            mapping: {
                default_config_hash: {
                    type: "string",
                    label: "Default configuration hash",
                    constraints: {
                        NotNull: {},
                        Regex: { pattern: "/^[a-zA-Z0-9\\-_]+$/" },
                        Length: { exactly: 43 },
                    },
                },
            },
            constraints: {
                ValidKeys: {
                    allowedKeys: ["default_config_hash"],
                },
            },
        },
        config_object: {
            type: "mapping",
            mapping: {
                _core: { requiredKey: false, type: "_core_config_info" },
                langcode: { requiredKey: false, type: "langcode" },
            },
            constraints: { LangcodeRequiredIfTranslatableValues: null },
        },
        mail: {
            type: "mapping",
            label: "Mail",
            mapping: {
                subject: { type: "required_label", label: "Subject" },
                body: { type: "text", label: "Body" },
            },
        },
        filter: {
            type: "mapping",
            label: "Filter",
            mapping: {
                id: {
                    type: "string",
                    label: "ID",
                    constraints: {
                        PluginExists: {
                            manager: "plugin.manager.filter",
                            interface: "Drupal\\filter\\Plugin\\FilterInterface",
                        },
                    },
                },
                provider: { type: "string", label: "Provider" },
                status: { type: "boolean", label: "Status" },
                weight: { type: "weight", label: "Weight" },
                settings: { type: "filter_settings.[%parent.id]" },
            },
        },
        action_configuration_default: {
            type: "sequence",
            label: "Action configuration",
            sequence: { type: "string" },
        },
        theme_settings: {
            type: "config_object",
            mapping: {
                favicon: {
                    type: "mapping",
                    label: "Shortcut icon settings",
                    mapping: {
                        mimetype: { type: "string", label: "MIME type" },
                        path: { type: "string", label: "Path" },
                        url: { type: "string", label: "URL" },
                        use_default: {
                            type: "boolean",
                            label: "Use the default shortcut icon supplied by the theme",
                        },
                    },
                },
                features: {
                    type: "mapping",
                    label: "Optional features",
                    mapping: {
                        comment_user_picture: { type: "boolean", label: "User pictures in comments" },
                        comment_user_verification: {
                            type: "boolean",
                            label: "User verification status in comments",
                        },
                        favicon: { type: "boolean", label: "Shortcut icon" },
                        logo: { type: "boolean", label: "Logo" },
                        name: { type: "boolean", label: "Site name" },
                        node_user_picture: { type: "boolean", label: "User pictures in posts" },
                        slogan: { type: "boolean", label: "Site slogan" },
                    },
                },
                logo: {
                    type: "mapping",
                    label: "Logo settings",
                    mapping: {
                        path: { type: "string", label: "Logo path" },
                        url: { type: "uri", nullable: true, label: "URL" },
                        use_default: { type: "boolean", label: "Use default" },
                    },
                },
                third_party_settings: {
                    requiredKey: false,
                    type: "sequence",
                    label: "Third party settings",
                    sequence: { type: "theme_settings.third_party.[%key]" },
                },
            },
        },
        route: {
            type: "mapping",
            label: "Route",
            mapping: {
                route_name: { type: "string", label: "Route Name" },
                route_params: {
                    type: "sequence",
                    label: "Route Params",
                    sequence: { type: "string", label: "Param" },
                },
            },
        },
        config_dependencies_base: {
            type: "mapping",
            mapping: {
                config: {
                    requiredKey: false,
                    type: "sequence",
                    label: "Configuration entity dependencies",
                    sequence: {
                        type: "string",
                        constraints: {
                            NotBlank: {},
                            ConfigExists: {},
                        },
                    },
                },
                content: {
                    requiredKey: false,
                    type: "sequence",
                    label: "Content entity dependencies",
                    sequence: { type: "string" },
                },
                module: {
                    requiredKey: false,
                    type: "sequence",
                    label: "Module dependencies",
                    sequence: {
                        type: "string",
                        constraints: {
                            NotBlank: {},
                            ExtensionName: {},
                            ExtensionExists: { type: "module" },
                        },
                    },
                },
                theme: {
                    requiredKey: false,
                    type: "sequence",
                    label: "Theme dependencies",
                    sequence: {
                        type: "string",
                        constraints: {
                            NotBlank: {},
                            ExtensionName: {},
                            ExtensionExists: { type: "theme" },
                        },
                    },
                },
            },
            constraints: {
                ValidKeys: { allowedKeys: "<infer>" },
            },
        },
        config_dependencies: {
            type: "config_dependencies_base",
            label: "Configuration dependencies",
            mapping: {
                enforced: {
                    requiredKey: false,
                    type: "config_dependencies_base",
                    label: "Enforced configuration dependencies",
                },
            },
            constraints: {
                ValidKeys: { allowedKeys: "<infer>" },
            },
        },
        config_entity: {
            type: "mapping",
            mapping: {
                uuid: { type: "uuid", label: "UUID" },
                langcode: { type: "langcode" },
                status: { type: "boolean", label: "Status" },
                dependencies: { type: "config_dependencies", label: "Dependencies" },
                third_party_settings: {
                    requiredKey: false,
                    type: "sequence",
                    label: "Third party settings",
                    sequence: { type: "[%parent.%parent.%type].third_party.[%key]" },
                },
                _core: { requiredKey: false, type: "_core_config_info" },
            },
        },
        "block.settings.*": {
            type: "block_settings",
            constraints: { FullyValidatable: null },
        },
        block_settings: {
            type: "mapping",
            label: "Block settings",
            mapping: {
                id: { type: "string", label: "ID" },
                label: { type: "label", label: "Description" },
                label_display: {
                    type: "string",
                    label: "Display title",
                    constraints: {
                        Choice: {
                            choices: ["0", "visible"],
                        },
                        NotBlank: {},
                    },
                },
                provider: {
                    type: "string",
                    label: "Provider of this block plugin",
                    constraints: {
                        NotBlank: {},
                        ExtensionName: {},
                        ExtensionExists: { type: "module" },
                    },
                },
                context_mapping: {
                    requiredKey: false,
                    type: "sequence",
                    label: "Context assignments",
                    sequence: { type: "string" },
                },
            },
        },
        "condition.plugin": {
            type: "mapping",
            label: "Condition",
            mapping: {
                id: {
                    type: "string",
                    label: "ID",
                    constraints: {
                        PluginExists: {
                            manager: "plugin.manager.condition",
                            interface: "Drupal\\Core\\Condition\\ConditionInterface",
                        },
                    },
                },
                negate: { type: "boolean", label: "Negate" },
                context_mapping: {
                    requiredKey: false,
                    type: "sequence",
                    label: "Context assignments",
                    sequence: { type: "string" },
                },
            },
        },
        "condition.plugin.entity_bundle:*": {
            type: "condition.plugin",
            mapping: {
                bundles: {
                    type: "sequence",
                    sequence: { type: "string" },
                },
            },
        },
        "display_variant.plugin": {
            type: "mapping",
            label: "Display variant",
            mapping: {
                id: { type: "string", label: "ID" },
                label: { type: "required_label", label: "Label" },
                weight: { type: "weight", label: "Weight" },
                uuid: { type: "uuid" },
            },
        },
        "layout_plugin.settings": {
            type: "mapping",
            label: "Layout settings",
            mapping: {
                label: { type: "label", label: "Label" },
                context_mapping: {
                    type: "sequence",
                    label: "Context assignments",
                    sequence: { type: "string" },
                },
            },
        },
        "layout_plugin.settings.*": { type: "layout_plugin.settings" },
        base_entity_reference_field_settings: {
            type: "mapping",
            mapping: {
                target_type: { type: "string", label: "Type of item to reference" },
            },
        },
        field_config_base: {
            type: "config_entity",
            mapping: {
                id: {
                    type: "string",
                    label: "ID",
                    constraints: {
                        StringEqualsConcatenatedValues: {
                            separator: ".",
                            values: [
                                "%parent.entity_type",
                                "%parent.bundle",
                                "%parent.field_name",
                            ],
                        },
                    },
                },
                field_name: { type: "machine_name", label: "Field name" },
                entity_type: {
                    type: "string",
                    label: "Entity type",
                    constraints: {
                        PluginExists: {
                            manager: "entity_type.manager",
                            interface: "\\Drupal\\Core\\Entity\\FieldableEntityInterface",
                        },
                    },
                },
                bundle: {
                    type: "string",
                    label: "Bundle",
                    constraints: {
                        EntityBundleExists: { entityTypeId: "%parent.entity_type" },
                    },
                },
                label: { type: "required_label", label: "Label" },
                description: { type: "text", label: "Help text" },
                required: { type: "boolean", label: "Required field" },
                translatable: { type: "boolean", label: "Translatable" },
                default_value: {
                    type: "sequence",
                    label: "Default values",
                    sequence: {
                        type: "field.value.[%parent.%parent.field_type]",
                        label: "Default value",
                    },
                },
                default_value_callback: { type: "string", label: "Default value callback" },
                settings: { type: "field.field_settings.[%parent.field_type]" },
                field_type: {
                    type: "string",
                    label: "Field type",
                    constraints: {
                        PluginExists: {
                            manager: "plugin.manager.field.field_type",
                            interface: "\\Drupal\\Core\\Field\\FieldItemInterface",
                        },
                    },
                },
            },
            constraints: { FullyValidatable: null },
        },
        "core.base_field_override.*.*.*": {
            type: "field_config_base",
            label: "Base field bundle override",
            constraints: { FullyValidatable: null },
        },
        "core.date_format.*": {
            type: "config_entity",
            label: "Date format",
            mapping: {
                id: { type: "machine_name", label: "ID" },
                label: { type: "required_label", label: "Label" },
                locked: { type: "boolean", label: "Locked" },
                pattern: {
                    type: "core_date_format_pattern.[%parent.locked]",
                    label: "PHP date format",
                    constraints: {
                        NotBlank: {},
                        Regex: {
                            pattern: "/[aABcdDeFgGhHiIjlLmMnNoOpPrsStTuUvwWxXyYzZ]/",
                            message: "This is not a valid date format.",
                        },
                    },
                },
            },
            constraints: { FullyValidatable: null },
        },
        "core_date_format_pattern.0": { type: "date_format", label: "Date format" },
        "core_date_format_pattern.1": { type: "string", label: "Date format" },
        "field.storage_settings.*": {
            type: "mapping",
            label: "Settings",
            constraints: { FullyValidatable: null },
        },
        "field.field_settings.*": {
            type: "mapping",
            label: "Settings",
            constraints: { FullyValidatable: null },
        },
        "field.value.*": { type: "mapping", label: "Default value" },
        "field.storage_settings.string": {
            type: "mapping",
            label: "String settings",
            mapping: {
                max_length: { type: "integer", label: "Maximum length" },
                case_sensitive: { type: "boolean", label: "Case sensitive" },
                is_ascii: { type: "boolean", label: "Contains US ASCII characters only" },
            },
        },
        "field.value.string": {
            type: "mapping",
            label: "Default value",
            mapping: {
                value: { type: "label", label: "Value" },
            },
        },
        "field.storage_settings.string_long": {
            type: "mapping",
            label: "String (long) settings",
            mapping: {
                case_sensitive: { type: "boolean", label: "Case sensitive" },
            },
        },
        "field.value.string_long": {
            type: "mapping",
            label: "Default value",
            mapping: {
                value: { type: "text", label: "Value" },
            },
        },
        "field.storage_settings.password": { type: "field.storage_settings.string", label: "Password settings" },
        "field.storage_settings.uri": {
            type: "field.storage_settings.string",
            label: "URI settings",
            mapping: {
                max_length: { type: "integer", label: "Maximum length" },
                case_sensitive: { type: "boolean", label: "Case sensitive" },
            },
        },
        "field.value.uri": {
            type: "mapping",
            label: "Default value",
            mapping: {
                value: { type: "string", label: "Value" },
            },
        },
        "field.value.created": {
            type: "mapping",
            label: "Default value",
            mapping: {
                value: { type: "integer", label: "Value" },
            },
        },
        "field.value.changed": {
            type: "mapping",
            label: "Default value",
            mapping: {
                value: { type: "integer", label: "Value" },
            },
        },
        "field.storage_settings.entity_reference": {
            type: "mapping",
            label: "Entity reference field storage settings",
            mapping: {
                target_type: { type: "string", label: "Type of item to reference" },
            },
        },
        "field.field_settings.entity_reference": {
            type: "mapping",
            label: "Entity reference field settings",
            mapping: {
                handler: {
                    type: "string",
                    label: "Reference method",
                    constraints: {
                        PluginExists: {
                            manager: "plugin.manager.entity_reference_selection",
                            interface: "Drupal\\Core\\Entity\\EntityReferenceSelection\\SelectionInterface",
                            allowFallback: true,
                        },
                    },
                },
                handler_settings: {
                    type: "entity_reference_selection.[%parent.handler]",
                    label: "Entity reference selection plugin settings",
                },
            },
        },
        "field.value.entity_reference": {
            type: "mapping",
            label: "Default value",
            mapping: {
                target_id: { type: "string", label: "Value" },
                target_uuid: { type: "uuid" },
            },
        },
        "field.field_settings.boolean": {
            label: "Boolean settings",
            type: "mapping",
            mapping: {
                on_label: { type: "required_label", label: "On label" },
                off_label: { type: "required_label", label: "Off label" },
            },
        },
        "field.value.boolean": {
            type: "mapping",
            mapping: {
                value: { type: "integer", label: "Value" },
            },
        },
        "field.field_settings.email": {
            type: "mapping",
            label: "Email settings",
            sequence: { type: "string", label: "Setting" },
        },
        "field.value.email": {
            type: "mapping",
            label: "Default value",
            mapping: {
                value: { type: "email", label: "Value" },
            },
        },
        "field.storage_settings.integer": {
            type: "mapping",
            label: "Integer settings",
            mapping: {
                unsigned: { type: "boolean", label: "Unsigned" },
                size: { type: "string", label: "Database storage size" },
            },
        },
        "field.field_settings.integer": {
            type: "mapping",
            label: "Integer",
            mapping: {
                min: { type: "integer", label: "Minimum" },
                max: { type: "integer", label: "Maximum" },
                prefix: { type: "label", label: "Prefix" },
                suffix: { type: "label", label: "Suffix" },
            },
        },
        "field.value.integer": {
            type: "mapping",
            label: "Default value",
            mapping: {
                value: { type: "integer", label: "Value" },
            },
        },
        "field.storage_settings.decimal": {
            type: "mapping",
            label: "Decimal settings",
            mapping: {
                precision: { type: "integer", label: "Precision" },
                scale: { type: "integer", label: "Scale" },
            },
        },
        "field.field_settings.decimal": {
            type: "mapping",
            label: "Decimal settings",
            mapping: {
                min: { type: "float", label: "Minimum" },
                max: { type: "float", label: "Maximum" },
                prefix: { type: "label", label: "Prefix" },
                suffix: { type: "label", label: "Suffix" },
            },
        },
        "field.value.decimal": {
            type: "mapping",
            label: "Default value",
            mapping: {
                value: { type: "float", label: "Value" },
            },
        },
        "field.storage_settings.float": { type: "mapping", label: "Float settings" },
        "field.field_settings.float": {
            type: "mapping",
            label: "Float settings",
            mapping: {
                min: { type: "float", label: "Minimum" },
                max: { type: "float", label: "Maximum" },
                prefix: { type: "label", label: "Prefix" },
                suffix: { type: "label", label: "Suffix" },
            },
        },
        "field.value.float": {
            type: "mapping",
            label: "Default value",
            mapping: {
                value: { type: "float", label: "Value" },
            },
        },
        "field.value.timestamp": {
            type: "mapping",
            label: "Timestamp value",
            mapping: {
                value: { type: "timestamp", label: "Value" },
            },
        },
        "field.value.language": {
            type: "mapping",
            label: "Language value",
            mapping: {
                value: {
                    type: "string",
                    label: "Language value",
                    constraints: {
                        Choice: {
                            callback: "Drupal\\Core\\TypedData\\Plugin\\DataType\\LanguageReference::getAllValidLangcodes",
                        },
                    },
                },
            },
        },
        text_format: {
            type: "mapping",
            label: "Text with text format",
            translatable: true,
            mapping: {
                value: { type: "text", label: "Text", translatable: true },
                format: { type: "string", label: "Text format" },
            },
        },
        entity_reference_selection: {
            type: "mapping",
            label: "Entity reference selection handler settings",
            mapping: {
                target_type: { type: "string", label: "Type of item to reference" },
            },
        },
        "entity_reference_selection.*": { type: "entity_reference_selection" },
        "entity_reference_selection.default": {
            type: "entity_reference_selection",
            label: "Default selection handler settings",
            mapping: {
                target_bundles: {
                    type: "sequence",
                    label: "types",
                    nullable: true,
                    sequence: { type: "string", label: "Bundle" },
                },
                sort: {
                    type: "mapping",
                    label: "Sort settings",
                    mapping: {
                        field: { type: "string", label: "Sort by" },
                        direction: { type: "string", label: "Sort direction" },
                    },
                },
                auto_create: {
                    type: "boolean",
                    label: "Create referenced entities if they don't already exist",
                },
                auto_create_bundle: {
                    type: "string",
                    label: "Bundle assigned to the auto-created entities.",
                },
            },
        },
        "entity_reference_selection.default:*": { type: "entity_reference_selection.default" },
        mailer_dsn: {
            type: "mapping",
            label: "Symfony mailer transport DSN",
            mapping: {
                scheme: {
                    type: "string",
                    label: "Scheme",
                    constraints: {
                        NotBlank: { message: "The mailer DSN must contain a scheme." },
                        Regex: {
                            pattern: "/^[a-z][a-z0-9+\\-\\.]*$/i",
                            message: "The mailer DSN scheme must start with a letter followed by zero or more letters, numbers, plus (+), minus (-) or periods (.)",
                        },
                    },
                },
                host: {
                    type: "string",
                    label: "Host",
                    constraints: {
                        NotBlank: {
                            message: "The mailer DSN must contain a host (use \"default\" by default).",
                        },
                        UriHost: {
                            message: "The mailer DSN host should conform to RFC 3986 URI host component.",
                        },
                    },
                },
                user: { type: "string", nullable: true, label: "User" },
                password: { type: "string", nullable: true, label: "Password" },
                port: {
                    type: "integer",
                    nullable: true,
                    label: "Port",
                    constraints: {
                        Range: {
                            min: 0,
                            max: 65535,
                            notInRangeMessage: "The mailer DSN port must be between 0 and 65535.",
                        },
                    },
                },
                options: { type: "mailer_dsn.options.[%parent.scheme]", label: "Options" },
            },
        },
        "mailer_dsn.options.*": {
            type: "sequence",
            label: "Options",
            sequence: {
                type: "string",
                label: "Option",
                constraints: {
                    NotNull: {},
                },
            },
        },
        "mailer_dsn.options.null": {
            type: "mapping",
            label: "Null transport options",
            mapping: {},
        },
        "mailer_dsn.options.native": { type: "mailer_dsn.options.null" },
        "mailer_dsn.options.sendmail": {
            type: "mapping",
            label: "Sendmail transport options",
            mapping: {
                command: {
                    type: "string",
                    nullable: true,
                    label: "Command to be executed by sendmail transport",
                    constraints: {
                        Regex: {
                            pattern: "/([^\\PC])/u",
                            match: false,
                            message: "The command option is not allowed to span multiple lines or contain control characters.",
                        },
                    },
                },
            },
        },
        "mailer_dsn.options.sendmail+smtp": {
            type: "mailer_dsn.options.sendmail",
            label: "Sendmail transport options",
        },
        "mailer_dsn.options.smtp": {
            type: "mapping",
            label: "SMTP options",
            mapping: {
                auto_tls: {
                    type: "boolean",
                    nullable: true,
                    label: "Whether or not to enable TLS opportunistically (defaults to true).",
                },
                require_tls: {
                    type: "boolean",
                    nullable: true,
                    label: "Whether or not to enforce TLS (defaults to false).",
                },
                verify_peer: {
                    type: "boolean",
                    nullable: true,
                    label: "TLS Peer Verification (defaults to true)",
                },
                source_ip: {
                    type: "string",
                    nullable: true,
                    label: "Bind to a specific IPv4 or IPv6 address (no default).",
                    constraints: {
                        UriHost: {
                            message: "The source IP should conform to RFC 3986 URI host component.",
                        },
                    },
                },
                peer_fingerprint: {
                    type: "string",
                    nullable: true,
                    label: "TLS Peer Fingerprint (no default)",
                    constraints: {
                        Regex: {
                            pattern: "/^[a-fA-F0-9]+$/",
                            message: "The peer_fingerprint option requires an md5, sha1 or sha256 certificate fingerprint in hex with all separators (colons) removed.",
                        },
                    },
                },
                local_domain: {
                    type: "string",
                    nullable: true,
                    label: "Domain name or IP address that represents the identity of the client when establishing the SMTP session (defaults to 127.0.0.1)",
                    constraints: {
                        Regex: {
                            pattern: "/([^\\PC])/u",
                            match: false,
                            message: "The local_domain is not allowed to span multiple lines or contain control characters.",
                        },
                    },
                },
                restart_threshold: {
                    type: "integer",
                    nullable: true,
                    label: "Maximum number of messages to send before re-starting the transport (defaults to 100 messages)",
                    constraints: { PositiveOrZero: null },
                },
                restart_threshold_sleep: {
                    type: "float",
                    nullable: true,
                    label: "Number of seconds to sleep between stopping and re-starting the transport (defaults to no delay)",
                    constraints: { PositiveOrZero: null },
                },
                ping_threshold: {
                    type: "integer",
                    nullable: true,
                    label: "The minimum number of seconds between two messages required to ping the server (defaults to 100 seconds)",
                    constraints: { PositiveOrZero: null },
                },
                max_per_second: {
                    type: "integer",
                    nullable: true,
                    label: "The number of messages to send per second (defaults to no limit)",
                    constraints: { PositiveOrZero: null },
                },
            },
        },
        "mailer_dsn.options.smtps": { type: "mailer_dsn.options.smtp", label: "Secure SMTP options" },
    },
}

crate::config_schema! {
    provider: "core",
    kind: Core,
    file: "core.design_token_values.schema",
    types: {
        "design_token_value.dimension": {
            type: "mapping",
            label: "Dimension",
            mapping: {
                value: { type: "float", label: "Value" },
                unit: { type: "string", label: "Unit" },
            },
        },
        "design_token_value.fontFamily": {
            type: "sequence",
            label: "Font families",
            sequence: { type: "string" },
        },
        "design_token_value.fontWeight": {
            type: "integer",
            label: "Font weight",
            constraints: {
                Range: { min: 1, max: 1000 },
            },
        },
        "design_token_value.number": { type: "float", label: "Number" },
        "design_token_value.typography": {
            type: "mapping",
            label: "Typography",
            mapping: {
                fontFamily: { type: "design_token_value.fontFamily", label: "Font families" },
                fontSize: { type: "design_token_value.dimension", label: "Font size" },
                fontWeight: { type: "design_token_value.fontWeight", label: "Font weight" },
                letterSpacing: { type: "design_token_value.dimension", label: "Letter spacing" },
                lineHeight: { type: "design_token_value.number", label: "Line height" },
            },
        },
    },
}

crate::config_schema! {
    provider: "core",
    kind: Core,
    file: "core.entity.schema",
    types: {
        "core.entity_view_mode.*.*": {
            type: "config_entity",
            label: "Entity view mode settings",
            mapping: {
                id: { type: "string", label: "ID" },
                label: {
                    type: "required_label",
                    label: "The human-readable name of the view mode",
                },
                description: { type: "text", label: "Description" },
                targetEntityType: { type: "string", label: "Target entity type" },
                cache: { type: "boolean", label: "Cached" },
            },
        },
        "core.entity_form_mode.*.*": {
            type: "config_entity",
            label: "Entity form mode settings",
            constraints: { FullyValidatable: null },
            mapping: {
                id: {
                    type: "string",
                    label: "ID",
                    constraints: {
                        Regex: {
                            pattern: "/^[a-z0-9_]+\\.[a-z0-9_]+$/",
                            message: "The ID %value is not valid.",
                        },
                    },
                },
                label: { type: "required_label", label: "Label" },
                description: {
                    type: "text",
                    label: "Description",
                    nullable: true,
                    constraints: {
                        NotBlank: { allowNull: true },
                    },
                },
                targetEntityType: {
                    type: "string",
                    label: "Target entity type",
                    constraints: {
                        PluginExists: {
                            manager: "entity_type.manager",
                            interface: "Drupal\\Core\\Entity\\ContentEntityInterface",
                        },
                    },
                },
                cache: { type: "boolean", label: "Cache" },
            },
        },
        "core.entity_view_display.*.*.*": {
            type: "config_entity",
            label: "Entity display",
            mapping: {
                id: { type: "string", label: "ID" },
                targetEntityType: { type: "string", label: "Target entity type" },
                bundle: {
                    type: "string",
                    label: "Bundle",
                    constraints: {
                        EntityBundleExists: { entityTypeId: "%parent.targetEntityType" },
                    },
                },
                mode: { type: "string", label: "View or form mode machine name" },
                content: {
                    type: "sequence",
                    label: "Field formatters",
                    sequence: { type: "field_formatter.entity_view_display" },
                },
                hidden: {
                    type: "sequence",
                    label: "Field display setting",
                    sequence: { type: "boolean", label: "Value" },
                },
            },
        },
        "core.design_token.*": {
            type: "config_entity",
            label: "Design token",
            constraints: { FullyValidatable: null },
            mapping: {
                id: { type: "machine_name", label: "ID" },
                path: {
                    type: "string",
                    label: "The CSS variable path",
                    constraints: {
                        Regex: {
                            pattern: "/^[a-z0-9_\\s\\-\\.]+$/",
                            message: "The %value path is not valid.",
                        },
                    },
                },
                type: {
                    type: "string",
                    label: "The design token value type",
                    constraints: {
                        PluginExists: {
                            manager: "plugin.manager.design_token_value",
                            interface: "Drupal\\Core\\Theme\\DesignToken\\DesignTokenValueInterface",
                        },
                    },
                },
                scopes: {
                    type: "sequence",
                    label: "The scopes of the value overrides.",
                    sequence: { type: "design_token_value.[%parent.%parent.type]" },
                    constraints: {
                        ValidSequenceKeys: {
                            constraints: {
                                CssSelector: {},
                            },
                        },
                    },
                },
            },
        },
        field_formatter: {
            type: "mapping",
            label: "Field formatter",
            mapping: {
                type: {
                    type: "string",
                    label: "Format type machine name",
                    constraints: {
                        PluginExists: {
                            manager: "plugin.manager.field.formatter",
                            interface: "Drupal\\Core\\Field\\FormatterInterface",
                        },
                    },
                },
                label: { type: "string", label: "Label setting machine name" },
                settings: {
                    type: "field.formatter.settings.[%parent.type]",
                    label: "Settings",
                },
                third_party_settings: {
                    requiredKey: false,
                    type: "sequence",
                    label: "Third party settings",
                    sequence: { type: "field.formatter.third_party.[%key]" },
                },
            },
        },
        "field_formatter.entity_view_display": {
            type: "field_formatter",
            mapping: {
                weight: { type: "weight", label: "Weight" },
                region: { type: "string", label: "Region" },
            },
        },
        "core.entity_form_display.*.*.*": {
            type: "config_entity",
            label: "Entity form display",
            mapping: {
                id: { type: "string", label: "ID" },
                targetEntityType: { type: "string", label: "Target entity type" },
                bundle: {
                    type: "string",
                    label: "Bundle",
                    constraints: {
                        EntityBundleExists: { entityTypeId: "%parent.targetEntityType" },
                    },
                },
                mode: { type: "string", label: "View or form mode machine name" },
                status: { type: "boolean", label: "Enabled" },
                content: {
                    type: "sequence",
                    label: "Field widgets",
                    sequence: {
                        type: "mapping",
                        label: "Field widget",
                        mapping: {
                            type: {
                                type: "string",
                                label: "Widget type machine name",
                                constraints: {
                                    PluginExists: {
                                        manager: "plugin.manager.field.widget",
                                        interface: "\\Drupal\\Core\\Field\\WidgetInterface",
                                    },
                                },
                            },
                            weight: { type: "weight", label: "Weight" },
                            region: { type: "string", label: "Region" },
                            settings: {
                                type: "field.widget.settings.[%parent.type]",
                                label: "Settings",
                            },
                            third_party_settings: {
                                requiredKey: false,
                                type: "sequence",
                                label: "Third party settings",
                                sequence: { type: "field.widget.third_party.[%key]" },
                            },
                        },
                    },
                },
                hidden: {
                    type: "sequence",
                    label: "Hidden",
                    sequence: { type: "boolean", label: "Component" },
                },
            },
        },
        "field.formatter.settings.*": { type: "mapping" },
        "field.widget.settings.*": { type: "mapping" },
        "field.widget.settings.string_textfield": {
            type: "mapping",
            label: "Text field display format settings",
            mapping: {
                size: { type: "integer", label: "Size of textfield" },
                placeholder: { type: "label", label: "Placeholder" },
            },
        },
        "field.widget.settings.string_textarea": {
            type: "mapping",
            label: "Textarea display format settings",
            mapping: {
                rows: { type: "integer", label: "Rows" },
                placeholder: { type: "label", label: "Placeholder" },
            },
        },
        "field.widget.settings.uri": {
            type: "mapping",
            label: "URI field",
            mapping: {
                size: { type: "integer", label: "Size of URI field" },
                placeholder: { type: "label", label: "Placeholder" },
            },
        },
        "field.widget.settings.email_default": {
            type: "mapping",
            label: "Email field display format settings",
            mapping: {
                placeholder: { type: "label", label: "Placeholder" },
                size: { type: "integer", label: "Size of email field" },
            },
        },
        "field.widget.settings.datetime_timestamp": { type: "mapping", label: "Datetime timestamp display format settings" },
        "field.widget.settings.boolean_checkbox": {
            type: "mapping",
            label: "Boolean checkbox display format settings",
            mapping: {
                display_label: { type: "boolean", label: "Display label" },
            },
        },
        "field.widget.settings.hidden": { type: "mapping", label: "- Hidden - format settings" },
        "field.widget.settings.number": {
            type: "mapping",
            label: "Number default display format settings",
            mapping: {
                placeholder: { type: "label", label: "Placeholder" },
            },
        },
        "field.widget.settings.checkbox": {
            type: "mapping",
            label: "Single on/off checkbox format settings",
            mapping: {
                display_label: {
                    type: "boolean",
                    label: "Use field label instead of the \"On value\" as label",
                },
            },
        },
        "field.widget.settings.language_select": {
            type: "mapping",
            label: "Language format settings",
            mapping: {
                include_locked: { type: "boolean", label: "Include locked languages" },
            },
        },
        "field.widget.settings.entity_reference_autocomplete_tags": {
            type: "mapping",
            label: "Entity reference autocomplete (Tags style) display format settings",
            mapping: {
                match_operator: { type: "string", label: "Autocomplete matching" },
                match_limit: {
                    type: "integer",
                    label: "Maximum number of autocomplete suggestions.",
                },
                size: { type: "integer", label: "Size of textfield" },
                placeholder: { type: "label", label: "Placeholder" },
            },
        },
        "field.widget.settings.entity_reference_autocomplete": {
            type: "mapping",
            label: "Entity reference autocomplete display format settings",
            mapping: {
                match_operator: { type: "string", label: "Autocomplete matching" },
                match_limit: {
                    type: "integer",
                    label: "Maximum number of autocomplete suggestions.",
                },
                size: { type: "integer", label: "Size of textfield" },
                placeholder: { type: "label", label: "Placeholder" },
            },
        },
        "field.formatter.settings.boolean": {
            type: "mapping",
            mapping: {
                format: { type: "string", label: "Output format" },
                format_custom_false: { type: "label", label: "Custom output for FALSE" },
                format_custom_true: { type: "label", label: "Custom output for TRUE" },
            },
        },
        "field.formatter.settings.string": {
            type: "mapping",
            mapping: {
                link_to_entity: { type: "boolean", label: "Link to the entity" },
                link_rel: {
                    type: "string",
                    label: "Link destination",
                    constraints: {
                        Choice: {
                            choices: ["canonical", "edit-form"],
                        },
                    },
                    requiredKey: false,
                },
            },
        },
        "field.formatter.settings.language": {
            type: "field.formatter.settings.string",
            mapping: {
                native_language: { type: "boolean", label: "Display in native language" },
            },
        },
        "field.formatter.settings.number_decimal": {
            type: "mapping",
            label: "Number decimal display format settings",
            mapping: {
                thousand_separator: { type: "string", label: "Thousand marker" },
                decimal_separator: { type: "string", label: "Decimal marker" },
                scale: { type: "integer", label: "Scale" },
                prefix_suffix: { type: "boolean", label: "Display prefix and suffix." },
            },
        },
        "field.formatter.settings.number_integer": {
            type: "mapping",
            label: "Number integer display format settings",
            mapping: {
                thousand_separator: { type: "string", label: "Thousand marker" },
                prefix_suffix: { type: "boolean", label: "Display prefix and suffix." },
            },
        },
        "field.formatter.settings.number_unformatted": { type: "mapping", label: "Number unformatted display format settings" },
        "field.formatter.settings.uri_link": { type: "mapping", label: "URI as link display format settings" },
        "field.formatter.settings.timestamp": {
            type: "mapping",
            label: "Timestamp display format settings",
            mapping: {
                date_format: { type: "string", label: "Date format" },
                custom_date_format: { type: "string", label: "Custom date format" },
                timezone: { type: "string", label: "Time zone" },
                tooltip: {
                    type: "mapping",
                    label: "Tooltip",
                    mapping: {
                        date_format: { type: "string", label: "Tooltip date format" },
                        custom_date_format: { type: "string", label: "Tooltip custom date format" },
                    },
                },
                time_diff: {
                    type: "mapping",
                    label: "Time difference",
                    mapping: {
                        enabled: { type: "boolean", label: "Show as time difference" },
                        future_format: { type: "string", label: "Future format" },
                        past_format: { type: "string", label: "Past format" },
                        granularity: { type: "integer", label: "Time units" },
                        refresh: { type: "integer", label: "Refresh interval in seconds" },
                    },
                },
            },
        },
        "field.formatter.settings.timestamp_ago": {
            type: "mapping",
            label: "Timestamp ago display format settings",
            mapping: {
                future_format: { type: "required_label", label: "Future format" },
                past_format: { type: "required_label", label: "Past format" },
                granularity: { type: "integer", label: "Granularity" },
            },
        },
        "field.formatter.settings.entity_reference_entity_view": {
            type: "mapping",
            label: "Entity reference rendered entity display format settings",
            mapping: {
                view_mode: { type: "string", label: "View mode" },
                link: { type: "boolean", label: "Show links" },
            },
        },
        "field.formatter.settings.entity_reference_entity_id": {
            type: "mapping",
            label: "Entity reference entity ID display format settings",
        },
        "field.formatter.settings.entity_reference_label": {
            type: "mapping",
            label: "Entity reference label display format settings",
            mapping: {
                link: { type: "boolean", label: "Link label to the referenced entity" },
            },
        },
        "block.settings.field_block:*:*:*": {
            type: "block_settings",
            mapping: {
                formatter: { type: "field_formatter" },
            },
            constraints: { FullyValidatable: null },
        },
        "block.settings.extra_field_block:*:*:*": {
            type: "block_settings",
            mapping: {
                formatter: { type: "field_formatter" },
            },
        },
        "action.configuration.entity:*:*": { type: "action_configuration_default", label: "Entity action" },
        "action.configuration.action_send_email_action": {
            type: "mapping",
            label: "Send email configuration",
            mapping: {
                recipient: { type: "string", label: "Recipient" },
                subject: { type: "label", label: "Subject" },
                message: { type: "text", label: "Message" },
            },
        },
        "action.configuration.action_goto_action": {
            type: "mapping",
            label: "Redirect to URL configuration",
            mapping: {
                url: { type: "string", label: "URL" },
            },
        },
        "action.configuration.action_message_action": {
            type: "mapping",
            label: "Display a message to the user configuration",
            mapping: {
                message: { type: "text", label: "Message" },
            },
        },
    },
}

crate::config_schema! {
    provider: "core",
    kind: Core,
    file: "core.extension.schema",
    types: {
        "core.extension": {
            type: "config_object",
            label: "Extension settings",
            constraints: { FullyValidatable: null },
            mapping: {
                module: {
                    type: "sequence",
                    label: "Enabled modules",
                    constraints: {
                        ValidSequenceKeys: {
                            constraints: {
                                NotBlank: {},
                                ExtensionName: {},
                                ExtensionAvailable: { type: "module" },
                            },
                        },
                    },
                    sequence: { type: "weight", label: "Weight" },
                },
                theme: {
                    type: "sequence",
                    label: "Installed themes",
                    constraints: {
                        ValidSequenceKeys: {
                            constraints: {
                                NotBlank: {},
                                ExtensionName: {},
                                ExtensionAvailable: { type: "theme" },
                            },
                        },
                    },
                    sequence: { type: "weight", label: "Weight" },
                },
                profile: {
                    type: "string",
                    nullable: true,
                    requiredKey: false,
                    label: "Install profile",
                    constraints: {
                        NotBlank: { allowNull: true },
                        ExtensionName: {},
                        ExtensionAvailable: { type: "profile" },
                    },
                },
            },
        },
    },
}

crate::config_schema! {
    provider: "core",
    kind: Core,
    file: "core.menu.schema",
    types: {
        "core.menu.static_menu_link_overrides": {
            type: "config_object",
            label: "Static menu link overrides",
            constraints: { FullyValidatable: null },
            mapping: {
                definitions: {
                    type: "sequence",
                    label: "Definitions",
                    sequence: {
                        type: "mapping",
                        label: "Definition",
                        mapping: {
                            menu_name: {
                                type: "string",
                                label: "Menu name",
                                ConfigExists: { prefix: "system.menu." },
                            },
                            parent: {
                                type: "string",
                                label: "Parent",
                                constraints: {
                                    AtLeastOneOf: {
                                        constraints: [
                                            {
                                                PluginExists: {
                                                    manager: "plugin.manager.menu.link",
                                                    interface: "Drupal\\Core\\Menu\\MenuLinkInterface",
                                                },
                                            },
                                            {
                                                IdenticalTo: { value: "" },
                                            },
                                        ],
                                    },
                                },
                            },
                            weight: { type: "weight", label: "Weight" },
                            expanded: { type: "boolean", label: "Expanded" },
                            enabled: { type: "boolean", label: "Enabled" },
                        },
                    },
                },
            },
        },
    },
}
