//! Query cases shared by the fixture test and the live test: each case
//! builds the same query as `generate.php`.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use rupal_database::condition::Condition;
use rupal_database::driver::Driver;
use rupal_database::query::{Insert, Merge, Select, Truncate, Update, Upsert};
use rupal_database::schema::{Column, ColumnSize, DefaultValue, Table};
use rupal_database::{Args, CondValue, Delete, Value, args, escape_like};

/// What a case builds.
pub enum Built {
    Select(Select),
    Insert(Insert),
    Update(Update),
    Delete(Delete),
    Truncate(Truncate),
    Upsert(Upsert),
    Merge(Merge),
}

pub fn v<T: Into<Value>>(x: T) -> Value {
    x.into()
}

#[allow(clippy::too_many_lines)]
pub fn build(d: Driver, name: &str) -> Option<Built> {
    let sel = || Select::new(d, "rupal_test_node", Some("n"));
    let b = match name {
        "insert_single" => {
            let mut q = Insert::new(d, "rupal_test_users");
            q.set([("uid", v(0)), ("name", v(""))]);
            Built::Insert(q)
        }
        "insert_fields_values" => {
            let mut q = Insert::new(d, "rupal_test_users");
            q.fields(&["uid", "name"]).values(vec![v(1), v("admin")]);
            Built::Insert(q)
        }
        "insert_multi" => {
            let mut q = Insert::new(d, "rupal_test_users");
            q.fields(&["uid", "name"]).values(vec![v(2), v("editor")]);
            q.values_named(&[("uid", v(3)), ("name", v("writer"))])
                .unwrap();
            q.values(vec![v(4), v("50%_off")]);
            Built::Insert(q)
        }
        "insert_multi_serial" => {
            let mut q = Insert::new(d, "rupal_test_node");
            q.fields(&["type", "title", "uid", "status", "created"]);
            for (t, ti, u, s, c) in [
                ("article", "First article", 1, 1, 100),
                ("page", "About us", 1, 1, 200),
                ("article", "Second article", 2, 0, 300),
                ("article", "50% off sale", 3, 1, 400),
                ("page", "Contact", 2, 1, 500),
            ] {
                q.values(vec![v(t), v(ti), v(u), v(s), v(c)]);
            }
            q.returning(Some("nid"));
            Built::Insert(q)
        }
        "insert_kv" => {
            let mut q = Insert::new(d, "rupal_test_kv");
            q.set([
                ("collection", "state"),
                ("name", "system.cron_last"),
                ("value", "i:1;"),
            ]);
            Built::Insert(q)
        }
        "insert_default_serial" => {
            let mut q = Insert::new(d, "rupal_test_node");
            q.use_defaults(&["nid"])
                .set([("type", "page"), ("title", "Defaults")]);
            q.returning(Some("nid"));
            Built::Insert(q)
        }
        "insert_from_query" => {
            let mut sub = sel();
            sub.fields("n", &["nid", "title"])
                .condition("n.type", "article", "=");
            let mut q = Insert::new(d, "rupal_test_copy");
            q.fields(&["nid", "title"]).from_query(sub);
            Built::Insert(q)
        }
        "insert_comment" => {
            let mut q = Insert::new(d, "rupal_test_users");
            q.set([("uid", v(9)), ("name", v("commented"))])
                .comment("Rupal * test; insert");
            Built::Insert(q)
        }
        "select_fields" => {
            let mut q = sel();
            q.fields("n", &["nid", "title"]).order_by("n.nid", "ASC");
            Built::Select(q)
        }
        "select_all_fields" => {
            let mut q = sel();
            q.fields("n", &[]).order_by("n.nid", "ASC");
            Built::Select(q)
        }
        "select_add_field_alias" => {
            let mut q = sel();
            q.add_field("n", "title", Some("t"));
            q.add_field("n", "nid", None);
            q.order_by("nid", "ASC");
            Built::Select(q)
        }
        "select_expression" => {
            let mut q = sel();
            q.add_expression("COUNT(n.nid)", Some("cnt"), Args::new());
            Built::Select(q)
        }
        "select_expression_args" => {
            let mut q = sel();
            q.fields("n", &["nid"]);
            q.add_expression("n.created + :offset", Some("later"), args![":offset" => 10]);
            q.order_by("n.nid", "ASC");
            Built::Select(q)
        }
        "select_expression_default_alias" => {
            let mut q = sel();
            q.add_expression("MAX(n.created)", None, Args::new());
            q.add_expression("MIN(n.created)", None, Args::new());
            Built::Select(q)
        }
        "select_join_alias_clash" => {
            let mut q = sel();
            q.fields("n", &["nid", "uid"]);
            q.inner_join(
                "rupal_test_users",
                Some("u"),
                "[u].[uid] = [n].[uid]",
                Args::new(),
            );
            q.fields("u", &["uid", "name"]).order_by("n.nid", "ASC");
            Built::Select(q)
        }
        "select_left_join_args" => {
            let mut q = sel();
            q.fields("n", &["nid"]);
            q.left_join(
                "rupal_test_users",
                Some("u"),
                "[u].[uid] = [n].[uid] AND [u].[name] = :name",
                args![":name" => "admin"],
            );
            q.add_field("u", "name", None);
            q.order_by("n.nid", "ASC");
            Built::Select(q)
        }
        "select_join_alias_dedupe" => {
            let mut q = sel();
            q.fields("n", &["nid"]);
            let a = q.inner_join(
                "rupal_test_users",
                Some("n"),
                "%alias.uid = n.uid",
                Args::new(),
            );
            q.add_field(&a, "name", None);
            q.order_by("n.nid", "ASC");
            Built::Select(q)
        }
        "select_eq" => simple(sel(), "n.status", v(1).into(), "="),
        "select_ne" => simple(sel(), "n.type", v("page").into(), "<>"),
        "select_gt_lt" => {
            let mut q = sel();
            q.fields("n", &["nid"])
                .condition("n.created", 100, ">")
                .condition("n.created", 500, "<=")
                .order_by("n.nid", "ASC");
            Built::Select(q)
        }
        "select_in" => simple(sel(), "n.nid", CondValue::list([1, 2, 3]), "IN"),
        "select_not_in" => simple(sel(), "n.nid", CondValue::list([1, 2]), "NOT IN"),
        "select_between" => simple(sel(), "n.created", CondValue::list([150, 450]), "BETWEEN"),
        "select_not_between" => simple(
            sel(),
            "n.created",
            CondValue::list([150, 450]),
            "NOT BETWEEN",
        ),
        "select_like" => simple(
            sel(),
            "n.title",
            format!("%{}%", escape_like("50%")).into(),
            "LIKE",
        ),
        "select_like_case" => simple(sel(), "n.title", v("first%").into(), "LIKE"),
        "select_not_like" => simple(sel(), "n.title", v("%article%").into(), "NOT LIKE"),
        "select_like_lowercase_op" => simple(sel(), "n.title", v("About%").into(), "like"),
        "select_is_null" => {
            let mut q = sel();
            q.fields("n", &["nid"])
                .is_null("n.title")
                .is_not_null("n.uid")
                .order_by("n.nid", "ASC");
            Built::Select(q)
        }
        "select_nested_groups" => {
            let mut q = sel();
            q.fields("n", &["nid"]);
            q.condition_group(
                Condition::or().with("n.status", 0, "=").with_group(
                    Condition::and()
                        .with("n.uid", 1, ">")
                        .with("n.type", "page", "="),
                ),
            );
            q.order_by("n.nid", "ASC");
            Built::Select(q)
        }
        "select_single_or_group" => {
            let mut q = sel();
            q.fields("n", &["nid"]);
            q.condition_group(Condition::or().with("n.nid", 1, "="));
            q.order_by("n.nid", "ASC");
            Built::Select(q)
        }
        "select_where" => {
            let mut q = sel();
            q.fields("n", &["nid"])
                .where_("[n].[created] > :ts", args![":ts" => 250])
                .order_by("n.nid", "ASC");
            Built::Select(q)
        }
        "select_field_without_table" => {
            let mut q = sel();
            q.fields("n", &["nid"])
                .condition("nid", 2, "=")
                .order_by("nid", "ASC");
            Built::Select(q)
        }
        "select_group_having" => {
            let mut q = sel();
            q.fields("n", &["type"]);
            q.add_expression("COUNT(*)", Some("cnt"), Args::new());
            q.group_by("n.type")
                .having("COUNT(*) > :min", args![":min" => 1])
                .order_by("n.type", "ASC");
            Built::Select(q)
        }
        "select_having_condition" => {
            let mut q = sel();
            q.fields("n", &["type"]);
            q.add_expression("COUNT(n.nid)", Some("cnt"), Args::new());
            q.group_by("n.type")
                .having_condition("n.type", "article", "=");
            Built::Select(q)
        }
        "select_order_desc" => {
            let mut q = sel();
            q.fields("n", &["nid", "created"])
                .order_by("n.created", "DESC")
                .order_by("n.nid", "ASC");
            Built::Select(q)
        }
        "select_order_invalid_direction" => {
            let mut q = sel();
            q.fields("n", &["nid"]).order_by("n.nid", "sideways");
            Built::Select(q)
        }
        "select_range" => {
            let mut q = sel();
            q.fields("n", &["nid"]).order_by("n.nid", "ASC").range(1, 2);
            Built::Select(q)
        }
        "select_range_zero" => {
            let mut q = sel();
            q.fields("n", &["nid"]).order_by("n.nid", "ASC").range(0, 3);
            Built::Select(q)
        }
        "select_distinct" => {
            let mut q = sel();
            q.fields("n", &["type"])
                .distinct()
                .order_by("n.type", "ASC");
            Built::Select(q)
        }
        "select_union" => {
            let mut q1 = Select::new(d, "rupal_test_node", Some("n"));
            q1.fields("n", &["nid"]).condition("n.type", "page", "=");
            let mut q2 = Select::new(d, "rupal_test_node", Some("m"));
            q2.fields("m", &["nid"]).condition("m.status", 0, "=");
            q1.union(q2, "");
            Built::Select(q1)
        }
        "select_union_all" => {
            let mut q1 = Select::new(d, "rupal_test_node", Some("n"));
            q1.fields("n", &["uid"]);
            let mut q2 = Select::new(d, "rupal_test_users", Some("u"));
            q2.fields("u", &["uid"]);
            q1.union(q2, "ALL");
            Built::Select(q1)
        }
        "select_count_query" => {
            let mut q = sel();
            q.fields("n", &["nid", "title"])
                .condition("n.type", "article", "=")
                .order_by("n.nid", "ASC");
            Built::Select(q.count_query())
        }
        "select_count_query_distinct" => {
            let mut q = sel();
            q.fields("n", &["type"]).distinct();
            Built::Select(q.count_query())
        }
        "select_tags" => {
            let mut q = sel();
            q.fields("n", &["nid"])
                .add_tag("rupal_tag")
                .add_tag("node_access")
                .add_meta_data("base_table", "rupal_test_node")
                .order_by("n.nid", "ASC");
            Built::Select(q)
        }
        "select_comment" => {
            let mut q = sel();
            q.fields("n", &["nid"])
                .comment("Rupal */ comment;")
                .order_by("n.nid", "ASC");
            Built::Select(q)
        }
        "select_in_subquery" => {
            let mut sub = Select::new(d, "rupal_test_users", Some("u"));
            sub.fields("u", &["uid"]).condition("u.name", "admin", "=");
            simple(sel(), "n.uid", sub.into(), "IN")
        }
        "select_exists" => {
            let mut sub = Select::new(d, "rupal_test_users", Some("u"));
            sub.fields("u", &["uid"])
                .where_("[u].[uid] = [n].[uid]", Args::new())
                .condition("u.name", "editor", "=");
            let mut q = sel();
            q.fields("n", &["nid"]).exists(sub).order_by("n.nid", "ASC");
            Built::Select(q)
        }
        "select_not_exists" => {
            let mut sub = Select::new(d, "rupal_test_users", Some("u"));
            sub.fields("u", &["uid"])
                .where_("[u].[uid] = [n].[uid]", Args::new());
            let mut q = sel();
            q.fields("n", &["nid"])
                .not_exists(sub)
                .order_by("n.nid", "ASC");
            Built::Select(q)
        }
        "select_from_subquery" => {
            let mut sub = sel();
            sub.fields("n", &["nid", "type"])
                .condition("n.status", 1, "=");
            let mut q = Select::from_subquery(d, sub, Some("s"));
            q.fields("s", &["type"]);
            q.add_expression("COUNT(*)", Some("cnt"), Args::new());
            q.group_by("s.type").order_by("s.type", "ASC");
            Built::Select(q)
        }
        "select_for_update" => {
            let mut q = sel();
            q.fields("n", &["nid"])
                .condition("n.nid", 1, "=")
                .for_update();
            Built::Select(q)
        }
        "select_expression_alias_like_field" => {
            let mut q = sel();
            q.fields("n", &["nid"]);
            q.add_expression("n.uid", Some("nid"), Args::new());
            q.order_by("n.nid", "ASC");
            Built::Select(q)
        }
        "select_mixed_placeholders" => {
            let mut q = sel();
            q.fields("n", &["nid"])
                .condition("n.type", CondValue::list(["article"]), "IN")
                .condition("n.uid", 1, ">=");
            q.condition_group(
                Condition::or()
                    .with_null("n.title")
                    .with("n.title", "", "<>"),
            );
            q.order_by("n.nid", "ASC");
            Built::Select(q)
        }
        "select_prefixed" => {
            let mut q = sel();
            q.fields("n", &["nid"]).condition("n.nid", 1, "=");
            Built::Select(q)
        }
        "select_prefixed_join" => {
            let mut q = sel();
            q.fields("n", &["nid"]);
            q.inner_join(
                "rupal_test_users",
                Some("u"),
                "[u].[uid] = [n].[uid]",
                Args::new(),
            );
            Built::Select(q)
        }
        "update_simple" => {
            let mut q = Update::new(d, "rupal_test_node");
            q.fields([("status", 0)]).condition("nid", 1, "=");
            Built::Update(q)
        }
        "update_multi_fields" => {
            let mut q = Update::new(d, "rupal_test_node");
            q.fields([("title", v("Renamed")), ("uid", v(2))])
                .condition("nid", CondValue::list([2, 3]), "IN");
            Built::Update(q)
        }
        "update_expression" => {
            let mut q = Update::new(d, "rupal_test_node");
            q.expression("created", "[created] + :inc", args![":inc" => 5])
                .condition("type", "page", "=");
            Built::Update(q)
        }
        "update_expression_and_field" => {
            let mut q = Update::new(d, "rupal_test_node");
            q.fields([("status", v(1)), ("title", v("X"))])
                .expression("created", "[created] * 2", Args::new())
                .condition("nid", 4, "=");
            Built::Update(q)
        }
        "update_no_condition" => {
            let mut q = Update::new(d, "rupal_test_copy");
            q.fields([("title", "all")]);
            Built::Update(q)
        }
        "update_expression_subquery" => {
            let mut sub = Select::new(d, "rupal_test_users", Some("u"));
            sub.add_expression("MAX([u].[uid])", None, Args::new());
            let mut q = Update::new(d, "rupal_test_node");
            q.expression_query("uid", sub).condition("nid", 5, "=");
            Built::Update(q)
        }
        "merge_insert" => {
            let mut q = Merge::new(d, "rupal_test_kv");
            q.keys([("collection", "state"), ("name", "merge.new")])
                .fields([("value", "s:3:\"new\";")]);
            Built::Merge(q)
        }
        "merge_update" => {
            let mut q = Merge::new(d, "rupal_test_kv");
            q.keys([("collection", "state"), ("name", "merge.new")])
                .fields([("value", "s:3:\"upd\";")]);
            Built::Merge(q)
        }
        "merge_insert_update_fields" => {
            let mut q = Merge::new(d, "rupal_test_users");
            q.key("uid", 20)
                .insert_fields([("uid", v(20)), ("name", v("merged"))])
                .update_fields([("name", "merged2")]);
            Built::Merge(q)
        }
        "merge_expression" => {
            let mut q = Merge::new(d, "rupal_test_node");
            q.key("nid", 1).fields([("title", "Merged")]).expression(
                "created",
                "[created] + :d",
                args![":d" => 1],
            );
            Built::Merge(q)
        }
        "upsert_multi" => {
            let mut q = Upsert::new(d, "rupal_test_kv");
            q.key("name").fields(&["collection", "name", "value"]);
            q.values(vec![v("state"), v("upsert.a"), v("A")]);
            q.values(vec![v("state"), v("upsert.b"), v("B")]);
            Built::Upsert(q)
        }
        "upsert_users" => {
            let mut q = Upsert::new(d, "rupal_test_users");
            q.key("uid").fields(&["uid", "name"]);
            q.values(vec![v(30), v("u30")]);
            q.values(vec![v(1), v("admin2")]);
            Built::Upsert(q)
        }
        "upsert_key_only" => {
            let mut q = Upsert::new(d, "rupal_test_users");
            q.key("uid").fields(&["uid"]);
            q.values(vec![v(31)]);
            Built::Upsert(q)
        }
        "delete_condition" => {
            let mut q = Delete::new(d, "rupal_test_node");
            q.condition("nid", 6, "=");
            Built::Delete(q)
        }
        "delete_in" => {
            let mut q = Delete::new(d, "rupal_test_users");
            q.condition("uid", CondValue::list([30, 31]), "IN");
            Built::Delete(q)
        }
        "delete_all" => Built::Delete(Delete::new(d, "rupal_test_kv")),
        "truncate" => Built::Truncate(Truncate::new(d, "rupal_test_copy")),
        "delete_prefixed" => {
            let mut q = Delete::new(d, "rupal_test_node");
            q.condition("nid", 1, "=");
            Built::Delete(q)
        }
        "truncate_prefixed" => Built::Truncate(Truncate::new(d, "rupal_test_node")),
        "update_prefixed" => {
            let mut q = Update::new(d, "rupal_test_node");
            q.fields([("status", 1)]).condition("nid", 1, "=");
            Built::Update(q)
        }
        "insert_prefixed" => {
            let mut q = Insert::new(d, "rupal_test_node");
            q.set([("title", "x")]);
            Built::Insert(q)
        }
        _ => return None,
    };
    Some(b)
}

