//! The user module forms `user_login_form` (`UserLoginForm`) and `user_pass`
//! (`UserPasswordForm`), the user name validator (`UserNameConstraintValidator`)
//! and the email validator used by the email element.

use crate::builder::{FormContext, FormInterface};
use crate::php::{self, set, t, to_str};
use crate::state::{FormResponse, FormState};
use crate::{FormError, Result};
use async_trait::async_trait;
use rupal_database::{Connection, Driver, args, escape_like};
use rupal_keyvalue::DatabaseFlood;
use rupal_php_compat::{PhpArray, Value};
use rupal_session::{FloodConfig, Session, SessionManager, UserAccount, UserAuthentication};
use std::sync::Arc;

/// `UserInterface::USERNAME_MAX_LENGTH`.
pub const USERNAME_MAX_LENGTH: i64 = 60;
/// `Email::EMAIL_MAX_LENGTH`.
pub const EMAIL_MAX_LENGTH: i64 = 254;

fn db(e: rupal_database::Error) -> FormError {
    FormError::Database(e.to_string())
}

/// The session of the request (for `user_login_finalize()`).
#[derive(Clone)]
pub struct LoginSession {
    /// `session_manager`.
    pub manager: Arc<SessionManager>,
    /// `session`.
    pub session: Arc<Session>,
}

impl std::fmt::Debug for LoginSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LoginSession")
    }
}

/// `UserLoginForm`.
#[derive(Debug, Clone)]
pub struct UserLoginForm {
    /// `user.auth`.
    pub auth: UserAuthentication,
    /// `user.flood_control` (database flood).
    pub flood: DatabaseFlood,
    /// `user.flood` config.
    pub flood_config: FloodConfig,
    /// The session to log in (`None`: no login, only form state).
    pub session: Option<LoginSession>,
    /// `logger.channel.user` (`None`: no log entries): the failed login
    /// notices of `validateFinal()` and `UserFloodSubscriber`'s.
    pub logger: Option<Arc<dyn LoginLogger>>,
}

/// The `user` log channel of the login form (`notice()` entries as the
/// anonymous user of the request).
#[async_trait]
pub trait LoginLogger: Send + Sync + std::fmt::Debug {
    /// `$this->logger('user')->notice($message, $variables)`.
    async fn notice(&self, message: &str, variables: &[(&str, String)]);
}

fn base_build(form: PhpArray) -> PhpArray {
    form
}

fn textfield(title: &str, maxlength: i64, attrs: &[(&str, &str)]) -> PhpArray {
    let mut f = PhpArray::new();
    f.insert("#type", Value::str("textfield"));
    f.insert("#title", t(title, &[]));
    f.insert("#size", Value::Int(60));
    f.insert("#maxlength", Value::Int(maxlength));
    f.insert("#required", Value::Bool(true));
    let mut a = PhpArray::new();
    for (k, v) in attrs {
        a.insert(*k, Value::str(v));
    }
    f.insert("#attributes", Value::Array(a));
    f
}

fn actions(label: &str) -> PhpArray {
    let mut submit = PhpArray::new();
    submit.insert("#type", Value::str("submit"));
    submit.insert("#value", t(label, &[]));
    let mut actions = PhpArray::new();
    actions.insert("#type", Value::str("actions"));
    actions.insert("submit", Value::Array(submit));
    actions
}

#[async_trait]
impl FormInterface for UserLoginForm {
    fn form_id(&self) -> String {
        "user_login_form".into()
    }

