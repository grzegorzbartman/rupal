//! Config schema of `ckeditor5` as Rust declarations.
//!
//! One `config_schema!` for each schema file. The resolved definitions are
//! checked against PHP's in `crates/rupal-config/tests/schema_parity.rs`.

rupal_config::config_schema! {
    provider: "ckeditor5",
    kind: Module,
    file: "ckeditor5.data_types",
    types: {
        "ckeditor5.toolbar_item": {
            type: "string",
            label: "Toolbar item",
            constraints: {
                CKEditor5ToolbarItem: {},
            },
        },
        "ckeditor5.element": {
            type: "string",
            label: "Element",
            constraints: {
                CKEditor5Element: {},
            },
        },
    },
}

rupal_config::config_schema! {
    provider: "ckeditor5",
    kind: Module,
    file: "ckeditor5.pair.schema",
    types: {
        ckeditor5_valid_pair__format_and_editor: {
            type: "mapping",
            label: "Text Format plus Text Editor pair using CKEditor 5",
            constraints: {
                CKEditor5FundamentalCompatibility: {},
                CKEditor5MediaAndFilterSettingsInSync: {},
            },
            mapping: {
                settings: { type: "editor.settings.ckeditor5" },
                filters: {},
                image_upload: {},
            },
        },
    },
}

