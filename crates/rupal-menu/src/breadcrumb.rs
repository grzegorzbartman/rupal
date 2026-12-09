//! `breadcrumb` (`BreadcrumbManager`) with the builders of the reference
//! site's modules: `TermBreadcrumbBuilder` (taxonomy, priority 1002),
//! `HelpBreadcrumbBuilder` (help, 900) and `PathBasedBreadcrumbBuilder`
//! (system, 0), then the `hook_system_breadcrumb_alter()` implementations of
//! layout_builder and menu_ui. The result carries the cacheability that PHP's
//! `Breadcrumb` object collects (`SystemBreadcrumbBlock::build()` returns it
//! as `#cache`; the navigation top bar bubbles it).

use crate::MenuError;

/// A parent path that matched a route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchedPath {
    /// The route name.
    pub route_name: String,
    /// The generated URL of the route match (`Url::fromRouteMatch()`).
    pub url: String,
}

/// What the breadcrumb builder needs from the site.
pub trait BreadcrumbEnv {
    /// `getRequestForPath()`: the route of an inbound path (path
    /// processors, matching, parameter conversion); `None` when it does not
    /// match or its parameters do not convert.
    fn match_path(&self, path: &str) -> Option<MatchedPath>;

    /// `AccessManager::check()` for the matched route.
    ///
    /// # Errors
    ///
    /// [`MenuError::NotImplemented`] for access checks Rupal does not have.
    fn access(&self, matched: &MatchedPath) -> Result<bool, MenuError>;

    /// The cache contexts of the access result of [`Self::access`]
    /// (`$breadcrumb->addCacheableDependency($access)`).
    fn access_contexts(&self, _matched: &MatchedPath) -> Vec<String> {
        Vec::new()
    }

    /// `TitleResolver::getTitle()` (`None` when the route has no title).
    ///
    /// # Errors
    ///
    /// [`MenuError::NotImplemented`] for title callbacks Rupal does not have.
    fn title(&self, matched: &MatchedPath) -> Result<Option<String>, MenuError>;

    /// A title that is markup (`TranslatableMarkup` with an escaped `%label`
    /// placeholder, `EntityController::editTitle()`), already safe HTML.
    /// `None`: the title is plain text ([`Self::title`]).
    fn title_markup(&self, _matched: &MatchedPath) -> Option<String> {
        None
    }

    /// `Url::fromRoute($route, $parameters)->toString()`.
    fn route_url(&self, route: &str, parameters: &[(&str, &str)]) -> String {
        let _ = parameters;
        match route {
            "<front>" => "/".to_owned(),
            _ => String::new(),
        }
    }
}

/// One breadcrumb link: text and URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Crumb {
    /// The link text.
    pub text: String,
    /// The URL string.
    pub url: String,
    /// The route of the link's URL (`Url::getRouteName()`); empty when it
    /// is not known.
    pub route_name: String,
    /// `text` is safe HTML (a title with an escaped placeholder), not plain text.
    pub markup: bool,
}

/// `Drupal\Core\Breadcrumb\Breadcrumb`: links and cacheability.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Breadcrumb {
    /// The links, Home first.
    pub links: Vec<Crumb>,
    /// Cache contexts (`Cache::mergeContexts()`: unique, sorted).
    pub contexts: Vec<String>,
    /// Cache tags (`Cache::mergeTags()`: unique, in order).
    pub tags: Vec<String>,
}

impl Breadcrumb {
    /// `addCacheContexts()`.
    pub fn add_contexts<S: AsRef<str>>(&mut self, contexts: &[S]) {
        for c in contexts {
            let c = c.as_ref();
            if !self.contexts.iter().any(|x| x == c) {
                self.contexts.push(c.to_owned());
            }
        }
        self.contexts.sort();
    }

    /// `addCacheTags()`.
    pub fn add_tags<S: AsRef<str>>(&mut self, tags: &[S]) {
        for t in tags {
            let t = t.as_ref();
            if !self.tags.iter().any(|x| x == t) {
                self.tags.push(t.to_owned());
            }
        }
    }

    /// `toRenderable()` decides on the links: an empty breadcrumb renders
    /// only its `#cache`.
    pub fn is_empty(&self) -> bool {
        self.links.is_empty()
    }
}

