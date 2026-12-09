//! Help topics: Rupal's own topics, declared in Rust
//! ([`defs::TOPICS`]), and the order of the topic list
//! (`HelpTopicSection::getPlugins()`).
//!
//! A page in a Rupal theme lists and shows these topics. A site on a Drupal
//! theme lists Drupal's topics from the docroot instead ([`crate::legacy`]).
//! This module reads no file.

pub mod defs;

/// One help topic as the topic list needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpTopic {
    /// The plugin ID (`core.content_structure`).
    pub id: String,
    /// `label`.
    pub label: String,
    /// `top_level`.
    pub top_level: bool,
    /// `related`.
    pub related: Vec<String>,
}

/// One part of a topic's text. Each string is one translatable source
/// string (inline HTML: `<em>`, `<strong>`, `<code>` and the links of
/// [`defs`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// A heading (`<h2>`).
    H2(&'static str),
    /// A paragraph.
    P(&'static str),
    /// A bulleted list.
    Ul(&'static [&'static str]),
    /// A numbered list.
    Ol(&'static [&'static str]),
}

/// A help topic of Rupal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Topic {
    /// The ID: `<provider>.<name>`; the provider is `core` or the module the
    /// topic needs.
    pub id: &'static str,
    /// The title (translatable).
    pub label: &'static str,
    /// Listed on `/admin/help`.
    pub top_level: bool,
    /// The IDs of related topics.
    pub related: &'static [&'static str],
    /// The text.
    pub body: &'static [Part],
}

impl Topic {
    /// The provider: the ID before the first `.`.
    #[must_use]
    pub fn provider(&self) -> &'static str {
        self.id.split('.').next().unwrap_or_default()
    }

    /// The topic for the list.
    #[must_use]
    pub fn summary(&self) -> HelpTopic {
        HelpTopic {
            id: self.id.to_owned(),
            label: translate(self.label),
            top_level: self.top_level,
            related: self.related.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    /// Every translatable source string of the topic: the label, then the
    /// parts in order (Rupal's string catalog).
    #[must_use]
    pub fn strings(&self) -> Vec<&'static str> {
        let mut out = vec![self.label];
        for part in self.body {
            match part {
                Part::H2(s) | Part::P(s) => out.push(s),
                Part::Ul(items) | Part::Ol(items) => out.extend(items.iter().copied()),
            }
        }
        out
    }
}

/// The translation of a topic string in the request's language.
fn translate(source: &str) -> String {
    rupal_string_translation::translate(source, "").into_owned()
}

/// Rupal's topics whose provider is `core` or an enabled module.
#[must_use]
pub fn enabled(modules: &[String]) -> Vec<&'static Topic> {
    defs::TOPICS
        .iter()
        .filter(|t| t.provider() == "core" || modules.iter().any(|m| m == t.provider()))
        .collect()
}

/// The topic `id` when its provider is enabled.
#[must_use]
pub fn find(modules: &[String], id: &str) -> Option<&'static Topic> {
    enabled(modules).into_iter().find(|t| t.id == id)
}

/// The targets of the links in a topic text: a route without parameters
/// (`route:<name>`) or another topic (`topic:<id>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkTarget<'a> {
    /// `route:<name>`.
    Route(&'a str),
    /// `topic:<id>`.
    Topic(&'a str),
}

/// The target of an `href` value (`route:<name>`, `topic:<id>`).
fn link_target(href: &str) -> Option<LinkTarget<'_>> {
    if let Some(r) = href.strip_prefix("route:") {
        Some(LinkTarget::Route(r))
    } else {
        href.strip_prefix("topic:").map(LinkTarget::Topic)
    }
}

/// Every link target of `text` (`<a href="route:...">`, `<a href="topic:...">`).
#[must_use]
pub fn link_targets(text: &str) -> Vec<LinkTarget<'_>> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("<a href=\"") {
        let after = &rest[i + 9..];
        let Some(end) = after.find('"') else { break };
        out.extend(link_target(&after[..end]));
        rest = &after[end..];
    }
    out
}

