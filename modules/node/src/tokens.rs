//! `NodeTokensHooks::tokens()`: the `node` tokens.

use rupal_token::date::{add_date_format_dependency, format};
use rupal_token::{
    Replacements, TokenData, TokenDataItem, TokenError, TokenValue, TokensArgs, TokensHook,
};

/// The default `trim_length` of the teaser display's body component.
fn teaser_trim_length(args: &TokensArgs<'_>, bundle: &str) -> Option<i64> {
    let display = args
        .env()
        .config(&format!("core.entity_view_display.node.{bundle}.teaser"))?;
    let body = display
        .get("content")?
        .as_array()?
        .get("body")?
        .as_array()?;
    match body.get("settings")?.as_array()?.get("trim_length")? {
        rupal_php_compat::Value::Int(i) => Some(*i),
        _ => None,
    }
}

/// `TextSummary::generate($text, $format, $size)` for the cases that need no
/// filter list: a `<!--break-->` delimiter, size 0 or a short text.
fn text_summary(
    args: &TokensArgs<'_>,
    text: &str,
    format: Option<&str>,
    size: i64,
) -> Result<String, TokenError> {
    let delimiter = text.find("<!--break-->");
    if size == 0 && delimiter.is_none() {
        return Ok(text.to_owned());
    }
    if let Some(d) = delimiter {
        return Ok(text[..d].to_owned());
    }
    if let Some(f) = format
        && args.env().config(&format!("filter.format.{f}")).is_none()
    {
        return Ok(String::new());
    }
    if i64::try_from(text.chars().count()).unwrap_or(i64::MAX) <= size {
        return Ok(text.to_owned());
    }
    Err(TokenError::Php(
        "TextSummary::generate() of a long text is not ported".into(),
    ))
}

/// `hook_tokens()` of the node module.
///
/// # Errors
///
/// [`TokenError`] from URL generation, the summary of a long body, or the
/// PHP `TypeError` of a missing teaser `trim_length`.
#[rupal_hook::hook(TokensHook)]
pub fn tokens(args: &mut TokensArgs<'_>) -> Result<Replacements, TokenError> {
    let mut r = Replacements::new();
    if args.token_type != "node" {
        return Ok(r);
    }
    let Some(node) = args.data.node().cloned() else {
        return Ok(r);
    };
    let env = args.service.env();
    let nid = node.nid.to_string();
    for (name, original) in args.tokens {
        let value = match name.as_str() {
            "nid" => TokenValue::plain(&nid),
            "uuid" => TokenValue::plain(&node.uuid),
            "vid" => TokenValue::plain(node.vid.to_string()),
            "type" => TokenValue::plain(&node.bundle),
            "type-name" => TokenValue::plain(&node.bundle_label),
            "title" => TokenValue::plain(&node.title),
            "body" | "summary" => {
                let Some(item) = &node.body else { continue };
                let output = if name == "summary"
                    && let Some(summary) = item.summary_processed.as_ref().filter(|s| !s.is_empty())
                {
                    summary.clone()
                } else if name == "summary" {
                    let Some(length) = teaser_trim_length(args, &node.bundle) else {
                        // The default settings of `text_summary_or_trimmed`
                        // do not exist in Drupal 12: PHP passes NULL.
                        return Err(TokenError::Php(
                            "TypeError: Drupal\\text\\TextSummary::generate(): Argument #3 ($size) must be of type int, null given".into(),
                        ));
                    };
                    text_summary(args, &item.processed, item.format.as_deref(), length)?
                } else {
                    item.processed.clone()
                };
                TokenValue::markup(output)
            }
            "langcode" => TokenValue::plain(&node.langcode),
            "published_status" => TokenValue::markup(if node.status {
                "Published"
            } else {
                "Unpublished"
            }),
            "url" => TokenValue::plain(
                env.url("entity.node.canonical", &[("node", nid.clone())], true)?
                    .url,
            ),
            "edit-url" => TokenValue::plain(
                env.url("entity.node.edit_form", &[("node", nid.clone())], true)?
                    .url,
            ),
            "author" => {
                let Some(owner) = &node.owner else { continue };
                args.metadata.add_tags(&owner.cache_tags);
                TokenValue::plain(owner.display_name(env))
            }
            "created" | "changed" => {
                add_date_format_dependency(env, "medium", args.metadata);
                let ts = if name == "created" {
                    node.created
                } else {
                    node.changed
                };
                TokenValue::plain(format(env, ts, "medium", "", None))
            }
            _ => continue,
        };
        r.set(original, value);
    }
    let author_tokens = args.service.find_with_prefix(args.tokens, "author");
    if !author_tokens.is_empty() {
        let mut data = TokenData::new();
        if let Some(owner) = &node.owner {
            data = data.with("user", TokenDataItem::User(owner.clone()));
        }
        r.add_missing(args.service.generate(
            "user",
            &author_tokens,
            &data,
            args.options,
            args.metadata,
        )?);
    }
    for (prefix, ts) in [("created", node.created), ("changed", node.changed)] {
        let tokens = args.service.find_with_prefix(args.tokens, prefix);
        if !tokens.is_empty() {
            let data = TokenData::new().with("date", TokenDataItem::Date(ts));
            r.add_missing(args.service.generate(
                "date",
                &tokens,
                &data,
                args.options,
                args.metadata,
            )?);
        }
    }
    Ok(r)
}