/// The facts the builders and alters other than the path-based one need
/// (they come from route parameters that the site upcasts).
#[derive(Debug, Clone, Default)]
pub struct BuilderFacts {
    /// The current route name.
    pub route_name: String,
    /// taxonomy is enabled (`TermBreadcrumbBuilder`).
    pub taxonomy: bool,
    /// help is enabled (`HelpBreadcrumbBuilder`).
    pub help: bool,
    /// `entity.taxonomy_term.canonical`: the term ID and its ancestors,
    /// nearest parent first (`loadAllParents()` without the term itself),
    /// as (term ID, name). `None`: no term parameter.
    pub term: Option<(String, Vec<(String, String)>)>,
    /// layout_builder's alter: the route has the `_layout_builder` option and
    /// `section_storage_type` is `defaults`; the value is `entity_type_id`.
    pub layout_builder_defaults: Option<String>,
    /// menu_ui's alter on `menu_ui.link_edit`: the (menu ID, label) of the
    /// edited menu link.
    pub menu_link_menu: Option<(String, String)>,
    /// comment is enabled (`CommentBreadcrumbBuilder`).
    pub comment: bool,
    /// `comment.reply` with an `entity` parameter: the commented entity and
    /// the parent comment.
    pub comment_reply: Option<CommentReplyFacts>,
}

/// The entities of a `comment.reply` breadcrumb.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommentReplyFacts {
    /// The commented entity's type (`node`).
    pub entity_type: String,
    /// Its ID.
    pub entity_id: String,
    /// Its label.
    pub entity_label: String,
    /// The parent comment (`pid`): its ID and subject, when it loads.
    pub parent: Option<(String, String)>,
}

/// `BreadcrumbManager::build()` for the current route.
///
/// # Errors
///
/// From the environment (access checks, title callbacks).
pub fn build(
    facts: &BuilderFacts,
    path_info: &str,
    front: &str,
    is_front: bool,
    env: &dyn BreadcrumbEnv,
) -> Result<Breadcrumb, MenuError> {
    // The cacheability that `applies()` adds (all builders add `route`).
    let mut applies = Breadcrumb::default();
    let mut built = None;
    if facts.taxonomy {
        applies.add_contexts(&["route"]);
        if facts.route_name == "entity.taxonomy_term.canonical"
            && let Some((tid, ancestors)) = &facts.term
        {
            built = Some(term_based(tid, ancestors, env));
        }
    }
    if built.is_none() && facts.help {
        applies.add_contexts(&["route"]);
        if facts.route_name == "help.help_topic" {
            built = Some(help_based(env));
        }
    }
    if built.is_none() && facts.comment {
        applies.add_contexts(&["route"]);
        if facts.route_name == "comment.reply"
            && let Some(reply) = &facts.comment_reply
        {
            built = Some(comment_based(reply, env));
        }
    }
    let mut breadcrumb = match built {
        Some(b) => b,
        None => path_based(
            path_info,
            front,
            is_front,
            &env.route_url("<front>", &[]),
            env,
        )?,
    };
    breadcrumb.add_contexts(&applies.contexts);
    // LayoutBuilderHooks::systemBreadcrumbAlter(): no "Manage display" link
    // on the defaults layout.
    if let Some(entity_type) = &facts.layout_builder_defaults {
        let display = format!("entity.entity_view_display.{entity_type}.default");
        breadcrumb.links.retain(|l| l.route_name != display);
    }
    // MenuUiHooks::systemBreadcrumbAlter(): the menu of the edited link.
    if facts.route_name == "menu_ui.link_edit"
        && let Some((menu, label)) = &facts.menu_link_menu
    {
        breadcrumb.links.push(Crumb {
            text: label.clone(),
            url: env.route_url("entity.menu.edit_form", &[("menu", menu)]),
            route_name: "entity.menu.edit_form".into(),
            markup: false,
        });
    }
    Ok(breadcrumb)
}

fn home(env: &dyn BreadcrumbEnv) -> Crumb {
    Crumb {
        text: rupal_string_translation::translate("Home", "").into_owned(),
        url: env.route_url("<front>", &[]),
        route_name: "<front>".into(),
        markup: false,
    }
}

/// `TermBreadcrumbBuilder::build()`.
fn term_based(tid: &str, ancestors: &[(String, String)], env: &dyn BreadcrumbEnv) -> Breadcrumb {
    let mut b = Breadcrumb::default();
    b.links.push(home(env));
    b.add_tags(&[format!("taxonomy_term:{tid}")]);
    for (id, name) in ancestors.iter().rev() {
        b.add_tags(&[format!("taxonomy_term:{id}")]);
        b.links.push(Crumb {
            text: name.clone(),
            url: env.route_url("entity.taxonomy_term.canonical", &[("taxonomy_term", id)]),
            route_name: "entity.taxonomy_term.canonical".into(),
            markup: false,
        });
    }
    b.add_contexts(&["route"]);
    b
}

