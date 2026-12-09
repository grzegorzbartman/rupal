//! The user settings forms and alters of config forms:
//!
//! - `UserHooks::formSystemRegionalSettingsAlter()`: the user time zone
//!   settings on the regional settings form;
//! - `RoleSettingsForm` (`/admin/people/role-settings`, a `FormBase`): the
//!   administrator role (`is_admin` of the `user.role.*` config entities);
//! - `AccountSettingsForm` (`entity.user.admin_form`, a `ConfigFormBase`).

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_config::DatabaseStorage;
use rupal_form::php::{self, t};
use rupal_form::{FormContext, FormError, FormInterface, FormState};
use rupal_page::config_form::{
    self, ConfigFormEnv, ConfigTargetCallback, ConfigTargetFn, ToConfig, config_target,
};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, HtmlController,
};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

fn db_err(e: &dyn std::fmt::Display) -> FormError {
    FormError::Database(e.to_string())
}

/// A `user.role.*` config entity: id, label, weight, `is_admin`.
#[derive(Debug, Clone)]
struct RoleRow {
    id: String,
    label: String,
    weight: f64,
    is_admin: bool,
}

/// `RoleStorage::loadMultiple()` in `Role::sort()` order (weight, then
/// `strnatcasecmp()` of the labels).
async fn load_roles(conn: &rupal_database::Connection) -> rupal_form::Result<Vec<RoleRow>> {
    let storage = DatabaseStorage::cached(conn);
    let names = storage
        .list_all("", "user.role.")
        .await
        .map_err(|e| db_err(&e))?;
    let rows = storage
        .read_multiple("", &names)
        .await
        .map_err(|e| db_err(&e))?;
    let mut roles: Vec<RoleRow> = rows
        .into_iter()
        .filter_map(|(_, v)| {
            let a = v.as_array()?;
            Some(RoleRow {
                id: a.get("id").map(php::to_str).unwrap_or_default(),
                label: a.get("label").map(php::to_str).unwrap_or_default(),
                weight: a
                    .get("weight")
                    .map(|w| php::to_str(w).parse().unwrap_or(0.0))
                    .unwrap_or(0.0),
                is_admin: matches!(a.get("is_admin"), Some(Value::Bool(true))),
            })
        })
        .collect();
    roles.sort_by(|a, b| {
        a.weight
            .partial_cmp(&b.weight)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                rupal_config::entity::strnatcasecmp(a.label.as_bytes(), b.label.as_bytes())
            })
    });
    Ok(roles)
}

/// `getQuery()->condition('is_admin', TRUE)->execute()`: the IDs in config
/// name order.
fn admin_role_ids(roles: &[RoleRow]) -> Vec<String> {
    let mut ids: Vec<String> = roles
        .iter()
        .filter(|r| r.is_admin)
        .map(|r| r.id.clone())
        .collect();
    ids.sort();
    ids
}

/// `RoleSettingsForm`.
#[derive(Debug, Clone)]
pub struct RoleSettingsForm {
    /// The config services (the role save goes through the schema cast).
    pub env: ConfigFormEnv,
}

/// `$role->setIsAdmin($is_admin)->save()` of `loadOverrideFree()`:
/// `Role::preSave()` sorts the permissions; the dependencies do not change
/// (the permissions are the same). The entity list tag is invalidated.
async fn set_is_admin(env: &ConfigFormEnv, id: &str, is_admin: bool) -> rupal_form::Result<()> {
    let name = format!("user.role.{id}");
    let mut data = env.raw(&name).await?;
    if data.is_empty() {
        return Ok(());
    }
    data.insert("is_admin", Value::Bool(is_admin));
    if let Some(Value::Array(perms)) = data.get("permissions") {
        let mut list: Vec<String> = perms.iter().map(|(_, v)| php::to_str(v)).collect();
        list.sort();
        data.insert("permissions", php::list(&list));
    }
    config_form::save(env, &name, data).await?;
    rupal_field::crud::invalidate(&env.conn, &["config:user_role_list"])
        .await
        .map_err(|e| db_err(&e))
}

