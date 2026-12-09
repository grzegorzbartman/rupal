//! The HTML of `renderRoot()` of the processed user forms under default_admin
//! equals PHP's (`tests/fixtures/forms.json`, build ID masked).
//!
//! The theme registry is the one rupal-theme builds from its fixture
//! (`rupal-theme/tests/fixtures/registry.json`); templates are the copies in
//! `tests/fixtures/drupal/`.
// The legacy Drupal-theme path: Twig templates of the Drupal source.
#![cfg(feature = "drupal-themes")]
#![allow(clippy::unwrap_used, clippy::panic, clippy::expect_used)]

mod common;
#[path = "../../rupal-theme/tests/common/mod.rs"]
#[allow(dead_code, clippy::all)]
mod theme_common;

use rupal_cache::{CacheContextsManager, FixedCacheContext};
use rupal_form::{BuildResult, FormBuilder, FormContext, FormInterface, FormRequest};
use rupal_render::{CallbackRegistry, Element, RenderString, Renderer};
use rupal_theme::{ActiveTheme, PreprocessRegistry, Registry, TwigThemeManager};
use std::collections::HashMap;
use std::sync::Arc;

fn theme_manager() -> Arc<TwigThemeManager> {
    let path = common::fixtures().join("../../../rupal-theme/tests/fixtures/registry.json");
    let data: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let registry = Registry::build(&theme_common::registry_input(&data, "default_admin"));
    let mut extension_paths = HashMap::new();
    for m in data["modules"].as_array().unwrap() {
        extension_paths.insert(
            m["module"].as_str().unwrap().to_owned(),
            m["path"].as_str().unwrap().to_owned(),
        );
    }
    extension_paths.insert("default_admin".into(), "core/themes/default_admin".into());
    let module_list = data["module_list"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m.as_str().unwrap().to_owned())
        .collect();
    let active = ActiveTheme {
        name: "default_admin".into(),
        path: "core/themes/default_admin".into(),
        regions: Vec::new(),
    };
    let mut preprocess = PreprocessRegistry::with_core();
    rupal_form::theme::register_preprocess(&mut preprocess);
    Arc::new(
        TwigThemeManager::new(active, registry, extension_paths, module_list)
            .with_drupal_templates(common::fixtures().join("drupal"))
            .with_preprocess(preprocess),
    )
}

fn contexts() -> CacheContextsManager {
    let mut m = CacheContextsManager::new();
    for id in [
        "user",
        "user.roles",
        "user.permissions",
        "url",
        "url.path",
        "url.query_args",
        "theme",
        "route",
        "url.site",
        "session",
    ] {
        m.register(id, Arc::new(FixedCacheContext::new("x")));
    }
    m.register("languages", Arc::new(FixedCacheContext::new("en")));
    m
}

async fn render(form_obj: &dyn FormInterface, path: &str, theme: &Arc<TwigThemeManager>) -> String {
    let mut ctx = FormContext::new(FormRequest {
        request_uri: "/".into(),
        ..FormRequest::default()
    });
    let mut info = (*ctx.element_info).clone();
    rupal_form::element_info::default_admin_alter(&mut info);
    ctx.element_info = Arc::new(info.clone());
    let _ = path;
    let mut builder = FormBuilder::new(ctx);
    let action = builder.build_form_action();
    let BuildResult::Form(form) = builder.get_form(form_obj, Vec::new()).await.unwrap() else {
        panic!()
    };
    let mut callbacks = CallbackRegistry::with_core();
    rupal_form::elements::register_pre_render(&mut callbacks, &info);
    callbacks.pre_render(
        rupal_form::element_info::DEFAULT_ADMIN_CONTAINER,
        |el, _| Ok(el),
    );
    callbacks.lazy_builder_sync(rupal_form::builder::RENDER_FORM_ACTION, move |_| {
        let mut el = Element::new();
        el.markup = Some(RenderString::markup(action.clone()));
        Ok(el)
    });
    theme.register_link_callbacks(&mut callbacks);
    let renderer = Renderer::builder()
        .element_info(info)
        .callbacks(callbacks)
        .contexts(Arc::new(contexts()))
        .theme(theme.clone())
        .build();
    theme.reset_seen_ids();
    let mut el = Element::from_php(&form).unwrap();
    renderer.render_root(&mut el).await.unwrap()
}

#[tokio::test]
async fn user_forms_html_matches_php() {
    let fixture = common::load("forms.json");
    let theme = theme_manager();
    let conn = Arc::new(
        rupal_database::Connection::connect("sqlite::memory:", Default::default())
            .await
            .unwrap(),
    );
    let time: Arc<dyn rupal_kernel::TimeInterface> = Arc::new(rupal_kernel::ManualTime::new(0));
    let auth = rupal_session::UserAuthentication::new(
        conn.clone(),
        Arc::new(rupal_password::PhpPassword::default()),
    );
    let flood = rupal_keyvalue::DatabaseFlood::new(conn.clone(), time);
    let login = rupal_form::user::UserLoginForm {
        auth: auth.clone(),
        flood: flood.clone(),
        flood_config: Default::default(),
        session: None,
        logger: None,
    };
    let pass = rupal_form::user::UserPasswordForm {
        conn,
        auth,
        flood,
        flood_config: Default::default(),
        current_user_mail: None,
        mailer: None,
    };
    let mut failures = Vec::new();
    let mut passed = 0;
    for (name, form_obj) in [
        ("user_login_form_anonymous", &login as &dyn FormInterface),
        ("user_pass_anonymous", &pass),
    ] {
        let c = fixture["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == name)
            .unwrap();
        let php = common::mask(c["html"].as_str().unwrap());
        let rust = common::mask(&render(form_obj, c["path"].as_str().unwrap(), &theme).await);
        match common::first_diff(&php, &rust) {
            None => passed += 1,
            Some(d) => failures.push(format!("{name}: {d}\nphp:\n{php}\nrust:\n{rust}")),
        }
    }
    println!(
        "user form HTML: {passed}/2 identical; preprocess without a port: {:?}",
        theme.missing_preprocess()
    );
    for f in &failures {
        println!("{f}");
    }
    assert!(theme.missing_preprocess().is_empty());
    assert_eq!(passed, 2);
}