    async fn build_form(
        &self,
        form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> Result<PhpArray> {
        let mut form = base_build(form);
        set(
            &mut form,
            "name",
            Value::Array(textfield(
                "Username",
                USERNAME_MAX_LENGTH,
                &[
                    ("autocorrect", "none"),
                    ("autocapitalize", "none"),
                    ("spellcheck", "false"),
                    ("autofocus", "autofocus"),
                    ("autocomplete", "username"),
                ],
            )),
        );
        let mut pass = PhpArray::new();
        pass.insert("#type", Value::str("password"));
        pass.insert("#title", t("Password", &[]));
        pass.insert("#size", Value::Int(60));
        pass.insert("#required", Value::Bool(true));
        let mut a = PhpArray::new();
        a.insert("autocomplete", Value::str("current-password"));
        pass.insert("#attributes", Value::Array(a));
        set(&mut form, "pass", Value::Array(pass));
        set(&mut form, "actions", Value::Array(actions("Log in")));
        php::push(
            &mut form,
            "#validate",
            Value::str("::validateAuthentication"),
        );
        php::push(&mut form, "#validate", Value::str("::validateFinal"));
        // $this->renderer->addCacheableDependency($form, $config): system.site.
        let mut cache = PhpArray::new();
        cache.insert("contexts", Value::Array(PhpArray::new()));
        cache.insert("tags", php::list(&["config:system.site"]));
        cache.insert("max-age", Value::Int(-1));
        set(&mut form, "#cache", Value::Array(cache));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> Result<()> {
        let uid = state.get("uid").cloned().unwrap_or(Value::Null);
        if rupal_render::markup::php_empty(&uid) {
            return Ok(());
        }
        let uid_n: u64 = to_str(&uid).parse().unwrap_or(0);
        let Some(account) = self.auth.load(uid_n).await? else {
            return Ok(());
        };
        if !php::isset(&ctx.request.post, "destination") {
            let mut params = PhpArray::new();
            params.insert("user", Value::Int(i64::try_from(account.uid).unwrap_or(0)));
            state.set_redirect("entity.user.canonical", params);
        } else {
            // $this->getRequest()->query->set('destination', <posted>).
            state.destination = php::get(&ctx.request.post, "destination").map(to_str);
        }
        if let Some(s) = &self.session {
            rupal_session::auth::finalize_login(&s.manager, &s.session, &account).await;
        }
        Ok(())
    }

    async fn call_method(
        &self,
        method: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> Result<()> {
        match method {
            "validateAuthentication" => self.validate_authentication(state, ctx).await,
            "validateFinal" => self.validate_final(state, ctx).await,
            "validateForm" => Ok(()),
            "submitForm" => self.submit_form(form, state, ctx).await,
            other => Err(FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

impl UserLoginForm {
    /// `UserFloodControl::isAllowed()`: a blocked attempt dispatches
    /// `UserEvents::FLOOD_BLOCKED_IP`/`FLOOD_BLOCKED_USER`, logged by
    /// `UserFloodSubscriber` (`log_user_flood` is on by default).
    async fn flood_allowed(
        &self,
        name: &str,
        threshold: i64,
        window: i64,
        identifier: &str,
    ) -> Result<bool> {
        if self
            .flood
            .is_allowed(name, threshold, window, identifier)
            .await?
        {
            return Ok(true);
        }
        if let Some(log) = &self.logger {
            if name == "user.failed_login_ip" {
                log.notice(
                    "Flood control blocked login attempt from %ip",
                    &[("%ip", identifier.to_owned())],
                )
                .await;
            } else {
                // UserFloodEvent: a numeric identifier is the uid, `uid-ip`
                // carries both.
                match identifier.split_once('-') {
                    Some((uid, ip)) if !identifier.parse::<f64>().is_ok_and(f64::is_finite) => {
                        let ip = ip.split('-').next().unwrap_or(ip);
                        if ip.is_empty() || ip == "0" {
                            log.notice(
                                "Flood control blocked login attempt for uid %uid",
                                &[("%uid", uid.to_owned())],
                            )
                            .await;
                        } else {
                            log.notice(
                                "Flood control blocked login attempt for uid %uid from %ip",
                                &[("%uid", uid.to_owned()), ("%ip", ip.to_owned())],
                            )
                            .await;
                        }
                    }
                    _ => {
                        log.notice(
                            "Flood control blocked login attempt for uid %uid",
                            &[("%uid", identifier.to_owned())],
                        )
                        .await;
                    }
                }
            }
        }
        Ok(false)
    }

    /// `validateAuthentication()`.
    async fn validate_authentication(
        &self,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> Result<()> {
        let c = self.flood_config;
        let password = state
            .get_value("pass")
            .map(to_str)
            .unwrap_or_default()
            .trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
            .to_owned();
        if state.is_value_empty("name") || password.is_empty() {
            return Ok(());
        }
        let ip = ctx.request.client_ip.clone();
        if !self
            .flood_allowed("user.failed_login_ip", c.ip_limit, c.ip_window, &ip)
            .await?
        {
            state.set("flood_control_triggered", Value::str("ip"));
            return Ok(());
        }
        let name = state.get_value("name").map(to_str).unwrap_or_default();
        let account = self.auth.lookup_account(&name).await?;
        match account {
            Some(a) if !a.status => {
                state.set_error_by_name(
                    "name",
                    t(
                        "The username %name has not been activated or is blocked.",
                        &[("%name", Value::str(&name))],
                    ),
                )?;
            }
            Some(a) => {
                let id = if c.uid_only {
                    a.uid.to_string()
                } else {
                    format!("{}-{ip}", a.uid)
                };
                state.set("flood_control_user_identifier", Value::str(&id));
                if !self
                    .flood_allowed("user.failed_login_user", 1, c.user_window, &id)
                    .await?
                {
                    if !self
                        .flood_allowed("user.failed_login_user", c.user_limit, c.user_window, &id)
                        .await?
                    {
                        state.set("flood_control_triggered", Value::str("user"));
                        return Ok(());
                    }
                } else {
                    state.set("flood_control_skip_clear", Value::str("user"));
                }
                let ok = self
                    .auth
                    .authenticate_account(&a, password.as_bytes())
                    .await?;
                state.set(
                    "uid",
                    if ok {
                        Value::str(&a.uid.to_string())
                    } else {
                        Value::Bool(false)
                    },
                );
            }
            None => {}
        }
        Ok(())
    }

    /// `validateFinal()`.
    async fn validate_final(&self, state: &mut FormState, ctx: &FormContext) -> Result<()> {
        let c = self.flood_config;
        let ip = ctx.request.client_ip.clone();
        let uid = state.get("uid").cloned().unwrap_or(Value::Null);
        let identifier = state
            .get("flood_control_user_identifier")
            .map(to_str)
            .filter(|s| !s.is_empty() && s != "0");
        if rupal_render::markup::php_empty(&uid) {
            self.flood
                .register("user.failed_login_ip", c.ip_window, &ip)
                .await?;
            if let Some(id) = &identifier {
                self.flood
                    .register("user.failed_login_user", c.user_window, id)
                    .await?;
            }
            match state.get("flood_control_triggered").map(to_str).as_deref() {
                Some(trigger) if !trigger.is_empty() => {
                    let url = "/user/password";
                    let message = if trigger == "user" {
                        let tpl = if c.user_limit == 1 {
                            "There has been more than @count failed login attempt for this account. It is temporarily blocked. Try again later or <a href=\":url\">request a new password</a>."
                        } else {
                            "There have been more than @count failed login attempts for this account. It is temporarily blocked. Try again later or <a href=\":url\">request a new password</a>."
                        };
                        php::format(
                            tpl,
                            &[
                                ("@count", Value::Int(c.user_limit)),
                                (":url", Value::str(url)),
                            ],
                        )
                    } else {
                        php::format(
                            "Too many failed login attempts from your IP address. This IP address is temporarily blocked. Try again later or <a href=\":url\">request a new password</a>.",
                            &[(":url", Value::str(url))],
                        )
                    };
                    // renderBarePage(): the maintenance page is not ported; the body is the message.
                    state.response = Some(FormResponse {
                        status: 403,
                        content: message,
                        location: None,
                        ..Default::default()
                    });
                }
                _ => {
                    state.set_error_by_name(
                        "name",
                        t(
                            "Unrecognized username or password. <a href=\":password\">Forgot your password?</a>",
                            &[(":password", Value::str("/user/password"))],
                        ),
                    )?;
                    if let Some(log) = &self.logger {
                        // loadByProperties(['name' => ...]): a known name logs
                        // the name, an unknown one only the IP address.
                        let name = state.get_value("name").map(to_str).unwrap_or_default();
                        if self.auth.lookup_account(&name).await?.is_some() {
                            log.notice("Login attempt failed for %user.", &[("%user", name)])
                                .await;
                        } else {
                            log.notice("Login attempt failed from %ip.", &[("%ip", ip.clone())])
                                .await;
                        }
                    }
                }
            }
        } else if state
            .get("flood_control_skip_clear")
            .is_none_or(rupal_render::markup::php_empty)
            && let Some(id) = &identifier
        {
            self.flood.clear("user.failed_login_user", id).await?;
        }
        Ok(())
    }
}

/// `user.notification_handler` `sendPasswordReset()` for `user_pass`
/// (the user module implements it with rupal-mail and rupal-token).
#[async_trait]
pub trait PasswordResetMailer: Send + Sync + std::fmt::Debug {
    /// Sends the `password_reset` mail to the account; `true` when sent
    /// (the implementation logs "Password reset instructions mailed").
    async fn send_password_reset(&self, uid: u64) -> bool;

    /// The form was submitted with an unknown or inactive account (PHP logs
    /// it); the default does nothing.
    async fn unknown_account(&self, _name: &str) {}
}

/// `UserPasswordForm`.
#[derive(Debug, Clone)]
pub struct UserPasswordForm {
    /// The database (users).
    pub conn: Arc<Connection>,
    /// `user.auth` (loads users).
    pub auth: UserAuthentication,
    /// `flood`.
    pub flood: DatabaseFlood,
    /// `user.flood` config.
    pub flood_config: FloodConfig,
    /// The current user's email (authenticated users), `None` for anonymous.
    pub current_user_mail: Option<String>,
    /// `user.notification_handler` (`None`: no mail is sent).
    pub mailer: Option<Arc<dyn PasswordResetMailer>>,
}

#[async_trait]
impl FormInterface for UserPasswordForm {
    fn form_id(&self) -> String {
        "user_pass".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        ctx: &FormContext,
    ) -> Result<PhpArray> {
        let max = USERNAME_MAX_LENGTH.max(EMAIL_MAX_LENGTH);
        let mut name = textfield(
            "Username or email address",
            max,
            &[
                ("autocorrect", "off"),
                ("autocapitalize", "off"),
                ("spellcheck", "false"),
                ("autofocus", "autofocus"),
                ("autocomplete", "username"),
            ],
        );
        let mut mail = PhpArray::new();
        mail.insert("#prefix", Value::str("<p>"));
        if let Some(email) = &self.current_user_mail {
            name.insert("#type", Value::str("value"));
            name.insert("#value", Value::str(email));
            mail.insert(
                "#markup",
                t(
                    "Password reset instructions will be mailed to %email. You must log out to use the password reset link in the email.",
                    &[("%email", Value::str(email))],
                ),
            );
        } else {
            mail.insert(
                "#markup",
                t(
                    "Password reset instructions will be sent to your registered email address.",
                    &[],
                ),
            );
            name.insert(
                "#default_value",
                php::get(&ctx.request.query, "name")
                    .cloned()
                    .unwrap_or(Value::Null),
            );
        }
        mail.insert("#suffix", Value::str("</p>"));
        set(&mut form, "name", Value::Array(name));
        set(&mut form, "mail", Value::Array(mail));
        set(&mut form, "actions", Value::Array(actions("Submit")));
        let cache = php::arr_mut(&mut form, "#cache");
        php::push(cache, "contexts", Value::str("url.query_args"));
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> Result<()> {
        let c = self.flood_config;
        let ip = ctx.request.client_ip.clone();
        if !self
            .flood
            .is_allowed("user.password_request_ip", c.ip_limit, c.ip_window, &ip)
            .await?
        {
            state.set_error_by_name(
                "name",
                t("Too many password recovery requests from your IP address. It is temporarily blocked. Try again later or contact the site administrator.", &[]),
            )?;
            return Ok(());
        }
        self.flood
            .register("user.password_request_ip", c.ip_window, &ip)
            .await?;
        let name = state
            .get_value("name")
            .map(to_str)
            .unwrap_or_default()
            .trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
            .to_owned();
        if !validate_name(&name).is_empty() && !email_is_valid(&name) {
            state.set_error_by_name("name", t("The username or email address is invalid.", &[]))?;
            return Ok(());
        }
        let mut account = load_by(&self.conn, &self.auth, "mail", &name).await?;
        if account.is_none() {
            account = load_by(&self.conn, &self.auth, "name", &name).await?;
        }
        if let Some(a) = account.filter(|a| a.uid > 0 && a.status) {
            let id = a.uid.to_string();
            if !self
                .flood
                .is_allowed(
                    "user.password_request_user",
                    c.user_limit,
                    c.user_window,
                    &id,
                )
                .await?
            {
                return Ok(());
            }
            self.flood
                .register("user.password_request_user", c.user_window, &id)
                .await?;
            // PHP stores the user entity; the uid stands for it here.
            state.set_value("account", Value::Int(i64::try_from(a.uid).unwrap_or(0)));
        }
        Ok(())
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> Result<()> {
        // NotificationHandler::sendPasswordReset() and the log entries.
        if let Some(mailer) = &self.mailer {
            match state.get_value("account").and_then(Value::as_int) {
                Some(uid) => {
                    mailer
                        .send_password_reset(u64::try_from(uid).unwrap_or(0))
                        .await;
                }
                None => {
                    let name = state.get_value("name").map(to_str).unwrap_or_default();
                    mailer.unknown_account(&name).await;
                }
            }
        }
        let identifier = state.get_value("name").cloned().unwrap_or(Value::Null);
        ctx.messenger.add_message(
            t(
                "If %identifier is a valid account, an email will be sent with instructions to reset your password.",
                &[("%identifier", identifier)],
            ),
            "status",
        );
        state.set_redirect("<front>", PhpArray::new());
        Ok(())
    }
}

/// `loadByProperties([$field => $value])` for `mail` (exact) or `name`
/// (case-insensitive): the first match.
async fn load_by(
    conn: &Connection,
    auth: &UserAuthentication,
    field: &str,
    value: &str,
) -> Result<Option<UserAccount>> {
    if value.is_empty() {
        return Ok(None);
    }
    let cond = match (field, conn.driver()) {
        ("name", Driver::PgSql) => "[name] ILIKE :v",
        ("name", Driver::MySql) => "[name] LIKE :v",
        ("name", Driver::Sqlite) => "[name] LIKE :v ESCAPE '\\'",
        (_, _) => "[mail] = :v",
    };
    let v = if field == "name" {
        escape_like(value)
    } else {
        value.to_owned()
    };
    let rows = conn
        .fetch_all(
            &format!("SELECT [uid] FROM {{users_field_data}} WHERE {cond} AND [default_langcode] = 1 ORDER BY [uid]"),
            &args![":v" => v],
        )
        .await
        .map_err(db)?;
    let Some(uid) = rows
        .first()
        .and_then(|r| r.get("uid"))
        .and_then(rupal_database::Value::as_i64)
    else {
        return Ok(None);
    };
    Ok(auth.load(u64::try_from(uid).unwrap_or(0)).await?)
}

/// `UserNameConstraintValidator`: the violation messages of a user name.
pub fn validate_name(name: &str) -> Vec<String> {
    let mut v = Vec::new();
    if name.is_empty() {
        v.push("You must enter a username.".into());
        return v;
    }
    if name.starts_with(' ') {
        v.push("The username cannot begin with a space.".into());
    }
    if name.ends_with(' ') {
        v.push("The username cannot end with a space.".into());
    }
    if name.contains("  ") {
        v.push("The username cannot contain multiple spaces in a row.".into());
    }
    // '/[^\x{80}-\x{F7} a-z0-9@+_.\'-]/i' on bytes (no /u modifier).
    let bad_byte = name.bytes().any(|b| {
        !((0x80..=0xF7).contains(&b)
            || b == b' '
            || b.is_ascii_alphanumeric()
            || b"@+_.'-".contains(&b))
    });
    let bad_char = name.chars().any(|c| {
        let u = c as u32;
        (0x80..=0xA0).contains(&u)
            || u == 0xAD
            || (0x2000..=0x200F).contains(&u)
            || (0x2028..=0x202F).contains(&u)
            || (0x205F..=0x206F).contains(&u)
            || u == 0xFEFF
            || (0xFF01..=0xFF60).contains(&u)
            || (0xFFF9..=0xFFFD).contains(&u)
            || u <= 0x1F
    });
    if bad_byte || bad_char {
        v.push("The username contains an invalid character.".into());
    }
    if name.chars().count() as i64 > USERNAME_MAX_LENGTH {
        v.push(format!(
            "The username {name} is too long: it must be {USERNAME_MAX_LENGTH} characters or less."
        ));
    }
    v
}

/// `email.validator` (`EmailValidator::isValid()` with `RFCValidation`),
/// simplified: one `@`, a dot-atom local part and a domain of LDH labels.
pub fn email_is_valid(email: &str) -> bool {
    let Some((local, domain)) = email.rsplit_once('@') else {
        return false;
    };
    let atext = |c: char| c.is_alphanumeric() || "!#$%&'*+-/=?^_`{|}~".contains(c);
    let local_ok = !local.is_empty()
        && !local.starts_with('.')
        && !local.ends_with('.')
        && !local.contains("..")
        && local.chars().all(|c| atext(c) || c == '.');
    let domain_ok = !domain.is_empty()
        && domain.split('.').all(|l| {
            !l.is_empty()
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.chars().all(|c| c.is_alphanumeric() || c == '-')
        });
    local_ok && domain_ok
}