/// `CommentBreadcrumbBuilder::build()`: Home, the commented entity and the
/// parent comment.
fn comment_based(reply: &CommentReplyFacts, env: &dyn BreadcrumbEnv) -> Breadcrumb {
    let mut b = Breadcrumb::default();
    b.links.push(home(env));
    let route = format!("entity.{}.canonical", reply.entity_type);
    b.links.push(Crumb {
        text: reply.entity_label.clone(),
        url: env.route_url(&route, &[(&reply.entity_type, &reply.entity_id)]),
        route_name: route.clone(),
        markup: false,
    });
    b.add_tags(&[format!("{}:{}", reply.entity_type, reply.entity_id)]);
    if let Some((cid, subject)) = &reply.parent {
        b.add_tags(&[format!("comment:{cid}")]);
        b.links.push(Crumb {
            text: subject.clone(),
            url: env.route_url("entity.comment.canonical", &[("comment", cid)]),
            route_name: "entity.comment.canonical".into(),
            markup: false,
        });
    }
    b
}

/// `HelpBreadcrumbBuilder::build()`.
fn help_based(env: &dyn BreadcrumbEnv) -> Breadcrumb {
    let mut b = Breadcrumb::default();
    b.add_contexts(&["url.path.parent"]);
    b.links.push(home(env));
    for (text, route) in [("Administration", "system.admin"), ("Help", "help.main")] {
        b.links.push(Crumb {
            text: text.into(),
            url: env.route_url(route, &[]),
            route_name: route.into(),
            markup: false,
        });
    }
    b
}

