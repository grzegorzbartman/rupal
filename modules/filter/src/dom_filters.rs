//! The filters that change elements of a loaded DOM by their `data-*`
//! attributes: `FilterAlign`
//! (`filter_align`) and `FilterCaption` (`filter_caption`).

use rupal_component::html::{self as html_dom, DomNode};
use rupal_php_compat::{PhpArray, Value};

/// `FilterAlign::process()`: `data-align` is removed from every element; a
/// value of `left`, `center` or `right` appends the class `align-<value>`.
#[must_use]
pub fn align(text: &str) -> String {
    if !text.to_lowercase().contains("data-align") {
        return text.to_owned();
    }
    let document = html_dom::load(text);
    html_dom::serialize_rewriting(&document, &|_, attrs| {
        let Some(pos) = attrs.iter().position(|(n, _)| n == "data-align") else {
            return;
        };
        let (_, align) = attrs.remove(pos);
        if !matches!(align.as_str(), "left" | "center" | "right") {
            return;
        }
        let class = match attrs.iter().find(|(n, _)| n == "class") {
            Some((_, c)) if !c.is_empty() => format!("{c} align-{align}"),
            _ => format!("align-{align}"),
        };
        match attrs.iter_mut().find(|(n, _)| n == "class") {
            Some((_, v)) => *v = class,
            None => attrs.push(("class".into(), class)),
        }
    })
}

/// The `filter_html` settings of a caption (`FilterCaption::process()`).
const CAPTION_ALLOWED_HTML: &str = "<a href hreflang target rel> <em> <strong> <cite> <code> <br>";

/// The `filter_caption` theme hook's variables of one captioned element.
struct Figure {
    /// `#tag`: the captioned element's tag name.
    tag: String,
    /// `#classes`: its `class` attribute.
    classes: String,
    /// `#caption`: the filtered caption.
    caption: String,
}

impl Figure {
    /// The rendered `filter_caption` of `node` (its `C14N()`), loaded again
    /// (`Html::load($altered_html)`): the nodes that replace it.
    ///
    /// The markup is the `filter_caption` template of Drupal's starterkit
    /// and admin themes (`caption caption-<tag>` classes), the markup the
    /// reference site renders; Rupal's themes have no template of their
    /// own for it.
    fn render(&self, node: &str) -> Vec<DomNode> {
        // Twig: `{% if classes %}` is false for "" and "0".
        let classes = if self.classes.is_empty() || self.classes == "0" {
            String::new()
        } else {
            format!(" {}", rupal_component::html::escape(&self.classes))
        };
        let html = format!(
            "<figure role=\"group\" class=\"caption caption-{}{classes}\">\n{node}\n<figcaption>{}</figcaption>\n</figure>\n",
            rupal_component::html::escape(&self.tag),
            self.caption,
        );
        html_dom::body_nodes(&html_dom::load(&html))
    }
}

/// A caption that PHP cannot apply (an error in `FilterCaption::process()`).
struct Unsupported;

/// `FilterCaption::process()`: every element with a non-empty
/// `data-caption` (after `filter_html` with the inline tags) is replaced by
/// a `<figure>` with the element (or the `<a>` around it) and a
/// `<figcaption>`; the element's classes move to the figure. `None`: an
/// input where PHP fails (a second captioned element in an `<a>` that was
/// already replaced).
#[must_use]
pub fn caption(text: &str) -> Option<String> {
    if !text.to_lowercase().contains("data-caption") {
        return Some(text.to_owned());
    }
    let mut settings = PhpArray::new();
    settings.insert("allowed_html", Value::str(CAPTION_ALLOWED_HTML));
    settings.insert("filter_html_help", Value::Bool(false));
    settings.insert("filter_html_nofollow", Value::Bool(false));
    let mut nodes = html_dom::body_nodes(&html_dom::load(text));
    match caption_children(&mut nodes, "body", &settings) {
        Ok(None) => Some(html_dom::serialize_nodes(&nodes)),
        Ok(Some(_)) | Err(Unsupported) => None,
    }
}

