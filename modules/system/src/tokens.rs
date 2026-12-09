//! `SystemTokensHooks::tokens()`: the `site` and `date` tokens.

use rupal_token::date::{add_date_format_dependency, format, format_time_diff_since};
use rupal_token::{MaxAge, Replacements, TokenError, TokenValue, TokensArgs, TokensHook};

/// `hook_tokens()` of the system module.
///
/// # Errors
///
/// [`TokenError::Url`] when a URL cannot be generated.
#[rupal_hook::hook(TokensHook)]
pub fn tokens(args: &mut TokensArgs<'_>) -> Result<Replacements, TokenError> {
    let mut r = Replacements::new();
    let env = args.service.env();
    match args.token_type {
        "site" => {
            for (name, original) in args.tokens {
                let site_dep = |m: &mut rupal_token::CacheableMetadata| {
                    m.add_tags(&["config:system.site".to_owned()]);
                };
                match name.as_str() {
                    "name" => {
                        site_dep(args.metadata);
                        let v = env
                            .config_string("system.site", &["name"])
                            .unwrap_or_default();
                        r.set(original, TokenValue::plain(v));
                    }
                    "slogan" => {
                        site_dep(args.metadata);
                        // renderInIsolation(['#markup' => $slogan]): Xss::filterAdmin().
                        let v = env
                            .config_string("system.site", &["slogan"])
                            .unwrap_or_default();
                        let filtered = rupal_component::xss::filter_admin(
                            &v,
                            &rupal_routing::default_filter_protocols(),
                        );
                        r.set(original, TokenValue::markup(filtered));
                    }
                    "mail" => {
                        site_dep(args.metadata);
                        let v = env
                            .config_string("system.site", &["mail"])
                            .unwrap_or_default();
                        r.set(original, TokenValue::plain(v));
                    }
                    "base-url" => {
                        args.metadata.add_contexts(&["url.site".to_owned()]);
                        r.set(original, TokenValue::plain(env.complete_base_url()));
                    }
                    "base-path" => {
                        args.metadata.add_contexts(&["url.site".to_owned()]);
                        r.set(original, TokenValue::plain(env.base_path()));
                    }
                    "url" | "url-brief" | "login-url" => {
                        let route = if name == "login-url" {
                            "user.page"
                        } else {
                            "<front>"
                        };
                        let url = env.url(route, &[], true)?;
                        args.metadata.add_contexts(&url.cache_contexts);
                        let mut v = url.url;
                        if name == "url-brief" {
                            v = url_brief(&v);
                        }
                        r.set(original, TokenValue::plain(v));
                    }
                    _ => {}
                }
            }
        }
        "date" => {
            let date = match args.data.date() {
                Some(d) if d != 0 => d,
                _ => {
                    args.metadata.max_age = MaxAge::UNCACHEABLE;
                    env.request_time()
                }
            };
            for (name, original) in args.tokens {
                match name.as_str() {
                    "short" | "medium" | "long" => {
                        add_date_format_dependency(env, name, args.metadata);
                        r.set(
                            original,
                            TokenValue::plain(format(env, date, name, "", None)),
                        );
                    }
                    "since" => {
                        r.set(original, format_time_diff_since(env, date));
                        args.metadata.max_age = MaxAge::UNCACHEABLE;
                    }
                    "raw" => r.set(original, TokenValue::plain(date.to_string())),
                    _ => {}
                }
            }
            for (name, original) in args.service.find_with_prefix(args.tokens, "custom") {
                r.set(
                    &original,
                    TokenValue::plain(format(env, date, "custom", &name, None)),
                );
            }
        }
        _ => {}
    }
    Ok(r)
}

/// `preg_replace(['!^https?://!', '!/$!'], '', $url)`.
fn url_brief(url: &str) -> String {
    let s = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    s.strip_suffix('/').unwrap_or(s).to_owned()
}