rupal_config::config_schema! {
    provider: "ckeditor5",
    kind: Module,
    file: "ckeditor5.schema",
    types: {
        "editor.settings.ckeditor5": {
            type: "mapping",
            label: "CKEditor 5 settings",
            mapping: {
                toolbar: {
                    type: "mapping",
                    label: "Toolbar configuration",
                    mapping: {
                        items: {
                            type: "sequence",
                            orderby: null,
                            label: "Items",
                            sequence: {
                                type: "ckeditor5.toolbar_item",
                                label: "Button",
                                constraints: {
                                    CKEditor5ToolbarItemConditionsMet: {},
                                },
                            },
                        },
                    },
                },
                plugins: {
                    type: "sequence",
                    label: "Plugins",
                    orderby: "key",
                    sequence: { type: "ckeditor5.plugin.[%key]" },
                },
            },
            constraints: {
                FullyValidatable: null,
                CKEditor5EnabledConfigurablePlugins: {},
            },
        },
        "ckeditor5.plugin.ckeditor5_language": {
            type: "mapping",
            label: "Language",
            constraints: { FullyValidatable: null },
            mapping: {
                language_list: {
                    type: "string",
                    label: "Language list ID",
                    constraints: {
                        CKEditor5ToolbarItemDependencyConstraint: { toolbarItem: "textPartLanguage" },
                        Choice: {
                            choices: ["un", "all", "site_configured"],
                        },
                    },
                },
            },
        },
        "ckeditor5.plugin.ckeditor5_heading": {
            type: "mapping",
            label: "Headings",
            constraints: { FullyValidatable: null },
            mapping: {
                enabled_headings: {
                    type: "sequence",
                    orderby: "value",
                    label: "Enabled Headings",
                    constraints: {
                        NotBlank: {
                            message: "Enable at least one heading, otherwise disable the Heading plugin.",
                        },
                    },
                    sequence: {
                        type: "string",
                        label: "Heading type",
                        constraints: {
                            Choice: {
                                callback: "\\Drupal\\ckeditor5\\Plugin\\CKEditor5Plugin\\Heading::validChoices",
                            },
                        },
                    },
                },
            },
        },
        "ckeditor5.plugin.ckeditor5_imageResize": {
            type: "mapping",
            label: "Image Resize",
            constraints: { FullyValidatable: null },
            mapping: {
                allow_resize: {
                    type: "boolean",
                    label: "Allow resize",
                    constraints: {
                        NotNull: {},
                    },
                },
            },
        },
        "ckeditor5.plugin.ckeditor5_sourceEditing": {
            type: "mapping",
            label: "Source Editing",
            constraints: { FullyValidatable: null },
            mapping: {
                allowed_tags: {
                    type: "sequence",
                    orderby: null,
                    label: "Allowed Tags",
                    sequence: {
                        type: "ckeditor5.element",
                        label: "Allowed Tag",
                        constraints: {
                            SourceEditingRedundantTags: {},
                            SourceEditingPreventSelfXssConstraint: {},
                        },
                    },
                },
            },
        },
        "ckeditor5.plugin.ckeditor5_alignment": {
            type: "mapping",
            label: "Alignments",
            constraints: { FullyValidatable: null },
            mapping: {
                enabled_alignments: {
                    type: "sequence",
                    orderby: "value",
                    label: "Enabled Alignments",
                    constraints: {
                        NotBlank: {
                            message: "Enable at least one alignment, otherwise disable the Alignment button.",
                        },
                    },
                    sequence: {
                        type: "string",
                        label: "Alignment type",
                        constraints: {
                            Choice: {
                                choices: ["left", "center", "right", "justify"],
                            },
                        },
                    },
                },
            },
        },
        "ckeditor5.plugin.ckeditor5_list": {
            type: "mapping",
            label: "List",
            constraints: { FullyValidatable: null },
            mapping: {
                properties: {
                    type: "mapping",
                    label: "Allowed list attributes",
                    mapping: {
                        reversed: {
                            type: "boolean",
                            label: "Allow reverse list",
                            constraints: {
                                NotNull: {},
                            },
                        },
                        startIndex: {
                            type: "boolean",
                            label: "Allow start index",
                            constraints: {
                                NotNull: {},
                            },
                        },
                        styles: {
                            type: "boolean",
                            label: "Allow list style type",
                            constraints: {
                                NotNull: {},
                            },
                        },
                    },
                },
                multiBlock: {
                    type: "boolean",
                    label: "Allow blocks to be created in list items",
                    constraints: {
                        NotNull: {},
                    },
                },
            },
        },
        "ckeditor5.plugin.media_media": {
            type: "mapping",
            label: "Media",
            constraints: { FullyValidatable: null },
            mapping: {
                allow_view_mode_override: {
                    type: "boolean",
                    label: "Allow view mode override",
                    constraints: {
                        NotNull: {},
                    },
                },
            },
        },
        "ckeditor5.plugin.ckeditor5_codeBlock": {
            type: "mapping",
            label: "Code Block",
            constraints: { FullyValidatable: null },
            mapping: {
                languages: {
                    type: "sequence",
                    orderby: null,
                    label: "Languages",
                    constraints: {
                        NotBlank: {
                            message: "Enable at least one language, otherwise disable the Code Block plugin.",
                        },
                        UniqueLabelInList: { labelKey: "label" },
                    },
                    sequence: {
                        type: "mapping",
                        label: "Language",
                        mapping: {
                            label: { type: "required_label", label: "Language label" },
                            language: { type: "string", label: "Language key" },
                        },
                    },
                },
            },
        },
        "ckeditor5.plugin.ckeditor5_style": {
            type: "mapping",
            label: "Style",
            constraints: { FullyValidatable: null },
            mapping: {
                styles: {
                    type: "sequence",
                    orderby: null,
                    label: "Styles",
                    constraints: {
                        NotBlank: {
                            message: "Enable at least one style, otherwise disable the Style plugin.",
                        },
                        UniqueLabelInList: { labelKey: "label" },
                    },
                    sequence: {
                        type: "mapping",
                        label: "Style",
                        mapping: {
                            label: { type: "required_label", label: "Style label" },
                            element: {
                                type: "ckeditor5.element",
                                constraints: {
                                    CKEditor5Element: {
                                        requiredAttributes: [
                                            {
                                                attributeName: "class",
                                                minAttributeValueCount: 1,
                                            },
                                        ],
                                    },
                                    StyleSensibleElement: {},
                                },
                                label: "Style tag + classes",
                            },
                        },
                    },
                },
            },
        },
    },
}
