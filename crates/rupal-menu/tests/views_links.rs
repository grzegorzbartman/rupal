//! `ViewsMenuLink` deriver (`views_view:*` links): the links of demo_umami's
//! views as PHP's `menu_tree` has them (`views_view:views.recipes.page_1`,
//! route `view.recipes.page_1`, menu `main`, weight 30).

#![allow(clippy::unwrap_used)]

use rupal_menu::links::views_menu_links;
use rupal_php_compat::{PhpArray, Value};

fn umami_view(name: &str) -> Option<PhpArray> {
    let root = rupal_test_support::drupal_root_with("core/profiles/demo_umami")?;
    let path = root.join(format!(
        "core/profiles/demo_umami/config/install/views.view.{name}.yml"
    ));
    let raw = std::fs::read(path).unwrap();
    match rupal_yaml::decode(&raw).ok()? {
        Value::Array(a) => Some(a),
        _ => None,
    }
}

#[test]
fn umami_page_displays_with_normal_menu_links_are_derived() {
    let (Some(recipes), Some(articles)) = (umami_view("recipes"), umami_view("featured_articles"))
    else {
        return;
    };
    let links = views_menu_links(&[recipes.clone(), articles], &PhpArray::new());
    let ids: Vec<&str> = links.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(
        ids,
        ["views.recipes.page_1", "views.featured_articles.page_1"]
    );
    let recipe = &links[0];
    assert_eq!(recipe.route_name, "view.recipes.page_1");
    assert_eq!(recipe.menu_name, "main");
    assert_eq!(recipe.weight, 30);
    assert!(recipe.enabled);
    assert!(!recipe.expanded);

    // `views.view_route_names` overrides the route name.
    let mut names = PhpArray::new();
    names.insert("recipes.page_1", Value::str("view.recipes.other"));
    let links = views_menu_links(std::slice::from_ref(&recipes), &names);
    assert_eq!(links[0].route_name, "view.recipes.other");

    // A disabled view has no links.
    let mut disabled = recipes;
    disabled.insert("status", Value::Bool(false));
    assert!(views_menu_links(&[disabled], &PhpArray::new()).is_empty());
}