/// `PathBasedBreadcrumbBuilder::build()` for the current path info.
/// `front` is `system.site:page.front`, `is_front` is
/// `PathMatcher::isFrontPage()`, `home_url` the URL of `<front>`.
///
/// # Errors
///
/// From the environment.
pub fn path_based(
    path_info: &str,
    front: &str,
    is_front: bool,
    home_url: &str,
    env: &dyn BreadcrumbEnv,
) -> Result<Breadcrumb, MenuError> {
    let mut breadcrumb = Breadcrumb::default();
    breadcrumb.add_contexts(&["url.path.parent", "url.path.is_front"]);
    if is_front {
        return Ok(breadcrumb);
    }
    let path = path_info.trim_matches('/');
    let mut elements: Vec<&str> = path.split('/').collect();
    let mut links = Vec::new();
    while elements.len() > 1 {
        elements.pop();
        let candidate = format!("/{}", elements.join("/"));
        if candidate == front || candidate == "/user" {
            continue;
        }
        let Some(matched) = env.match_path(&candidate) else {
            continue;
        };
        let allowed = env.access(&matched)?;
        breadcrumb.add_contexts(&env.access_contexts(&matched));
        if !allowed {
            continue;
        }
        // `if (isset($title))`: a route without a title gives no link.
        if let Some(text) = env.title_markup(&matched) {
            links.push(Crumb {
                text,
                url: matched.url,
                route_name: matched.route_name,
                markup: true,
            });
        } else if let Some(text) = env.title(&matched)? {
            links.push(Crumb {
                text,
                url: matched.url,
                route_name: matched.route_name,
                markup: false,
            });
        }
    }
    links.push(Crumb {
        text: rupal_string_translation::translate("Home", "").into_owned(),
        url: home_url.to_owned(),
        route_name: "<front>".into(),
        markup: false,
    });
    links.reverse();
    breadcrumb.links = links;
    Ok(breadcrumb)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `/admin/structure/types/manage/article` style site: every parent
    /// path matches, `/admin/structure/untitled` has no title.
    struct Site;

    impl BreadcrumbEnv for Site {
        fn match_path(&self, path: &str) -> Option<MatchedPath> {
            Some(MatchedPath {
                route_name: format!("route{}", path.replace('/', ".")),
                url: path.to_owned(),
            })
        }
        fn access(&self, matched: &MatchedPath) -> Result<bool, MenuError> {
            Ok(matched.url != "/admin/denied")
        }
        fn access_contexts(&self, _matched: &MatchedPath) -> Vec<String> {
            vec!["user.permissions".into()]
        }
        fn title(&self, matched: &MatchedPath) -> Result<Option<String>, MenuError> {
            Ok(match matched.url.as_str() {
                "/admin/untitled" => None,
                u => Some(u.rsplit('/').next().unwrap_or_default().to_uppercase()),
            })
        }
        fn route_url(&self, route: &str, parameters: &[(&str, &str)]) -> String {
            match (route, parameters) {
                ("<front>", _) => "/".into(),
                ("entity.taxonomy_term.canonical", [(_, id)]) => format!("/taxonomy/term/{id}"),
                ("entity.node.canonical", [(_, id)]) => format!("/node/{id}"),
                ("entity.comment.canonical", [(_, id)]) => format!("/comment/{id}"),
                ("system.admin", _) => "/admin".into(),
                ("help.main", _) => "/admin/help".into(),
                ("entity.menu.edit_form", [(_, m)]) => format!("/admin/structure/menu/manage/{m}"),
                _ => String::new(),
            }
        }
    }

    fn texts(b: &Breadcrumb) -> Vec<&str> {
        b.links.iter().map(|l| l.text.as_str()).collect()
    }

    #[test]
    fn path_based_skips_untitled_and_denied_parents() {
        let b = path_based("/admin/untitled/x", "/node", false, "/", &Site).unwrap();
        assert_eq!(texts(&b), ["Home", "ADMIN"]);
        let b = path_based("/admin/denied/x", "/node", false, "/", &Site).unwrap();
        assert_eq!(texts(&b), ["Home", "ADMIN"]);
        assert_eq!(
            b.contexts,
            ["url.path.is_front", "url.path.parent", "user.permissions"]
        );
    }

    #[test]
    fn a_404_path_has_home_only_and_the_front_page_nothing() {
        // `/does-not-exist`: no parent path; the cacheability of PHP's block.
        let b = build(
            &BuilderFacts {
                route_name: "system.404".into(),
                taxonomy: true,
                help: true,
                ..BuilderFacts::default()
            },
            "/does-not-exist",
            "/node",
            false,
            &Site,
        )
        .unwrap();
        assert_eq!(texts(&b), ["Home"]);
        assert_eq!(
            b.contexts,
            ["route", "url.path.is_front", "url.path.parent"]
        );
        let b = path_based("/node", "/node", true, "/", &Site).unwrap();
        assert!(b.is_empty());
    }

    #[test]
    fn term_pages_list_the_ancestors_root_first() {
        let facts = BuilderFacts {
            route_name: "entity.taxonomy_term.canonical".into(),
            taxonomy: true,
            help: true,
            term: Some((
                "3".into(),
                vec![("2".into(), "Parent".into()), ("1".into(), "Root".into())],
            )),
            ..BuilderFacts::default()
        };
        let b = build(&facts, "/taxonomy/term/3", "/node", false, &Site).unwrap();
        assert_eq!(texts(&b), ["Home", "Root", "Parent"]);
        assert_eq!(b.links[1].url, "/taxonomy/term/1");
        assert_eq!(
            b.tags,
            ["taxonomy_term:3", "taxonomy_term:1", "taxonomy_term:2"]
        );
        assert_eq!(b.contexts, ["route"]);
    }

    #[test]
    fn comment_reply_pages_link_the_node_and_the_parent_comment() {
        let mut facts = BuilderFacts {
            route_name: "comment.reply".into(),
            taxonomy: true,
            help: true,
            comment: true,
            comment_reply: Some(CommentReplyFacts {
                entity_type: "node".into(),
                entity_id: "12".into(),
                entity_label: "An article".into(),
                parent: Some(("3".into(), "A question".into())),
            }),
            ..BuilderFacts::default()
        };
        let path = "/comment/reply/node/12/comment/3";
        let b = build(&facts, path, "/node", false, &Site).unwrap();
        assert_eq!(texts(&b), ["Home", "An article", "A question"]);
        assert_eq!(b.links[1].url, "/node/12");
        assert_eq!(b.links[2].url, "/comment/3");
        assert_eq!(b.tags, ["node:12", "comment:3"]);
        assert_eq!(b.contexts, ["route"]);
        // Without a parent comment (a new comment on its own page).
        if let Some(r) = facts.comment_reply.as_mut() {
            r.parent = None;
        }
        let b = build(
            &facts,
            "/comment/reply/node/12/comment",
            "/node",
            false,
            &Site,
        )
        .unwrap();
        assert_eq!(texts(&b), ["Home", "An article"]);
    }

    #[test]
    fn help_topics_and_the_alters() {
        let b = build(
            &BuilderFacts {
                route_name: "help.help_topic".into(),
                help: true,
                ..BuilderFacts::default()
            },
            "/admin/help/topic/x",
            "/node",
            false,
            &Site,
        )
        .unwrap();
        assert_eq!(texts(&b), ["Home", "Administration", "Help"]);
        assert_eq!(b.contexts, ["route", "url.path.parent"]);
        let b = build(
            &BuilderFacts {
                route_name: "menu_ui.link_edit".into(),
                menu_link_menu: Some(("main".into(), "Main navigation".into())),
                ..BuilderFacts::default()
            },
            "/admin/structure/menu/item/x/edit",
            "/node",
            false,
            &Site,
        )
        .unwrap();
        assert_eq!(b.links.last().unwrap().text, "Main navigation");
        assert_eq!(
            b.links.last().unwrap().url,
            "/admin/structure/menu/manage/main"
        );
    }
}