/// The filtered caption of a `data-caption` value (`Html::escape()` then
/// `Html::decodeEntities()` give the value itself), `None` when PHP skips
/// the element: an empty caption that is not a single space (the Media
/// Embed plugin's new caption).
fn figure_caption(raw: &str, settings: &PhpArray) -> Result<Option<String>, Unsupported> {
    let caption = crate::html_filter::filter_html(raw, settings).ok_or(Unsupported)?;
    Ok((!caption.is_empty() || raw == " ").then_some(caption))
}

/// Processes the children of an element named `parent` in document order
/// (the order of PHP's `//*[@data-caption]` query). `Some(figure)`: a
/// captioned child of an `<a>` replaces that `<a>` (the caller's element).
fn caption_children(
    children: &mut Vec<DomNode>,
    parent: &str,
    settings: &PhpArray,
) -> Result<Option<Figure>, Unsupported> {
    let mut i = 0;
    while i < children.len() {
        let DomNode::Element(e) = &mut children[i] else {
            i += 1;
            continue;
        };
        let mut figure = None;
        if let Some(raw) = e.attr("data-caption").map(str::to_owned) {
            e.remove_attr("data-caption");
            if let Some(caption) = figure_caption(&raw, settings)? {
                let classes = e.attr("class").unwrap_or_default().to_owned();
                e.remove_attr("class");
                figure = Some(Figure {
                    tag: e.name.clone(),
                    classes,
                    caption,
                });
            }
        }
        if let Some(figure) = figure {
            if parent == "a" {
                // PHP: a later captioned child of the replaced `<a>` has no
                // grandparent (`insertBefore()` on NULL); a later child with
                // an empty caption is skipped before that.
                for n in &children[i + 1..] {
                    if let DomNode::Element(e) = n
                        && let Some(raw) = e.attr("data-caption")
                        && figure_caption(raw, settings)?.is_some()
                    {
                        return Err(Unsupported);
                    }
                }
                return Ok(Some(figure));
            }
            i = replace(children, i, &figure);
            continue;
        }
        // Not replaced: its descendants are still in the document.
        let name = e.name.clone();
        if let Some(figure) = caption_children(&mut e.children, &name, settings)? {
            i = replace(children, i, &figure);
            continue;
        }
        i += 1;
    }
    Ok(None)
}

/// Replaces `children[i]` by the figure of it; the index after the new
/// nodes (they are not in PHP's query result).
fn replace(children: &mut Vec<DomNode>, i: usize, figure: &Figure) -> usize {
    let nodes = figure.render(&html_dom::c14n(&children[i]));
    let n = nodes.len();
    children.splice(i..=i, nodes);
    i + n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn align_classes() {
        assert_eq!(
            align("<p data-align=\"center\" class=\"x\">a</p><img data-align=\"up\" src=\"/a\">"),
            "<p class=\"x align-center\">a</p><img src=\"/a\">"
        );
        assert_eq!(align("<p>no align</p>"), "<p>no align</p>");
    }

    /// Outputs of PHP's `FilterCaption::process()` (`drush php:script` on
    /// the reference site, 2026-12-06).
    #[test]
    fn caption_moves_link_and_classes() {
        assert_eq!(
            caption("<p><a href=\"/x\"><img src=\"/a.png\" class=\"c align-left\" data-caption=\"Cap\"></a></p>")
                .unwrap_or_default(),
            "<p><figure role=\"group\" class=\"caption caption-img c align-left\">\n<a href=\"/x\"><img src=\"/a.png\"></a>\n<figcaption>Cap</figcaption>\n</figure>\n</p>"
        );
        // An empty caption only removes the attribute.
        assert_eq!(
            caption("<img src=\"/a.png\" class=\"c\" data-caption=\"<script></script>\">")
                .unwrap_or_default(),
            "<img src=\"/a.png\" class=\"c\">"
        );
        // PHP 12.0.0-rc1: "Call to a member function insertBefore() on null".
        assert!(caption("<a><img data-caption=\"a\"><img data-caption=\"b\"></a>").is_none());
        // The second image is in the detached `<a>`: PHP's output keeps its
        // (empty) attribute.
        assert_eq!(
            caption("<a><img data-caption=\"a\"><img data-caption=\"\"></a>").unwrap_or_default(),
            "<figure role=\"group\" class=\"caption caption-img\">\n<a><img><img data-caption></a>\n<figcaption>a</figcaption>\n</figure>\n"
        );
    }
}