#[async_trait]
impl FormInterface for RoleSettingsForm {
    fn form_id(&self) -> String {
        "role_settings".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let roles = load_roles(&self.env.conn).await?;
        let admin_roles = admin_role_ids(&roles);
        let mut options = PhpArray::new();
        for r in roles
            .iter()
            .filter(|r| r.id != "anonymous" && r.id != "authenticated")
        {
            options.insert(r.id.as_str(), Value::str(&r.label));
        }
        let mut details = el(&[
            ("#type", Value::str("details")),
            ("#title", t("Administrator role", &[])),
            ("#open", Value::Bool(true)),
        ]);
        details.insert(
            "user_admin_role",
            Value::Array(el(&[
                ("#type", Value::str("select")),
                ("#title", t("Administrator role", &[])),
                ("#empty_value", Value::str("")),
                (
                    "#default_value",
                    admin_roles
                        .first()
                        .map_or(Value::Bool(false), |id| Value::str(id)),
                ),
                ("#options", Value::Array(options)),
                (
                    "#description",
                    t(
                        "This role will be automatically granted all permissions.",
                        &[],
                    ),
                ),
                ("#access", Value::Bool(admin_roles.len() <= 1)),
            ])),
        );
        form.insert("admin_role", Value::Array(details));
        let mut actions = el(&[("#type", Value::str("actions"))]);
        actions.insert(
            "submit",
            Value::Array(el(&[
                ("#type", Value::str("submit")),
                ("#value", t("Save configuration", &[])),
                ("#button_type", Value::str("primary")),
            ])),
        );
        form.insert("actions", Value::Array(actions));
        Ok(form)
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let Some(new_admin) = state.get_value("user_admin_role").cloned() else {
            return Ok(());
        };
        let roles = load_roles(&self.env.conn).await?;
        for id in admin_role_ids(&roles) {
            set_is_admin(&self.env, &id, false).await?;
        }
        let new_admin = php::to_str(&new_admin);
        if !new_admin.is_empty() && new_admin != "0" {
            set_is_admin(&self.env, &new_admin, true).await?;
        }
        ctx.messenger
            .add_message(t("The role settings have been updated.", &[]), "status");
        Ok(())
    }
}

/// The controller of `RoleSettingsForm` (`_form`).
#[plugin(
    Controller,
    id = "Drupal\\user\\Form\\RoleSettingsForm",
    definition = ControllerDefinition {
        callable: Cow::Borrowed("Drupal\\user\\Form\\RoleSettingsForm")
    }
)]
#[derive(Debug)]
pub struct RoleSettingsController;

impl CreatePlugin<Controller> for RoleSettingsController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for RoleSettingsController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "RoleSettingsForm needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let form = RoleSettingsForm {
                env: ConfigFormEnv::new(ctx, Arc::clone(&request.services.conn)).await?,
            };
            let fctx = rupal_page::form::form_context(ctx, request);
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}

