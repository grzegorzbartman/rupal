"""Writes validation_cases.json (entity validation parity cases).

Usage: python3 gen_validation_cases.py <out.json>
"""
import json
import sys


def L(n):
    return "x" * n


A = {"type": "article", "title": "Hello"}
U = {"name": "newuser", "mail": "new@example.com"}
T = {"vid": "tags", "name": "Term"}


def node(case_, **v):
    return {"name": "node/" + case_, "entity_type": "node", "values": {**A, **v}}


def nodel(case_, **v):
    return {"name": "node/" + case_, "entity_type": "node", "load": 1, "values": v}


def user(case_, **v):
    return {"name": "user/" + case_, "entity_type": "user", "values": {**U, **v}}


def userl(case_, **v):
    return {"name": "user/" + case_, "entity_type": "user", "load": 2, "values": v}


def term(case_, **v):
    return {"name": "term/" + case_, "entity_type": "taxonomy_term", "values": {**T, **v}}


def terml(case_, **v):
    return {"name": "term/" + case_, "entity_type": "taxonomy_term", "load": 1, "values": v}


cases = [
    node("valid"),
    node("valid_full", body={"value": "<p>x</p>", "format": "basic_html"},
         field_tags=[{"target_id": 1}, {"target_id": 2}],
         field_image={"target_id": 1, "alt": "a", "width": 1, "height": 1},
         uid=1, status=0, promote=1, sticky=0),
    {"name": "node/no_title", "entity_type": "node", "values": {"type": "article"}},
    node("empty_title", title=""),
    node("long_title", title=L(256)),
    node("max_title", title=L(255)),
    node("bad_uid", uid=999),
    node("bad_revision_uid", revision_uid=999),
    node("bad_tag", field_tags=[{"target_id": 1}, {"target_id": 999}]),
    node("tag_zero", field_tags=[{"target_id": 0}]),
    node("status_string", status="abc"),
    node("status_two", status=2),
    node("promote_string", promote="yes"),
    node("created_string", created="yesterday"),
    node("changed_float", changed=1.5),
    node("body_bad_format", body={"value": "x", "format": "nope"}),
    node("body_no_format", body={"value": "x"}),
    node("image_bad_file", field_image={"target_id": 999, "alt": "a"}),
    node("image_long_alt", field_image={"target_id": 1, "alt": L(513)}),
    node("image_width_string", field_image={"target_id": 1, "alt": "a", "width": "wide"}),
    node("image_width_negative", field_image={"target_id": 1, "alt": "a", "width": -1}),
    node("uuid_taken", uuid="8c1f6a0e-0000-4000-8000-000000000005"),
    node("uuid_new", uuid="8c1f6a0e-0000-4000-8000-0000000000ff"),
    node("langcode_bad", langcode="xx"),
    node("langcode_und", langcode="und"),
    nodel("load_valid"),
    nodel("load_changed_old", changed=1000),
    nodel("load_changed_new", changed=1999999999),
    nodel("load_uuid_same", uuid="8c1f6a0e-0000-4000-8000-000000000005"),
    nodel("load_uuid_other", uuid="8c1f6a0e-0000-4000-8000-000000000006"),
    nodel("load_title_null", title=None),
    user("valid"),
    {"name": "user/no_name", "entity_type": "user", "values": {"mail": "x@example.com"}},
    user("name_long", name=L(61)),
    user("name_max", name=L(60)),
    user("name_comma", name="bad,name"),
    user("name_leading_space", name=" lead"),
    user("name_trailing_space", name="trail "),
    user("name_double_space", name="a  b"),
    user("name_taken", name="admin"),
    user("name_taken_case", name="ADMIN"),
    user("name_punctuation", name="a.b@c-d_e'f"),
    user("mail_invalid", mail="notanemail"),
    user("mail_taken", mail="admin@example.com"),
    user("mail_taken_case", mail="ADMIN@example.com"),
    {"name": "user/no_mail", "entity_type": "user", "values": {"name": "nomail"}},
    user("mail_long", mail=L(250) + "@example.com"),
    user("timezone_bad", timezone="Mars/Base"),
    user("timezone_ok", timezone="Europe/Berlin"),
    user("status_five", status=5),
    user("role_bad", roles=[{"target_id": "nope"}]),
    user("role_ok", roles=[{"target_id": "content_editor"}]),
    user("init_invalid", init="nope"),
    user("preferred_langcode_bad", preferred_langcode="xx"),
    user("uuid_taken", uuid="8c1f6a0e-0000-4000-8000-000000000004"),
    userl("load_valid"),
    userl("load_changed_old", changed=1000),
    userl("load_name_taken", name="admin"),
    userl("load_mail_same", mail="parity2@example.com"),
    term("valid"),
    {"name": "term/no_name", "entity_type": "taxonomy_term", "values": {"vid": "tags"}},
    term("name_long", name=L(256)),
    term("bad_vid", vid="nope"),
    term("bad_parent", parent=[{"target_id": 999}]),
    term("parent_zero", parent=[{"target_id": 0}]),
    term("parent_ok", parent=[{"target_id": 1}]),
    term("weight_string", weight="heavy"),
    term("description_bad_format", description={"value": "x", "format": "nope"}),
    term("status_string", status="x"),
    term("uuid_taken", uuid="8c1f6a0e-0000-4000-8000-000000000001"),
    term("langcode_bad", langcode="xx"),
    terml("load_valid"),
    terml("load_changed_old", changed=1000),
    terml("load_name_empty", name=""),
]
doc = {
    "comment": "Entity validation cases: values for create(), or load (ID on the scratch "
    "site after scenario.json) then set(). PHP: validate.php; Rust: tests/live_validate.rs. "
    "Made by gen_validation_cases.py.",
    "cases": cases,
}
with open(sys.argv[1], "w") as f:
    json.dump(doc, f, indent=1)
    f.write("\n")
print(len(cases))
