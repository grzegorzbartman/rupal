"""Writes query_cases.json (entity query parity cases).

Conditions: [field, value] or [field, value, operator], {"or": [...]},
{"and": [...]}, {"exists": field}, {"notExists": field}.
Usage: python3 gen_query_cases.py <out.json>
"""
import json
import sys

U5 = "8c1f6a0e-0000-4000-8000-000000000005"


def q(name, entity_type, conditions=(), sort=(), range_=None, count=False):
    out = {"name": name, "entity_type": entity_type, "conditions": list(conditions), "sort": [list(s) for s in sort]}
    if range_ is not None:
        out["range"] = list(range_)
    if count:
        out["count"] = True
    return out


def n(name, conditions=(), sort=(("nid", "ASC"),), range_=None, count=False):
    return q("node/" + name, "node", conditions, sort, range_, count)


def u(name, conditions=(), sort=(("uid", "ASC"),), range_=None, count=False):
    return q("user/" + name, "user", conditions, sort, range_, count)


def t(name, conditions=(), sort=(("tid", "ASC"),), range_=None, count=False):
    return q("term/" + name, "taxonomy_term", conditions, sort, range_, count)


cases = [
    n("all"),
    n("all_unsorted", sort=()),
    n("published", [["status", 1]]),
    n("unpublished", [["status", 0]]),
    n("type", [["type", "article"]]),
    n("title_eq_case", [["title", "first (edited)"]]),
    n("title_eq_ref", [["title", "S3 PHP node"]]),
    n("title_contains", [["title", "ra", "CONTAINS"]]),
    n("title_starts", [["title", "f", "STARTS_WITH"]]),
    n("title_ends", [["title", "T", "ENDS_WITH"]]),
    n("title_neq", [["title", "Draft", "<>"]]),
    n("title_in", [["title", ["Draft", "First (edited)", "S3 PHP node"], "IN"]]),
    n("title_not_in", [["title", ["Draft"], "NOT IN"]]),
    n("nid_gt", [["nid", 1, ">"]]),
    n("nid_between", [["nid", [1, 2], "BETWEEN"]]),
    n("uid", [["uid", 1]]),
    n("uid_target_id", [["uid.target_id", 2]]),
    n("tag_target_id", [["field_tags.target_id", 3]]),
    n("tag_main", [["field_tags", 2]]),
    n("tag_in", [["field_tags.target_id", [1, 2, 3], "IN"]]),
    n("tags_exist", [{"exists": "field_tags"}]),
    n("tags_not_exist", [{"notExists": "field_tags"}]),
    n("image_exists", [{"exists": "field_image"}]),
    n("body_not_exists", [{"notExists": "body"}]),
    n("body_contains", [["body.value", "body", "CONTAINS"]]),
    n("body_format", [["body.format", "basic_html"]]),
    n("or_status_sticky", [{"or": [["status", 0], ["sticky", 1]]}]),
    n("or_tags", [{"or": [["field_tags", 2], ["field_tags", 3]]}]),
    n("and_or", [["type", "article"], {"or": [["title", "D", "STARTS_WITH"], ["promote", 1]]}]),
    n("nested", [{"or": [{"and": [["status", 1], ["sticky", 1]]}, {"exists": "field_image"}]}]),
    n("count_all", sort=(), count=True),
    n("count_tags", [{"exists": "field_tags"}], sort=(), count=True),
    n("count_tag_in", [["field_tags.target_id", [1, 2, 3], "IN"]], sort=(), count=True),
    n("range_desc", sort=(("nid", "DESC"),), range_=(0, 1)),
    n("range_title", sort=(("title", "ASC"),), range_=(1, 5)),
    n("sort_two", sort=(("created", "DESC"), ("nid", "ASC"))),
    n("sort_title", sort=(("title", "ASC"),)),
    n("sort_tag_range", [{"exists": "field_tags"}], sort=(("field_tags.target_id", "DESC"),), range_=(0, 10)),
    n("changed_gt", [["changed", 1767225600, ">"]]),
    n("langcode", [["langcode", "en"]]),
    n("uuid", [["uuid", U5]]),
    u("all"),
    u("name_case", [["name", "ADMIN"]]),
    u("mail_contains", [["mail", "example", "CONTAINS"]]),
    u("active", [["status", 1]]),
    u("role_admin", [["roles", "administrator"]]),
    u("role_editor", [["roles.target_id", "content_editor"]]),
    u("no_roles", [{"notExists": "roles"}]),
    u("count_active", [["status", 1]], sort=(), count=True),
    u("range_name", [["uid", 0, ">"]], sort=(("name", "DESC"),), range_=(0, 1)),
    t("tags", [["vid", "tags"]]),
    t("name_starts", [["name", "r", "STARTS_WITH"]]),
    t("root", [["parent", 0]]),
    t("child_of_1", [["parent.target_id", 1]]),
    t("has_description", [{"exists": "description.value"}]),
    t("no_description", [{"notExists": "description"}]),
    t("weight_gt", [["weight", 0, ">"]]),
    t("count", [["vid", "tags"]], sort=(), count=True),
    t("or_name_parent", [{"or": [["name", "PHP"], ["parent", 1]]}]),
    t("sort_weight_name", sort=(("weight", "DESC"), ("name", "ASC"))),
]
doc = {
    "comment": "Entity query parity cases. PHP: query.php (\\Drupal::entityQuery()->accessCheck(FALSE)); "
    "Rust: tests/live_query.rs. Cases without a sort compare as sets. Made by gen_query_cases.py.",
    "cases": cases,
}
with open(sys.argv[1], "w") as f:
    json.dump(doc, f, indent=1)
    f.write("\n")
print(len(cases))