fn el(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

/// The `toConfig` of `timezone.user.default`: `fn($v) => (int) $v`.
const TIMEZONE_DEFAULT_TO_CONFIG: &str =
    "Drupal\\user\\Hook\\UserHooks::formSystemRegionalSettingsAlter:toConfig";

fn int_to_config(v: &Value) -> ToConfig {
    // The radio values are "0", "1", "2".
    let n = match v {
        Value::Int(n) => *n,
        Value::Bool(b) => i64::from(*b),
        other => rupal_form::php::to_str(other).trim().parse().unwrap_or(0),
    };
    ToConfig::Value(Value::Int(n))
}

inventory::submit! {
    ConfigTargetCallback {
        name: TIMEZONE_DEFAULT_TO_CONFIG,
        callback: ConfigTargetFn::ToConfig(int_to_config),
    }
}

/// `UserHooks::formSystemRegionalSettingsAlter()`.
#[rupal_hook::hook(rupal_module_system::site_forms::FormSystemRegionalSettingsAlter)]
pub fn form_system_regional_settings_alter(args: &mut rupal_form::FormAlterArgs<'_>) {
    let timezone = rupal_form::php::arr_mut(args.form, "timezone");
    timezone.insert(
        "configurable_timezones",
        Value::Array(el(&[
            ("#type", Value::str("checkbox")),
            ("#title", t("Users may set their own time zone", &[])),
            (
                "#config_target",
                Value::str("system.date:timezone.user.configurable"),
            ),
        ])),
    );
    let mut unchecked = PhpArray::new();
    unchecked.insert("checked", Value::Bool(false));
    let mut condition = PhpArray::new();
    condition.insert(
        "input[name=\"configurable_timezones\"]",
        Value::Array(unchecked),
    );
    let mut states = PhpArray::new();
    states.insert("invisible", Value::Array(condition));
    let mut wrapper = el(&[
        ("#type", Value::str("container")),
        ("#states", Value::Array(states)),
    ]);
    wrapper.insert(
        "empty_timezone_message",
        Value::Array(el(&[
            ("#type", Value::str("checkbox")),
            (
                "#title",
                t("Remind users at login if their time zone is not set", &[]),
            ),
            (
                "#config_target",
                Value::str("system.date:timezone.user.warn"),
            ),
            (
                "#description",
                t("Only applied if users may set their own time zone.", &[]),
            ),
        ])),
    );
    let mut options = PhpArray::new();
    options.insert(0, t("Default time zone", &[]));
    options.insert(1, t("Empty time zone", &[]));
    options.insert(
        2,
        t("Users may set their own time zone at registration", &[]),
    );
    wrapper.insert(
        "user_default_timezone",
        Value::Array(el(&[
            ("#type", Value::str("radios")),
            ("#title", t("Time zone for new users", &[])),
            (
                "#config_target",
                config_target(
                    "system.date",
                    "timezone.user.default",
                    None,
                    Some(TIMEZONE_DEFAULT_TO_CONFIG),
                ),
            ),
            ("#options", Value::Array(options)),
            (
                "#description",
                t("Only applied if users may set their own time zone.", &[]),
            ),
        ])),
    );
    timezone.insert("configurable_timezones_wrapper", Value::Array(wrapper));
}

/// `UserInterface::REGISTER_*`.
const REGISTER_VISITORS: &str = "visitors";
const REGISTER_ADMINISTRATORS_ONLY: &str = "admin_only";
const REGISTER_VISITORS_ADMINISTRATIVE_APPROVAL: &str = "visitors_admin_approval";

/// One email of the account settings form: the details key, title and
/// description, when it is open, the `notify` checkbox, the subject and
/// body elements (key, `user.mail` key, rows).
struct Email {
    key: &'static str,
    title: &'static str,
    description: &'static str,
    open_when: Option<&'static str>,
    weight: Option<i64>,
    notify: Option<(&'static str, &'static str, &'static str)>,
    subject_key: &'static str,
    body_key: &'static str,
    mail: &'static str,
    rows: i64,
    /// The checkbox name of the subject's `#states` `required` condition.
    required_state: Option<&'static str>,
}

const EMAILS: [Email; 9] = [
    Email {
        key: "email_admin_created",
        title: "Welcome (new user created by administrator)",
        description: "Edit the welcome email messages sent to new member accounts created by an administrator.",
        open_when: Some(REGISTER_ADMINISTRATORS_ONLY),
        weight: None,
        notify: None,
        subject_key: "user_mail_register_admin_created_subject",
        body_key: "user_mail_register_admin_created_body",
        mail: "register_admin_created",
        rows: 15,
        required_state: None,
    },
    Email {
        key: "email_pending_approval",
        title: "Welcome (awaiting approval)",
        description: "Edit the welcome email messages sent to new members upon registering, when administrative approval is required.",
        open_when: Some(REGISTER_VISITORS_ADMINISTRATIVE_APPROVAL),
        weight: None,
        notify: None,
        subject_key: "user_mail_register_pending_approval_subject",
        body_key: "user_mail_register_pending_approval_body",
        mail: "register_pending_approval",
        rows: 8,
        required_state: None,
    },
    Email {
        key: "email_pending_approval_admin",
        title: "Admin (user awaiting approval)",
        description: "Edit the email notifying the site administrator that there are new members awaiting administrative approval.",
        open_when: Some(REGISTER_VISITORS_ADMINISTRATIVE_APPROVAL),
        weight: None,
        notify: None,
        subject_key: "register_pending_approval_admin_subject",
        body_key: "register_pending_approval_admin_body",
        mail: "register_pending_approval_admin",
        rows: 8,
        required_state: None,
    },
    Email {
        key: "email_no_approval_required",
        title: "Welcome (no approval required)",
        description: "Edit the welcome email messages sent to new members upon registering, when no administrator approval is required.",
        open_when: Some(REGISTER_VISITORS),
        weight: None,
        notify: None,
        subject_key: "user_mail_register_no_approval_required_subject",
        body_key: "user_mail_register_no_approval_required_body",
        mail: "register_no_approval_required",
        rows: 15,
        required_state: None,
    },
    Email {
        key: "email_password_reset",
        title: "Password recovery",
        description: "Edit the email messages sent to users who request a new password.",
        open_when: None,
        weight: Some(10),
        notify: None,
        subject_key: "user_mail_password_reset_subject",
        body_key: "user_mail_password_reset_body",
        mail: "password_reset",
        rows: 12,
        required_state: None,
    },
    Email {
        key: "email_activated",
        title: "Account activation",
        description: "Enable and edit email messages sent to users upon account activation (when an administrator activates an account of a user who has already registered, on a site where administrative approval is required).",
        open_when: None,
        weight: None,
        notify: Some((
            "user_mail_status_activated_notify",
            "Notify user when account is activated",
            "user.settings:notify.status_activated",
        )),
        subject_key: "user_mail_status_activated_subject",
        body_key: "user_mail_status_activated_body",
        mail: "status_activated",
        rows: 15,
        required_state: Some("user_mail_status_activated_notify"),
    },
    Email {
        key: "email_blocked",
        title: "Account blocked",
        description: "Enable and edit email messages sent to users when their accounts are blocked.",
        open_when: None,
        weight: None,
        notify: Some((
            "user_mail_status_blocked_notify",
            "Notify user when account is blocked",
            "user.settings:notify.status_blocked",
        )),
        subject_key: "user_mail_status_blocked_subject",
        body_key: "user_mail_status_blocked_body",
        mail: "status_blocked",
        rows: 3,
        required_state: Some("user_mail_status_blocked_notify"),
    },
    Email {
        key: "email_cancel_confirm",
        title: "Account cancellation confirmation",
        description: "Edit the email messages sent to users when they attempt to cancel their accounts.",
        open_when: None,
        weight: None,
        notify: None,
        subject_key: "user_mail_cancel_confirm_subject",
        body_key: "user_mail_cancel_confirm_body",
        mail: "cancel_confirm",
        rows: 3,
        required_state: None,
    },
    Email {
        key: "email_canceled",
        title: "Account canceled",
        description: "Enable and edit email messages sent to users when their accounts are canceled.",
        open_when: None,
        weight: None,
        notify: Some((
            "user_mail_status_canceled_notify",
            "Notify user when account is canceled",
            "user.settings:notify.status_canceled",
        )),
        subject_key: "user_mail_status_canceled_subject",
        body_key: "user_mail_status_canceled_body",
        mail: "status_canceled",
        rows: 3,
        // PHP's condition names the subject itself (core bug kept).
        required_state: Some("user_mail_status_canceled_subject"),
    },
];

fn checked_state(state: &str, name: &str, checked: bool) -> Value {
    let mut c = PhpArray::new();
    c.insert("checked", Value::Bool(checked));
    let mut condition = PhpArray::new();
    condition.insert(format!("input[name=\"{name}\"]").as_str(), Value::Array(c));
    let mut states = PhpArray::new();
    states.insert(state, Value::Array(condition));
    Value::Array(states)
}

/// `AccountSettingsForm` (`entity.user.admin_form`, form ID
/// `user_admin_settings`).
#[derive(Debug, Clone)]
pub struct AccountSettingsForm {
    /// The config services.
    pub env: ConfigFormEnv,
    /// `Url::fromRoute('user.admin_permissions')->toString()`.
    pub permissions_url: String,
}

#[async_trait]
impl FormInterface for AccountSettingsForm {
    fn form_id(&self) -> String {
        "user_admin_settings".into()
    }

    async fn build_form(
        &self,
        mut form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        config_form::build(&mut form);
        let config = self.env.raw("user.settings").await?;
        let site = self.env.raw("system.site").await?;
        let register = config.get("register").map(php::to_str).unwrap_or_default();
        let attached = php::arr_mut(&mut form, "#attached");
        php::push(attached, "library", Value::str("user/drupal.user.admin"));

        let mut anonymous = el(&[
            ("#type", Value::str("details")),
            ("#title", t("Anonymous users", &[])),
            ("#open", Value::Bool(true)),
        ]);
        anonymous.insert(
            "anonymous",
            Value::Array(el(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Name", &[])),
                ("#config_target", Value::str("user.settings:anonymous")),
                (
                    "#description",
                    t("The name used to indicate anonymous users.", &[]),
                ),
                ("#required", Value::Bool(true)),
            ])),
        );
        form.insert("anonymous_settings", Value::Array(anonymous));

        let mut registration = el(&[
            ("#type", Value::str("details")),
            ("#title", t("Registration and cancellation", &[])),
            ("#open", Value::Bool(true)),
        ]);
        let mut register_options = PhpArray::new();
        register_options.insert(REGISTER_ADMINISTRATORS_ONLY, t("Administrators only", &[]));
        register_options.insert(REGISTER_VISITORS, t("Visitors", &[]));
        register_options.insert(
            REGISTER_VISITORS_ADMINISTRATIVE_APPROVAL,
            t("Visitors, but administrator approval is required", &[]),
        );
        registration.insert(
            "user_register",
            Value::Array(el(&[
                ("#type", Value::str("radios")),
                ("#title", t("Who can register accounts?", &[])),
                ("#config_target", Value::str("user.settings:register")),
                ("#options", Value::Array(register_options)),
            ])),
        );
        registration.insert(
            "user_email_verification",
            Value::Array(el(&[
                ("#type", Value::str("checkbox")),
                (
                    "#title",
                    t(
                        "Require email verification when a visitor creates an account",
                        &[],
                    ),
                ),
                ("#config_target", Value::str("user.settings:verify_mail")),
                (
                    "#description",
                    t(
                        "New users will be required to validate their email address prior to logging into the site, and will be assigned a system-generated password. With this setting disabled, users will be logged in immediately upon registering, and may select their own passwords during registration.",
                        &[],
                    ),
                ),
            ])),
        );
        registration.insert(
            "user_password_strength",
            Value::Array(el(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Enable password strength indicator", &[])),
                (
                    "#config_target",
                    Value::str("user.settings:password_strength"),
                ),
            ])),
        );
        let mut cancel = el(&[
            ("#type", Value::str("radios")),
            ("#title", t("When cancelling a user account", &[])),
            ("#config_target", Value::str("user.settings:cancel_method")),
            (
                "#description",
                t(
                    "Users with the %select-cancel-method or %administer-users <a href=\":permissions-url\">permissions</a> can override this default method.",
                    &[
                        (
                            "%select-cancel-method",
                            t("Select method for cancelling account", &[]),
                        ),
                        ("%administer-users", t("Administer users", &[])),
                        (":permissions-url", Value::str(&self.permissions_url)),
                    ],
                ),
            ),
        ]);
        // `+= AccountCancellation::cancelMethods()`; the methods with an
        // `#access` cannot be the default method.
        let anonymous_name = config.get("anonymous").cloned().unwrap_or(Value::str(""));
        let methods: [(&str, Value, Value, bool); 4] = [
            (
                "user_cancel_block",
                t("Disable the account and keep its content.", &[]),
                t(
                    "Your account will be blocked and you will no longer be able to log in. All of your content will remain attributed to your username.",
                    &[],
                ),
                false,
            ),
            (
                "user_cancel_block_unpublish",
                t("Disable the account and unpublish its content.", &[]),
                t(
                    "Your account will be blocked and you will no longer be able to log in. All of your content will be hidden from everyone but administrators.",
                    &[],
                ),
                false,
            ),
            (
                "user_cancel_reassign",
                t(
                    "Delete the account and make its content belong to the %anonymous-name user. This action cannot be undone.",
                    &[("%anonymous-name", anonymous_name.clone())],
                ),
                t(
                    "Your account will be removed and all account information deleted. All of your content will be assigned to the %anonymous-name user.",
                    &[("%anonymous-name", anonymous_name)],
                ),
                false,
            ),
            (
                "user_cancel_delete",
                t(
                    "Delete the account and its content. This action cannot be undone.",
                    &[],
                ),
                t(
                    "Your account will be removed and all account information deleted. All of your content will also be deleted.",
                    &[],
                ),
                true,
            ),
        ];
        let mut cancel_options = PhpArray::new();
        for (name, title, _, _) in &methods {
            cancel_options.insert(*name, title.clone());
        }
        cancel.insert("#options", Value::Array(cancel_options));
        cancel.insert(
            "#default_value",
            config.get("cancel_method").cloned().unwrap_or(Value::Null),
        );
        for (name, _, description, has_access) in methods {
            let mut m = el(&[("#confirm_description", description)]);
            if has_access {
                // The `#access` of cancelMethods() (administer users)
                // becomes FALSE: such a method cannot be the default.
                m.insert("#access", Value::Bool(false));
            }
            cancel.insert(name, Value::Array(m));
        }
        registration.insert("user_cancel_method", Value::Array(cancel));
        form.insert("registration_cancellation", Value::Array(registration));

        form.insert(
            "mail_notification_address",
            Value::Array(el(&[
                ("#type", Value::str("email")),
                ("#title", t("Notification email address", &[])),
                (
                    "#config_target",
                    Value::str("system.site:mail_notification"),
                ),
                (
                    "#description",
                    t(
                        "The email address to be used as the 'from' address for all account notifications listed below. If <em>'Visitors, but administrator approval is required'</em> is selected above, a notification email will also be sent to this address for any new registrations. Leave empty to use the default system email address <em>(%site-email).</em>",
                        &[(
                            "%site-email",
                            site.get("mail").cloned().unwrap_or(Value::Null),
                        )],
                    ),
                ),
                ("#maxlength", Value::Int(180)),
            ])),
        );
        form.insert(
            "email",
            Value::Array(el(&[
                ("#type", Value::str("vertical_tabs")),
                ("#title", t("Emails", &[])),
            ])),
        );
        let token_help = php::to_str(&t(
            "Available variables are: [site:name], [site:url], [user:display-name], [user:account-name], [user:mail], [site:login-url], [site:url-brief], [user:edit-url], [user:one-time-login-url], [user:cancel-url].",
            &[],
        ));
        for e in &EMAILS {
            let description = format!("{} {token_help}", php::to_str(&t(e.description, &[])));
            let mut details = el(&[
                ("#type", Value::str("details")),
                ("#title", t(e.title, &[])),
            ]);
            if let Some(when) = e.open_when {
                details.insert("#open", Value::Bool(register == when));
            }
            details.insert("#description", Value::str(&description));
            details.insert("#group", Value::str("email"));
            if let Some(w) = e.weight {
                details.insert("#weight", Value::Int(w));
            }
            let mut subject = el(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Subject", &[])),
                (
                    "#config_target",
                    Value::str(&format!("user.mail:{}.subject", e.mail)),
                ),
            ]);
            match e.required_state {
                Some(name) => {
                    subject.insert("#states", checked_state("required", name, true));
                }
                None => {
                    subject.insert("#required", Value::Bool(true));
                }
            }
            subject.insert("#maxlength", Value::Int(180));
            let body = el(&[
                ("#type", Value::str("textarea")),
                ("#title", t("Body", &[])),
                (
                    "#config_target",
                    Value::str(&format!("user.mail:{}.body", e.mail)),
                ),
                ("#rows", Value::Int(e.rows)),
            ]);
            match e.notify {
                Some((name, title, target)) => {
                    details.insert(
                        name,
                        Value::Array(el(&[
                            ("#type", Value::str("checkbox")),
                            ("#title", t(title, &[])),
                            ("#config_target", Value::str(target)),
                        ])),
                    );
                    let mut settings = el(&[
                        ("#type", Value::str("container")),
                        ("#states", checked_state("invisible", name, false)),
                    ]);
                    settings.insert(e.subject_key, Value::Array(subject));
                    settings.insert(e.body_key, Value::Array(body));
                    details.insert("settings", Value::Array(settings));
                }
                None => {
                    details.insert(e.subject_key, Value::Array(subject));
                    details.insert(e.body_key, Value::Array(body));
                }
            }
            form.insert(e.key, Value::Array(details));
        }
        Ok(form)
    }

    async fn after_alter(
        &self,
        form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        config_form::load_default_values(
            &self.env,
            form,
            &["system.site", "user.mail", "user.settings"],
        )
        .await
    }

    async fn validate_form(
        &self,
        form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        config_form::validate(&self.env, form, state).await
    }

    async fn submit_form(
        &self,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        config_form::submit(&self.env, form, state, ctx).await
    }
}

/// The controller of `AccountSettingsForm` (`_form` of
/// `entity.user.admin_form`).
#[plugin(
    Controller,
    id = "Drupal\\user\\AccountSettingsForm",
    definition = ControllerDefinition {
        callable: Cow::Borrowed("Drupal\\user\\AccountSettingsForm")
    }
)]
#[derive(Debug)]
pub struct AccountSettingsController;

impl CreatePlugin<Controller> for AccountSettingsController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for AccountSettingsController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "AccountSettingsForm needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let form = AccountSettingsForm {
                env: ConfigFormEnv::for_request(ctx, request).await?,
                permissions_url: config_form::route_path(
                    ctx,
                    &request.services.routes,
                    "user.admin_permissions",
                )?,
            };
            let mut fctx = rupal_page::form::form_context(ctx, request);
            fctx.services = Arc::new(form.env.clone());
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}