pub fn simple(mut q: Select, field: &str, value: CondValue, op: &str) -> Built {
    q.fields("n", &["nid"]);
    q.condition(field, value, op);
    q.order_by("n.nid", "ASC");
    Built::Select(q)
}

/// The same definitions as `generate.php`.
pub fn tables() -> Vec<Table> {
    use DefaultValue as D;
    vec![
        Table::new("rupal_test_schema_types")
            .description("Rupal schema type test; all types")
            .column(Column::serial("id").description("Primary ID"))
            .column(
                Column::int("i_tiny")
                    .size(ColumnSize::Tiny)
                    .not_null(true)
                    .default_value(D::Int(0)),
            )
            .column(
                Column::int("i_small")
                    .size(ColumnSize::Small)
                    .unsigned(true),
            )
            .column(
                Column::int("i_medium")
                    .size(ColumnSize::Medium)
                    .not_null(false),
            )
            .column(
                Column::int("i_normal")
                    .unsigned(true)
                    .not_null(true)
                    .default_value(D::Int(7)),
            )
            .column(
                Column::int("i_big")
                    .size(ColumnSize::Big)
                    .not_null(true)
                    .default_value(D::Int(0)),
            )
            .column(
                Column::varchar("v", 255)
                    .not_null(true)
                    .default_value(D::Str(String::new())),
            )
            .column(Column::varchar_ascii("va", 64))
            .column(Column::varchar("vb", 32).binary(true))
            .column(
                Column::char("c", 2)
                    .not_null(true)
                    .default_value(D::Str("en".into())),
            )
            .column(Column::text("t_tiny").size(ColumnSize::Tiny))
            .column(Column::text("t_medium").size(ColumnSize::Medium))
            .column(Column::text("t_big").size(ColumnSize::Big).not_null(true))
            .column(Column::text("t").description("It's text"))
            .column(Column::blob("b"))
            .column(Column::blob("b_big").size(ColumnSize::Big).not_null(true))
            .column(
                Column::numeric("n", 10, 2)
                    .not_null(true)
                    .default_value(D::Float(0.5)),
            )
            .column(Column::float("f"))
            .column(Column::float("f_big").size(ColumnSize::Big).unsigned(true))
            .primary_key(&["id"]),
        Table::new("rupal_test_schema_keys")
            .column(
                Column::varchar("a", 255)
                    .not_null(true)
                    .default_value(D::Str(String::new())),
            )
            .column(
                Column::varchar_ascii("b", 255)
                    .not_null(true)
                    .default_value(D::Str(String::new())),
            )
            .column(Column::int("c").not_null(true).default_value(D::Int(0)))
            .column(Column::text("d"))
            .column(Column::varchar("e", 100))
            .primary_key(&["a", "c"])
            .unique_key("b_c", &["b", "c"])
            .index("a_idx", vec!["a".into()])
            .index("d_prefix", vec![("d", 30).into()])
            .index("multi", vec!["c".into(), ("a", 100).into(), "e".into()]),
        Table::new("rupal_test_schema_big")
            .column(Column::serial("id").size(ColumnSize::Big))
            .column(
                Column::varchar("name", 32)
                    .binary(false)
                    .not_null(true)
                    .default_value(D::Str("it's".into())),
            )
            .primary_key(&["id"])
            .unique_key("name", &["name"]),
    ]
}
