"""Transcribes the PHP base field definitions (golden JSON) into Rust builder
code for crates/rupal-entity/src/definitions.rs. Settings are written only
where they differ from the field type defaults; constraints only where they
are not implied by the definition (NotNull for required fields, type
constraints, AllowedValues of options providers)."""
import json
import sys

root = sys.argv[1]
d = json.load(open(f"{root}/crates/rupal-entity/tests/fixtures/definitions.json"))
# Entity types of modules that the reference site does not enable come from
# scratch-site goldens (comment, media, content_moderation, workspace).
for extra in (
    "definitions_comment.json",
    "definitions_media.json",
    "definitions_content_moderation.json",
    "definitions_workspaces.json",
):
    e = json.load(open(f"{root}/crates/rupal-entity/tests/fixtures/{extra}"))
    d["entity_types"].extend(e["entity_types"])
    for k, v in e.get("field_types", {}).items():
        d["field_types"].setdefault(k, v)
d["entity_types"].sort(key=lambda t: t["id"])
td = json.load(open(f"{root}/crates/rupal-typed-data/tests/fixtures/typed_data.json"))
type_constraints = {t["id"][len("field_item:"):]: t["constraints"] for t in td["data_types"] if t["id"].startswith("field_item:")}
options_providers = {"boolean", "entity_reference", "image", "language"}


def rs_str(x):
    return json.dumps(x, ensure_ascii=False)


def val(v):
    if v is None:
        return "Value::Null"
    if isinstance(v, bool):
        return f"b({'true' if v else 'false'})"
    if isinstance(v, int):
        return f"i({v})"
    if isinstance(v, float):
        return f"Value::Float({v!r})"
    if isinstance(v, str):
        return f"s({rs_str(v)})"
    if isinstance(v, list):
        if not v:
            return "empty()"
        return "list(&[" + ", ".join(val(x) for x in v) + "])"
    if isinstance(v, dict):
        if not v:
            return "empty()"
        return "map(&[" + ", ".join(f"({rs_str(k)}, {val(x)})" for k, x in v.items()) + "])"
    raise ValueError(v)


def arr_items(v):
    if isinstance(v, list):
        return "PhpArray::from_iter([" + ", ".join(f"(ArrayKey::Int({n}), {val(x)})" for n, x in enumerate(v)) + "])"
    raise ValueError(v)


out = []
out.append("""//! The base field definitions of the core content entity types
//! (`baseFieldDefinitions()` plus `hook_entity_base_field_info()` of the
//! enabled modules), as `BaseFieldDefinition` builders.
//!
//! Transcribed from the PHP definitions of Drupal 12.0.0-rc1 (standard
//! profile): only settings that differ from the field type defaults and
//! constraints that the definition does not imply are written. The test
//! `tests/definitions_parity.rs` compares the full result with PHP.

#![allow(clippy::too_many_lines)]

use rupal_php_compat::{ArrayKey, PhpArray, Value};

use crate::base_field::BaseFieldDefinition as F;
use crate::entity_type::EntityTypeDefinition;
use crate::php_values::{b, empty, i, list, map, s};
""")

types_rs = []
for t in d["entity_types"]:
    tid = t["id"]
    fn = f"{tid}_base_fields"
    lines = [f"fn {fn}() -> Vec<F> {{", "    vec!["]
    ft_defaults = d["field_types"]
    for f in t["base_fields"]:
        ftd = ft_defaults[f["type"]]
        defaults = {}
        for src in (ftd["storage_settings"], ftd["field_settings"]):
            if isinstance(src, dict):
                for k, v in src.items():
                    defaults.setdefault(k, v)
        b_ = [f"        F::create({rs_str(f['type'])})", f".name({rs_str(f['name'])})", f".provider({rs_str(f['provider'])})"]
        if f["label"] is not None:
            b_.append(f".label({rs_str(f['label'])})")
        if f["description"] is not None:
            b_.append(f".description({rs_str(f['description'])})")
        if f["cardinality"] != 1:
            b_.append(f".cardinality({f['cardinality']})")
        for flag in ("required", "translatable", "revisionable", "read_only", "computed"):
            if f[flag]:
                b_.append(f".{flag}(true)")
        if f["has_custom_storage"]:
            b_.append(".custom_storage(true)")
        settings = f["settings"] if isinstance(f["settings"], dict) else {}
        for k, v in settings.items():
            if k not in defaults or defaults[k] != v or type(defaults[k]) is not type(v):
                b_.append(f".setting({rs_str(k)}, {val(v)})")
        if f["default_value"]:
            b_.append(f".default_value({arr_items(f['default_value'])})")
        if f["default_value_callback"]:
            b_.append(f".default_value_callback({rs_str(f['default_value_callback'])})")
        cons = f["constraints"] if isinstance(f["constraints"], dict) else {}
        for k, v in cons.items():
            if k == "NotNull" and f["required"] and v == []:
                continue
            b_.append(f".constraint({rs_str(k)}, {val(v)})")
        icons = f["item_constraints"] if isinstance(f["item_constraints"], dict) else {}
        tcons = type_constraints.get(f["type"], [])
        tcons = tcons if isinstance(tcons, dict) else {}
        for k, v in icons.items():
            if k in tcons and tcons[k] == v:
                continue
            if k == "AllowedValues" and v == [] and f["type"] in options_providers:
                continue
            b_.append(f".item_constraint({rs_str(k)}, {val(v)})")
        lines.append("\n            ".join(b_) + ",")
    lines.append("    ]")
    lines.append("}")
    out.append("\n".join(lines) + "\n")

    def opt(x):
        return f"Some({rs_str(x)})" if x else "None"

    keys = ", ".join(f"({rs_str(k)}, {rs_str(v)})" for k, v in t["entity_keys"].items())
    rkeys = ", ".join(f"({rs_str(k)}, {rs_str(v)})" for k, v in t["revision_metadata_keys"].items())
    cons = t["constraints"] if isinstance(t["constraints"], dict) else {}
    cfn = f"{tid}_constraints"
    out.append(f"fn {cfn}() -> PhpArray {{\n    PhpArray::from_iter([" + ", ".join(f"(ArrayKey::str({rs_str(k)}), {val(v)})" for k, v in cons.items()) + "])\n}\n")
    types_rs.append(f"""    EntityTypeDefinition {{
        id: {rs_str(tid)},
        provider: {rs_str(t['provider'])},
        label: {rs_str(t['label'])},
        keys: &[{keys}],
        revision_metadata_keys: &[{rkeys}],
        base_table: {rs_str(t['base_table'])},
        data_table: {opt(t['data_table'])},
        revision_table: {opt(t['revision_table'])},
        revision_data_table: {opt(t['revision_data_table'])},
        translatable: {'true' if t['translatable'] else 'false'},
        revisionable: {'true' if t['revisionable'] else 'false'},
        bundle_entity_type: {opt(t['bundle_entity_type'])},
        admin_permission: {opt(t['admin_permission'])},
        constraints: {cfn},
        base_fields: {fn},
    }},""")

out.append("/// The content entity types, sorted by ID.\npub static ENTITY_TYPES: &[EntityTypeDefinition] = &[\n" + "\n".join(types_rs) + "\n];\n")
text = "\n".join(out)
used = [h for h in ("b", "empty", "i", "list", "map", "s") if f"{h}(" in text.split("use crate::php_values")[1]]
text = text.replace("use crate::php_values::{b, empty, i, list, map, s};", "use crate::php_values::{" + ", ".join(used) + "};")
open(f"{root}/crates/rupal-entity/src/definitions.rs", "w").write(text)
print("ok")
