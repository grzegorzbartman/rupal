//! `ResponsiveImageStyleListBuilder` (`entity.responsive_image_style.collection`,
//! `/admin/config/media/responsive-image-style`): label and
//! the operations edit, duplicate and delete. The add, edit, duplicate and
//! delete forms are not ported (501).

use rupal_form::php::t;
use rupal_page::admin_list::{self, arr, list, text};
use rupal_page::controller::{ControllerRequest, ControllerResponse};
use rupal_page::{PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};

async fn style_list(
    ctx: &PageContext,
    request: &ControllerRequest,
) -> Result<ControllerResponse, PageError> {
    let mut styles =
        admin_list::config_entities(&request.services.conn, "responsive_image.styles.").await?;
    admin_list::sort_config_entities(&mut styles, "label");
    let mut header = PhpArray::new();
    header.insert("label", t("Label", &[]));
    header.insert("operations", t("Operations", &[]));
    let destination = "/admin/config/media/responsive-image-style";
    let mut rows = PhpArray::new();
    for (id, s) in &styles {
        let op = |title: &str, route: &str, dest: bool| {
            admin_list::operation(
                t(title, &[]),
                &admin_list::route_url(
                    route,
                    &[("responsive_image_style", id)],
                    dest.then_some(destination),
                ),
            )
        };
        let ops = vec![
            (
                "edit",
                op("Edit", "entity.responsive_image_style.edit_form", true),
            ),
            (
                "duplicate",
                op(
                    "Duplicate",
                    "entity.responsive_image_style.duplicate_form",
                    false,
                ),
            ),
            (
                "delete",
                op("Delete", "entity.responsive_image_style.delete_form", true),
            ),
        ];
        let mut row = PhpArray::new();
        row.insert("label", Value::str(&text(s.get("label"))));
        row.insert("operations", admin_list::operations_cell(ops, &ctx.theme));
        rows.push(Value::Array(row));
    }
    let mut table = admin_list::table(
        ctx,
        header,
        rows,
        t(
            "There are no @label yet.",
            &[("@label", Value::str("responsive image styles"))],
        ),
    );
    table.insert(
        "#cache",
        Value::Array(arr(&[
            ("tags", list(&["config:responsive_image_style_list"])),
            ("max-age", Value::Int(0)),
        ])),
    );
    admin_list::page(&arr(&[("table", Value::Array(table))]))
}

rupal_page::request_controller!(
    /// `entity_list.responsive_image_style` (`entity.responsive_image_style.collection`).
    ResponsiveImageStyleListController,
    "entity_list.responsive_image_style",
    |ctx, request| { style_list(ctx, request).await }
);