/// `text` with each `route:`/`topic:` link resolved by `url`: the URL, or
/// `None` for plain text (the link text without the `<a>` element, as
/// `help_route_link()` prints a link the user cannot follow).
#[must_use]
pub fn resolve_links(text: &str, url: &dyn Fn(LinkTarget<'_>) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("<a href=\"") {
        let after = &rest[i + 9..];
        let parsed = after.find('"').and_then(|end| {
            let href = &after[..end];
            let tail = after.get(end + 1..)?.strip_prefix('>')?;
            let close = tail.find("</a>")?;
            let target = link_target(href)?;
            Some((target, &tail[..close], &tail[close + 4..]))
        });
        match parsed {
            Some((target, label, tail)) => {
                out.push_str(&rest[..i]);
                match url(target) {
                    Some(u) => {
                        out.push_str("<a href=\"");
                        out.push_str(&rupal_component::html::escape(&u));
                        out.push_str("\">");
                        out.push_str(label);
                        out.push_str("</a>");
                    }
                    None => out.push_str(label),
                }
                rest = tail;
            }
            None => {
                out.push_str(&rest[..i + 9]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The topic text as HTML in the request's language, with the links
/// resolved by `url`.
#[must_use]
pub fn render_body(topic: &Topic, url: &dyn Fn(LinkTarget<'_>) -> Option<String>) -> String {
    let mut out = String::new();
    let text = |s: &str| resolve_links(&translate(s), url);
    for part in topic.body {
        match part {
            Part::H2(s) => {
                out.push_str("<h2>");
                out.push_str(&text(s));
                out.push_str("</h2>");
            }
            Part::P(s) => {
                out.push_str("<p>");
                out.push_str(&text(s));
                out.push_str("</p>");
            }
            Part::Ul(items) | Part::Ol(items) => {
                let tag = if matches!(part, Part::Ul(_)) {
                    "ul"
                } else {
                    "ol"
                };
                out.push('<');
                out.push_str(tag);
                out.push('>');
                for item in *items {
                    out.push_str("<li>");
                    out.push_str(&text(item));
                    out.push_str("</li>");
                }
                out.push_str("</");
                out.push_str(tag);
                out.push('>');
            }
        }
    }
    out
}

/// The related topics of `topic` (`HelpTopicPluginController`): its own
/// related topics and the topics that name it as related, enabled ones
/// only, without itself, sorted by label.
#[must_use]
pub fn related(modules: &[String], topic: &Topic) -> Vec<&'static Topic> {
    let enabled = enabled(modules);
    let mut out: Vec<&'static Topic> = enabled
        .iter()
        .copied()
        .filter(|t| t.id != topic.id)
        .filter(|t| topic.related.contains(&t.id) || t.related.contains(&topic.id))
        .collect();
    let mut keyed: Vec<(String, &'static Topic)> =
        out.drain(..).map(|t| (translate(t.label), t)).collect();
    keyed.sort_by(|a, b| strnatcasecmp(&a.0, &b.0).then_with(|| a.1.id.cmp(b.1.id)));
    keyed.into_iter().map(|(_, t)| t).collect()
}

/// PHP `strnatcasecmp()` for ASCII labels: case-insensitive, digit runs
/// compared by value.
#[must_use]
pub fn strnatcasecmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let a = a.to_ascii_lowercase();
    let b = b.to_ascii_lowercase();
    let (mut x, mut y) = (a.as_bytes(), b.as_bytes());
    loop {
        // natsort skips leading whitespace.
        while let Some((c, rest)) = x.split_first() {
            if c.is_ascii_whitespace() {
                x = rest;
            } else {
                break;
            }
        }
        while let Some((c, rest)) = y.split_first() {
            if c.is_ascii_whitespace() {
                y = rest;
            } else {
                break;
            }
        }
        match (x.first(), y.first()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let lx = x.iter().take_while(|c| c.is_ascii_digit()).count();
                let ly = y.iter().take_while(|c| c.is_ascii_digit()).count();
                let (nx, rx) = x.split_at(lx);
                let (ny, ry) = y.split_at(ly);
                let tx = nx.iter().skip_while(|c| **c == b'0').count();
                let ty = ny.iter().skip_while(|c| **c == b'0').count();
                let ord = tx.cmp(&ty).then_with(|| nx[lx - tx..].cmp(&ny[ly - ty..]));
                if ord != Ordering::Equal {
                    return ord;
                }
                x = rx;
                y = ry;
            }
            (Some(c), Some(d)) => {
                if c != d {
                    return c.cmp(d);
                }
                x = &x[1..];
                y = &y[1..];
            }
        }
    }
}

/// `HelpTopicSection::getPlugins()`: the top-level topics sorted by label
/// (`strnatcasecmp()`), then by plugin ID.
#[must_use]
pub fn top_level(mut topics: Vec<HelpTopic>) -> Vec<HelpTopic> {
    topics.retain(|t| t.top_level);
    topics.sort_by(|a, b| {
        if a.label == b.label {
            a.id.cmp(&b.id)
        } else {
            strnatcasecmp(&a.label, &b.label)
        }
    });
    topics
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::cmp::Ordering;
    use std::collections::BTreeSet;

    #[test]
    fn natural_case_insensitive_order() {
        assert_eq!(strnatcasecmp("a2", "a10"), Ordering::Less);
        assert_eq!(strnatcasecmp("Making", "managing"), Ordering::Less);
        assert_eq!(strnatcasecmp("abc", "ABC"), Ordering::Equal);
    }

    /// Every topic has a unique ID with a declared provider, its related
    /// topics exist, and each link names a declared route without
    /// parameters or a topic.
    #[test]
    fn topics_are_valid() {
        let mut ids = BTreeSet::new();
        let routes: std::collections::BTreeMap<&str, &str> = rupal_extension::all()
            .iter()
            .flat_map(|e| e.routes.iter().map(|r| (r.name, r.path)))
            .collect();
        for t in defs::TOPICS {
            assert!(ids.insert(t.id), "duplicate topic {}", t.id);
            let p = t.provider();
            assert!(
                p == "core" || rupal_extension::find(p).is_some(),
                "{}: unknown provider {p}",
                t.id
            );
            assert!(!t.body.is_empty(), "{}", t.id);
        }
        for t in defs::TOPICS {
            for r in t.related {
                assert!(ids.contains(r), "{}: unknown related topic {r}", t.id);
            }
            for s in t.strings() {
                assert!(
                    !s.contains("Drupal.org") && !s.contains("drupal.org"),
                    "{s}"
                );
                for target in link_targets(s) {
                    match target {
                        LinkTarget::Route(r) => {
                            let path = routes.get(r).unwrap_or_else(|| {
                                panic!("{}: unknown route {r}", t.id);
                            });
                            assert!(!path.contains('{'), "{}: route {r} has parameters", t.id);
                        }
                        LinkTarget::Topic(id) => {
                            assert!(ids.contains(id), "{}: unknown topic link {id}", t.id);
                        }
                    }
                }
            }
        }
        assert!(defs::TOPICS.iter().filter(|t| t.top_level).count() >= 10);
    }

    #[test]
    fn links_resolve_or_become_text() {
        let text = "See <a href=\"route:system.status\">Status</a>, <a href=\"topic:x.y\">X</a> and <a href=\"https://example.com\">E</a>.";
        let out = resolve_links(text, &|t| match t {
            LinkTarget::Route(r) => Some(format!("/r/{r}")),
            LinkTarget::Topic(_) => None,
        });
        assert_eq!(
            out,
            "See <a href=\"/r/system.status\">Status</a>, X and <a href=\"https://example.com\">E</a>."
        );
    }

    #[test]
    fn providers_decide_the_enabled_topics() {
        let none: Vec<String> = Vec::new();
        assert!(enabled(&none).iter().all(|t| t.provider() == "core"));
        let node = vec!["node".to_owned()];
        assert!(find(&node, "node.content").is_some());
        assert!(find(&none, "node.content").is_none());
        let t = find(&node, "node.content").unwrap();
        let rel: Vec<&str> = related(&node, t).iter().map(|t| t.id).collect();
        assert!(rel.contains(&"node.creating_content"));
        // Named as related by core.getting_started.
        assert!(rel.contains(&"core.getting_started"));
    }
}
