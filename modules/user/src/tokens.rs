//! `UserTokensHooks::tokens()` (`user`, `current-user`) and
//! `OneTimeAuthentication` (one-time login and cancel URLs, their tokens).

use rupal_token::date::{add_date_format_dependency, format};
use rupal_token::{
    CacheableMetadata, Replacements, TokenData, TokenDataItem, TokenEnvironment, TokenError,
    TokenOptions, TokenUser, TokenValue, TokensArgs, TokensHook,
};

/// `hook_tokens()` of the user module.
///
/// # Errors
///
/// [`TokenError::Url`] when a URL cannot be generated.
#[rupal_hook::hook(TokensHook)]
pub fn tokens(args: &mut TokensArgs<'_>) -> Result<Replacements, TokenError> {
    let mut r = Replacements::new();
    let env = args.service.env();
    if args.token_type == "user"
        && let Some(account) = args.data.user().cloned()
    {
        let not_assigned = || TokenValue::markup("not yet assigned");
        let uid = account.uid.to_string();
        for (name, original) in args.tokens {
            let value = match name.as_str() {
                "uid" => {
                    if account.uid == 0 {
                        not_assigned()
                    } else {
                        TokenValue::plain(&uid)
                    }
                }
                "uuid" => TokenValue::plain(&account.uuid),
                "display-name" => {
                    if account.is_anonymous() {
                        args.metadata.add_tags(&["config:user.settings".to_owned()]);
                    }
                    TokenValue::plain(account.display_name(env))
                }
                "name" | "account-name" => {
                    if account.is_anonymous() {
                        args.metadata.add_tags(&["config:user.settings".to_owned()]);
                    }
                    TokenValue::plain(&account.name)
                }
                "mail" => TokenValue::plain(account.mail.clone().unwrap_or_default()),
                "url" | "edit-url" => {
                    if account.uid == 0 {
                        not_assigned()
                    } else {
                        let route = if name == "url" {
                            "entity.user.canonical"
                        } else {
                            "entity.user.edit_form"
                        };
                        TokenValue::plain(env.url(route, &[("user", uid.clone())], true)?.url)
                    }
                }
                "last-login" => {
                    add_date_format_dependency(env, "medium", args.metadata);
                    if account.login == 0 {
                        TokenValue::markup("never")
                    } else {
                        TokenValue::plain(format(env, account.login, "medium", "", None))
                    }
                }
                "created" => {
                    add_date_format_dependency(env, "medium", args.metadata);
                    if account.created == 0 {
                        TokenValue::markup("not yet created")
                    } else {
                        TokenValue::plain(format(env, account.created, "medium", "", None))
                    }
                }
                _ => continue,
            };
            r.set(original, value);
        }
        for (prefix, ts) in [("last-login", account.login), ("created", account.created)] {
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
    }
    if args.token_type == "current-user" {
        args.metadata.add_contexts(&["user".to_owned()]);
        let mut data = TokenData::new();
        if let Some(account) = env.current_user() {
            data = data.with("user", TokenDataItem::User(account));
        }
        r.add_missing(args.service.generate(
            "user",
            args.tokens,
            &data,
            args.options,
            args.metadata,
        )?);
    }
    Ok(r)
}

/// `OneTimeAuthentication::generateHmac()` (`user_pass_rehash()`).
pub fn generate_hmac(account: &TokenUser, timestamp: i64, hash_salt: &str) -> String {
    let data = format!(
        "{timestamp}:{}:{}:{}",
        account.login,
        account.uid,
        account.mail.as_deref().unwrap_or_default()
    );
    let key = format!("{hash_salt}{}", account.pass.as_deref().unwrap_or_default());
    rupal_component::crypt::hmac_base64(data.as_bytes(), key.as_bytes())
}

/// `OneTimeAuthentication::verifyHmac()`.
pub fn verify_hmac(
    account: &TokenUser,
    timestamp: i64,
    hmac: &str,
    timeout: i64,
    now: i64,
    hash_salt: &str,
) -> bool {
    let timeout_valid = timeout == 0 || now - timestamp < timeout;
    timestamp >= account.login
        && timestamp <= now
        && timeout_valid
        && constant_time_eq(
            hmac.as_bytes(),
            generate_hmac(account, timestamp, hash_salt).as_bytes(),
        )
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// `OneTimeAuthentication::generateOneTimeLoginUrl()` (`user.reset`, or
/// `user.reset.login` when `immediate`) with the current time.
///
/// # Errors
///
/// [`TokenError::Url`].
pub fn one_time_login_url(
    env: &dyn TokenEnvironment,
    account: &TokenUser,
    immediate: bool,
) -> Result<rupal_routing::GeneratedUrl, TokenError> {
    let timestamp = env.request_time();
    let route = if immediate {
        "user.reset.login"
    } else {
        "user.reset"
    };
    env.url(
        route,
        &[
            ("uid", account.uid.to_string()),
            ("timestamp", timestamp.to_string()),
            ("hash", generate_hmac(account, timestamp, env.hash_salt())),
        ],
        true,
    )
}

/// `OneTimeAuthentication::generateCancelConfirmUrl()`.
///
/// # Errors
///
/// [`TokenError::Url`].
pub fn cancel_confirm_url(
    env: &dyn TokenEnvironment,
    account: &TokenUser,
) -> Result<rupal_routing::GeneratedUrl, TokenError> {
    let timestamp = env.request_time();
    env.url(
        "user.cancel_confirm",
        &[
            ("user", account.uid.to_string()),
            ("timestamp", timestamp.to_string()),
            (
                "hashed_pass",
                generate_hmac(account, timestamp, env.hash_salt()),
            ),
        ],
        true,
    )
}

/// `OneTimeAuthentication::tokens()`: the `$options['callback']` of user
/// mails (`[user:one-time-login-url]`, `[user:cancel-url]`).
pub fn one_time_tokens(
    env: &dyn TokenEnvironment,
    replacements: &mut Replacements,
    data: &TokenData,
    metadata: &mut CacheableMetadata,
) {
    let Some(account) = data.user() else { return };
    if let Ok(url) = one_time_login_url(env, account, false) {
        metadata.add_contexts(&url.cache_contexts);
        replacements.set("[user:one-time-login-url]", TokenValue::plain(url.url));
    }
    if let Ok(url) = cancel_confirm_url(env, account) {
        metadata.add_contexts(&url.cache_contexts);
        replacements.set("[user:cancel-url]", TokenValue::plain(url.url));
    }
}

/// Token options for user mails (`UserHooks::mail()`): `langcode`,
/// `clear`, and the one-time token callback is applied by the caller.
pub fn mail_token_options(langcode: Option<&str>) -> TokenOptions<'_> {
    TokenOptions {
        langcode,
        clear: true,
        callback: None,
    }
}
