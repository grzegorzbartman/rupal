//! The user edit form: `entity.user.edit_form`
//! (`_entity_form: user.default`, `ProfileForm` = `AccountForm` +
//! `ContentEntityForm`) with the default_admin content form alter.
//!
//! Like the node form, the form is written for its entity type: the
//! account fields are built by hand (`AccountForm::form()`), the
//! `user_picture` image widget is a stand-in for the empty widget (the
//! `managed_file` element and uploads are not ported: a submitted file is
//! ignored), and the entity is saved through rupal-entity.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_database::Value as DbValue;
use rupal_entity::save::{ContentEntity, SaveContext};
use rupal_entity::sql::SqlContentEntityStorage;
use rupal_form::php::{self, set, t};
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{Controller, ControllerDefinition, HtmlController};
use rupal_page::{
    ControllerFuture, ControllerRequest, ControllerResponse, MainContent, PageContext, PageError,
    RequestServices,
};
use rupal_password::PasswordInterface;
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};

use crate::log::LogRequest;

/// `Drupal\file\Element\ManagedFile::submit` (the Upload and Remove
/// buttons): the form is rebuilt; the value change itself happened in
/// [`picture_state`] before the build.
const MANAGED_FILE_SUBMIT: &str = "Drupal\\file\\Element\\ManagedFile::submit";

fn arr(pairs: &[(&str, Value)]) -> PhpArray {
    let mut a = PhpArray::new();
    for (k, v) in pairs {
        a.insert(*k, v.clone());
    }
    a
}

fn setup(e: impl std::fmt::Display) -> PageError {
    PageError::Setup(e.to_string())
}

fn form_err(e: impl std::fmt::Display) -> rupal_form::FormError {
    rupal_form::FormError::Logic(e.to_string())
}

/// `TimeZoneFormHelper::getOptionsListByRegion()`
/// ([`rupal_form::timezone::options_list_by_region`]).
pub fn timezone_options(blank: bool) -> PhpArray {
    rupal_form::timezone::options_list_by_region(blank)
}

/// The `user_picture` field of the user form display (an `image_image`
/// widget), if the site has it.
#[derive(Debug, Clone)]
pub struct PictureField {
    /// The field label (`Picture`).
    pub label: String,
    /// The field description.
    pub description: String,
    /// `file_extensions`.
    pub extensions: String,
    /// The display weight.
    pub weight: i64,
    /// `file_directory` (with tokens).
    pub file_directory: String,
    /// The widget's `preview_image_style`.
    pub preview_style: String,
    /// The field storage's `uri_scheme`.
    pub uri_scheme: String,
}

/// The value of the `user_picture` widget for this request: the result of the `managed_file` input logic and the widget data.
#[derive(Debug, Clone, Default)]
pub struct PictureState {
    /// The file of the value, with its widget data.
    pub file: Option<rupal_module_image::widget::WidgetFile>,
    /// `width`/`height` of the file (`ImageItem::preSave()`).
    pub dimensions: Option<(u32, u32)>,
    /// The upload limit text (`100 MB`).
    pub limit: String,
    /// Upload violations (HTML) and the refused file name.
    pub upload_errors: Vec<String>,
    /// The refused file name.
    pub refused_upload: Option<String>,
}

/// `ProfileForm` for an existing user.
#[derive(Clone)]
pub struct UserForm {
    /// The request services (session, database).
    pub services: RequestServices,
    /// The log data of the request.
    pub log: LogRequest,
    /// The edited user.
    pub account: ContentEntity,
    /// The current user ID.
    pub current_uid: u64,
    /// The current user name (`drupalSettings.password.username`).
    pub current_name: String,
    /// `administer users`.
    pub administer_users: bool,
    /// `administer permissions`.
    pub administer_permissions: bool,
    /// `change own username`.
    pub change_own_username: bool,
    /// The roles (ID, label) without `anonymous`, by weight.
    pub roles: Vec<(String, String)>,
    /// The `pass-reset-token` query matched the session (`user_pass_reset`).
    pub user_pass_reset: bool,
    /// `system.date:timezone.default`.
    pub timezone_default: String,
    /// `system.date:timezone.user.configurable`.
    pub timezone_configurable: bool,
    /// `user.settings:password_strength`.
    pub password_strength: bool,
    /// The `user_picture` widget, if the field exists.
    pub picture: Option<PictureField>,
    /// The widget value of this request.
    pub picture_state: PictureState,
    /// The active theme.
    pub theme: String,
    /// The site default langcode.
    pub default_langcode: String,
    /// The submitted user input has a time zone (`$user_input['timezone']`).
    pub input_has_timezone: bool,
    /// `RegisterForm` (a new account, `user.admin_create`).
    pub register: bool,
    /// `user.settings:verify_mail`.
    pub verify_mail: bool,
    /// `user.settings:register`.
    pub register_mode: RegisterMode,
    /// `system.date:timezone.user.default` (`UserInterface::TIMEZONE_*`).
    pub timezone_user_default: i64,
    /// The user mails of the request (`NotificationHandler`).
    pub mailer: Option<crate::mail::UserMailer>,
}

/// `user.settings:register` (`UserInterface::REGISTER_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RegisterMode {
    /// `admin_only`: only administrators create accounts.
    AdminOnly,
    /// `visitors`: visitors register active accounts.
    Visitors,
    /// `visitors_admin_approval`: visitors register blocked accounts.
    #[default]
    VisitorsAdminApproval,
}

impl RegisterMode {
    /// The mode of a `user.settings:register` value (an unknown value is
    /// neither `visitors` nor `admin_only`: blocked accounts, like PHP's
    /// comparisons).
    #[must_use]
    pub fn from_config(value: &str) -> Self {
        match value {
            "admin_only" => Self::AdminOnly,
            "visitors" => Self::Visitors,
            _ => Self::VisitorsAdminApproval,
        }
    }
}

/// `UserInterface::TIMEZONE_SELECT`: visitors pick their time zone when they
/// register.
const TIMEZONE_SELECT: i64 = 2;

impl std::fmt::Debug for UserForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UserForm")
            .field("uid", &self.uid())
            .finish_non_exhaustive()
    }
}

impl UserForm {
    fn uid(&self) -> u64 {
        self.account
            .id()
            .and_then(|i| u64::try_from(i).ok())
            .unwrap_or(0)
    }

    fn text(&self, field: &str) -> String {
        self.account
            .get_value(field, "value")
            .and_then(DbValue::to_php_string)
            .unwrap_or_default()
    }

    fn account_roles(&self) -> Vec<String> {
        if self.register {
            return Vec::new();
        }
        let mut roles = vec!["authenticated".to_owned()];
        for item in self.account.get("roles") {
            if let Some(r) = item
                .iter()
                .find(|(k, _)| k == "target_id")
                .and_then(|(_, v)| v.to_php_string())
            {
                roles.push(r);
            }
        }
        roles
    }

    fn is_own(&self) -> bool {
        !self.register && self.uid() == self.current_uid
    }

    /// `$account->access('create')` on the register form.
    fn admin_create(&self) -> bool {
        self.register && self.administer_users
    }

    /// `$self_register`: a visitor registers (`user.register`).
    fn self_register(&self) -> bool {
        self.register && !self.administer_users
    }

    /// `$account->id() == $user->id()`: the new account's ID is `NULL`,
    /// which equals the anonymous user's 0 in PHP.
    fn same_user(&self) -> bool {
        self.is_own() || (self.register && self.current_uid == 0)
    }

    /// `AccountForm::form()` and `ContentEntityForm::form()`.
    fn form(&self, mut form: PhpArray, state: &mut FormState) -> PhpArray {
        if self.register {
            // RegisterForm::form().
            set(
                &mut form,
                "administer_users",
                Value::Array(arr(&[
                    ("#type", Value::str("value")),
                    ("#value", Value::Bool(self.administer_users)),
                ])),
            );
            php::push(
                php::arr_mut(&mut form, "#attached"),
                "library",
                Value::str(rupal_template::library_map::core::DRUPAL_FORM),
            );
        }
        let mut cache = php::arr(&form, "#cache");
        cache.insert("tags", php::list(&["config:user.settings"]));
        set(&mut form, "#cache", Value::Array(cache));
        let mail = if self.register {
            String::new()
        } else {
            self.text("mail")
        };
        let mut account = arr(&[
            ("#type", Value::str("container")),
            ("#weight", Value::Int(-10)),
        ]);
        account.insert(
            "mail",
            Value::Array(arr(&[
                ("#type", Value::str("email")),
                ("#title", t("Email address", &[])),
                (
                    "#description",
                    t(
                        "The email address is not made public. It will only be used if you need to be contacted about your account or for opted-in notifications.",
                        &[],
                    ),
                ),
                (
                    "#required",
                    Value::Bool(!(mail.is_empty() && self.administer_users)),
                ),
                ("#default_value", Value::str(&mail)),
                ("#access", Value::Bool(true)),
            ])),
        );
        account.insert(
            "name",
            Value::Array(arr(&[
                ("#type", Value::str("textfield")),
                ("#title", t("Username", &[])),
                ("#maxlength", Value::Int(rupal_form::user::USERNAME_MAX_LENGTH)),
                (
                    "#description",
                    t(
                        "Several special characters are allowed, including space, period (.), hyphen (-), apostrophe ('), underscore (_), and the @ sign.",
                        &[],
                    ),
                ),
                ("#required", Value::Bool(true)),
                (
                    "#attributes",
                    Value::Array(arr(&[
                        ("class", php::list(&["username"])),
                        ("autocorrect", Value::str("off")),
                        ("autocapitalize", Value::str("off")),
                        ("spellcheck", Value::str("false")),
                    ])),
                ),
                (
                    "#default_value",
                    Value::str(&if self.register {
                        String::new()
                    } else {
                        self.text("name")
                    }),
                ),
                // UserAccessControlHandler::checkFieldAccess('edit', name).
                (
                    "#access",
                    Value::Bool(
                        self.register
                            || self.administer_users
                            || (self.is_own() && self.change_own_username),
                    ),
                ),
            ])),
        );
        let pass = arr(&[
            ("#type", Value::str("password_confirm")),
            ("#size", Value::Int(25)),
            (
                "#description",
                t(
                    "To change the current user password, enter the new password in both fields.",
                    &[],
                ),
            ),
        ]);
        if self.register {
            if !self.verify_mail || self.admin_create() {
                account.insert(
                    "pass",
                    Value::Array(arr(&[
                        ("#type", Value::str("password_confirm")),
                        ("#size", Value::Int(25)),
                        (
                            "#description",
                            t(
                                "Provide a password for the new account in both fields.",
                                &[],
                            ),
                        ),
                        ("#required", Value::Bool(true)),
                    ])),
                );
            }
        } else {
            account.insert("pass", Value::Array(pass));
        }
        if self.is_own() {
            let mut current = arr(&[
                ("#type", Value::str("password")),
                ("#title", t("Current password", &[])),
                ("#size", Value::Int(25)),
                ("#access", Value::Bool(!self.user_pass_reset)),
                ("#weight", Value::Int(-5)),
                (
                    "#attributes",
                    Value::Array(arr(&[("autocomplete", Value::str("off"))])),
                ),
            ]);
            if self.user_pass_reset {
                if let Some(Value::Array(p)) = account.get_mut("pass") {
                    p.insert("#required", Value::Bool(true));
                }
            } else {
                current.insert(
                    "#description",
                    t(
                        "Required if you want to change the <em>Email address</em> or the <em>Password</em> field below. <a href=\":request_new_url\" title=\"Send password reset instructions via email.\">Reset your password</a>.",
                        &[(":request_new_url", Value::str("/user/password"))],
                    ),
                );
            }
            account.insert("current_pass", Value::Array(current));
        }
        for key in ["mail", "name", "pass"] {
            if self.register {
                break;
            }
            if let Some(Value::Array(el)) = account.get_mut(key) {
                php::arr_mut(el, "#attributes").insert("autocomplete", Value::str("off"));
            }
        }
        // RegisterForm::form(): `$account->activate()` for an admin.
        let status = if self.admin_create() {
            1
        } else if self.self_register() {
            i64::from(self.register_mode == RegisterMode::Visitors)
        } else {
            self.account
                .get_value("status", "value")
                .and_then(DbValue::as_i64)
                .unwrap_or(0)
        };
        account.insert(
            "status",
            Value::Array(arr(&[
                ("#type", Value::str("radios")),
                ("#title", t("Status", &[])),
                ("#default_value", Value::Int(status)),
                (
                    "#options",
                    Value::Array({
                        let mut o = PhpArray::new();
                        o.push(t("Blocked", &[]));
                        o.push(t("Active", &[]));
                        o
                    }),
                ),
                (
                    "#access",
                    Value::Bool(self.administer_users && (self.register || !self.is_own())),
                ),
            ])),
        );
        let mut options = PhpArray::new();
        for (id, label) in &self.roles {
            options.insert(
                id.as_str(),
                Value::str(&rupal_component::html::escape(label)),
            );
        }
        let mut default_roles = PhpArray::new();
        for r in self.account_roles() {
            default_roles.push(Value::str(&r));
        }
        let mut roles = arr(&[
            ("#type", Value::str("checkboxes")),
            ("#title", t("Roles", &[])),
            ("#default_value", Value::Array(default_roles)),
            ("#options", Value::Array(options)),
            (
                "#access",
                Value::Bool(!self.roles.is_empty() && self.administer_permissions),
            ),
        ]);
        roles.insert(
            "authenticated",
            Value::Array(arr(&[
                ("#default_value", Value::Bool(true)),
                ("#disabled", Value::Bool(true)),
            ])),
        );
        account.insert("roles", Value::Array(roles));
        account.insert(
            "notify",
            Value::Array(arr(&[
                ("#type", Value::str("checkbox")),
                ("#title", t("Notify user of new account", &[])),
                ("#access", Value::Bool(self.admin_create())),
            ])),
        );
        set(&mut form, "account", Value::Array(account));
        // The language settings: a container (monolingual site) with a
        // `language_select` that renders nothing without the language
        // module.
        let mut language = arr(&[
            ("#type", Value::str("container")),
            ("#title", t("Language settings", &[])),
            ("#open", Value::Bool(true)),
            // Not for visitors who register.
            ("#access", Value::Bool(!self.self_register())),
        ]);
        language.insert(
            "preferred_langcode",
            Value::Array(arr(&[
                ("#type", Value::str("language_select")),
                ("#title", t("Site language", &[])),
                ("#languages", Value::Int(1)),
                (
                    "#default_value",
                    Value::str(&if self.register {
                        self.default_langcode.clone()
                    } else {
                        self.text("preferred_langcode")
                    }),
                ),
                (
                    "#description",
                    t("This account's preferred language for emails.", &[]),
                ),
            ])),
        );
        language.insert(
            "preferred_admin_langcode",
            Value::Array(arr(&[
                ("#type", Value::str("language_select")),
                ("#title", t("Administration pages language", &[])),
                ("#languages", Value::Int(1)),
                (
                    "#default_value",
                    if self.register {
                        Value::str(&self.default_langcode)
                    } else {
                        match self.account.get_value("preferred_admin_langcode", "value") {
                            Some(v) => v.to_php_string().map_or(Value::Null, |s| Value::str(&s)),
                            None => Value::Null,
                        }
                    },
                ),
                ("#access", Value::Bool(false)),
                ("#empty_option", t("- No preference -", &[])),
                ("#empty_value", Value::str("")),
            ])),
        );
        set(&mut form, "language", Value::Array(language));
        let mut timezone = arr(&[
            ("#type", Value::str("details")),
            ("#title", t("Locale settings", &[])),
            ("#open", Value::Bool(true)),
            ("#weight", Value::Int(6)),
            (
                "#access",
                Value::Bool(
                    self.timezone_configurable
                        && !(self.self_register() && self.timezone_user_default != TIMEZONE_SELECT),
                ),
            ),
        ]);
        let tz = if self.register {
            String::new()
        } else {
            self.text("timezone")
        };
        let mut select = arr(&[
            ("#type", Value::str("select")),
            ("#title", t("Time zone", &[])),
            (
                "#default_value",
                Value::str(if tz.is_empty() {
                    &self.timezone_default
                } else {
                    &tz
                }),
            ),
            (
                "#options",
                Value::Array(timezone_options(!self.same_user())),
            ),
            (
                "#description",
                t(
                    "Select the desired local time and time zone. Dates and times throughout this site will be displayed using this time zone.",
                    &[],
                ),
            ),
        ]);
        if tz.is_empty() && self.same_user() && !self.input_has_timezone {
            timezone.insert(
                "#attached",
                Value::Array(arr(&[(
                    "library",
                    php::list(&[rupal_template::library_map::core::DRUPAL_TIMEZONE]),
                )])),
            );
            select.insert(
                "#attributes",
                Value::Array(arr(&[("class", php::list(&["timezone-detect"]))])),
            );
        }
        timezone.insert("timezone", Value::Array(select));
        set(&mut form, "timezone", Value::Array(timezone));
        // ContentEntityForm::form().
        if self.register {
            let mut builders = php::arr(&form, "#entity_builders");
            builders.insert("sync_user_langcode", Value::str("::syncUserLangcode"));
            set(&mut form, "#entity_builders", Value::Array(builders));
        }
        if !form.contains_key("advanced") {
            set(
                &mut form,
                "advanced",
                Value::Array(arr(&[
                    ("#type", Value::str("vertical_tabs")),
                    ("#weight", Value::Int(99)),
                ])),
            );
        }
        if !form.contains_key("#parents") {
            set(&mut form, "#parents", Value::Array(PhpArray::new()));
        }
        if let Some(p) = &self.picture {
            set(
                &mut form,
                "user_picture",
                Value::Array(picture_widget(p, &self.picture_state)),
            );
            // ManagedFileElementHelper::saveFileUploads(): the violations of
            // a refused upload are the element's error (set while the value
            // callback runs, so also for the Upload and Remove buttons).
            if let Some(name) = &self.picture_state.refused_upload {
                let items: String = self
                    .picture_state
                    .upload_errors
                    .iter()
                    .map(|e| format!("<li>{e}</li>"))
                    .collect();
                let message = format!(
                    "The specified file <em class=\"placeholder\">{}</em> could not be uploaded.<div class=\"item-list\"><ul>{items}</ul></div>",
                    rupal_component::html::escape(name)
                );
                let _ = state.set_error_by_name(
                    "user_picture][0",
                    rupal_render::markup::markup_value(&message),
                );
            }
        }
        rupal_entity_form::add_update_form_langcode(&mut form);
        state.set("user_pass_reset", Value::Bool(self.user_pass_reset));
        form
    }

    /// `ProfileForm::actions()` through `EntityForm::actionsElement()`.
    fn actions(&self) -> PhpArray {
        let mut actions = PhpArray::new();
        actions.insert(
            "submit",
            Value::Array(arr(&[
                ("#type", Value::str("submit")),
                (
                    "#value",
                    t(
                        if self.register {
                            "Create new account"
                        } else {
                            "Save"
                        },
                        &[],
                    ),
                ),
                ("#submit", php::list(&["::submitForm", "::save"])),
            ])),
        );
        if self.register {
            return rupal_entity_form::actions_element(actions);
        }
        let uid = self.uid();
        let url = rupal_routing::Url::from_route(
            "entity.user.cancel_form",
            arr(&[("user", Value::Int(i64::try_from(uid).unwrap_or(0)))]),
            arr(&[("language", Value::str(&self.default_langcode))]),
        );
        actions.insert(
            "delete",
            Value::Array(arr(&[
                ("#type", Value::str("link")),
                ("#title", t("Cancel account", &[])),
                (
                    "#access",
                    Value::Bool(uid > 1 && self.administer_users && !self.is_own()),
                ),
                (
                    "#attributes",
                    Value::Array(arr(&[("class", php::list(&["button", "button--danger"]))])),
                ),
                ("#url", rupal_theme::values::url_value(&url)),
            ])),
        );
        // EntityForm::actionsElement(): `delete` last and `danger`, `submit`
        // primary, the weights 5 and 10.
        rupal_entity_form::actions_element(actions)
    }

    /// `AccountForm::buildEntity()` with `ContentEntityForm::buildEntity()`:
    /// the user with the submitted values (the password still plain).
    fn build_entity(&self, state: &FormState) -> (ContentEntity, String) {
        let mut account = self.account.clone();
        let text = |k: &str| state.get_value(k).map(php::to_str);
        let one = |v: DbValue| vec![vec![("value".to_owned(), v)]];
        if (self.register || self.administer_users || (self.is_own() && self.change_own_username))
            && let Some(name) = text("name")
        {
            account.set("name", one(DbValue::Str(name)));
        }
        if let Some(mail) = text("mail") {
            account.set("mail", one(DbValue::Str(mail)));
        }
        if self.administer_users
            && (self.register || !self.is_own())
            && let Some(status) = text("status")
        {
            account.set(
                "status",
                one(DbValue::Int(status.trim().parse().unwrap_or(0))),
            );
        }
        if self.self_register() {
            // The `status` element is not accessible: its default value
            // (`register` is `visitors`) is copied to the entity.
            account.set(
                "status",
                one(DbValue::Int(i64::from(
                    self.register_mode == RegisterMode::Visitors,
                ))),
            );
        }
        if !self.roles.is_empty()
            && self.administer_permissions
            && let Some(Value::Array(roles)) = state.get_value("roles")
        {
            let items = roles
                .iter()
                .filter(|(_, v)| !rupal_render::markup::php_empty(v))
                .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
                .filter(|r| r != "authenticated" && r != "anonymous")
                .map(|r| vec![("target_id".to_owned(), DbValue::Str(r))])
                .collect();
            account.set("roles", items);
        }
        // copyFormValuesToEntity(): the value of an inaccessible element is
        // its default (the site's time zone for a visitor who registers).
        if (self.timezone_configurable || self.self_register())
            && let Some(tz) = text("timezone")
        {
            account.set("timezone", one(DbValue::Str(tz)));
        }
        if self.picture.is_some() {
            // The widget value (ImageWidget::massageFormValues()); alt and
            // title fields are off; ImageItem::preSave() sets the size.
            let items = self
                .picture_state
                .file
                .iter()
                .map(|f| {
                    let (w, h) = self.picture_state.dimensions.unwrap_or((0, 0));
                    let dim = |n: u32| {
                        if n == 0 {
                            DbValue::Null
                        } else {
                            DbValue::Int(i64::from(n))
                        }
                    };
                    vec![
                        ("target_id".to_owned(), DbValue::Int(f.fid)),
                        ("alt".to_owned(), DbValue::Str(String::new())),
                        ("title".to_owned(), DbValue::Str(String::new())),
                        ("width".to_owned(), dim(w)),
                        ("height".to_owned(), dim(h)),
                    ]
                })
                .collect();
            account.set("user_picture", items);
        }
        let pass = state
            .get_value("pass")
            .map(php::to_str)
            .unwrap_or_default()
            .trim()
            .to_owned();
        (account, pass)
    }

    fn current_pass_ok(&self, state: &FormState) -> bool {
        let current = state
            .get_value("current_pass")
            .map(php::to_str)
            .unwrap_or_default();
        let current = current.trim();
        let stored = self.text("pass");
        !current.is_empty()
            && !stored.is_empty()
            && rupal_password::PhpPassword::default().check(current.as_bytes(), &stored)
    }

    async fn save(&self, state: &mut FormState, ctx: &FormContext) -> rupal_form::Result<()> {
        let (mut account, mut pass) = self.build_entity(state);
        if self.self_register() && self.verify_mail {
            // RegisterForm::submitForm(): `password_generator` for a visitor
            // who verifies the email address.
            pass = rupal_password::generate_password(10);
        }
        if self.register {
            // RegisterForm::submitForm(): init = mail; syncUserLangcode().
            let mail = account
                .get_value("mail", "value")
                .cloned()
                .unwrap_or(DbValue::Str(String::new()));
            account.set("init", vec![vec![("value".to_owned(), mail)]]);
            account.set(
                "langcode",
                vec![vec![(
                    "value".to_owned(),
                    DbValue::Str(self.default_langcode.clone()),
                )]],
            );
            for field in ["preferred_langcode", "preferred_admin_langcode"] {
                account.set(
                    field,
                    vec![vec![(
                        "value".to_owned(),
                        DbValue::Str(self.default_langcode.clone()),
                    )]],
                );
            }
            if self.admin_create() {
                account.set("status", vec![vec![("value".to_owned(), DbValue::Int(1))]]);
                if let Some(status) = state.get_value("status").map(php::to_str) {
                    account.set(
                        "status",
                        vec![vec![(
                            "value".to_owned(),
                            DbValue::Int(status.trim().parse().unwrap_or(0)),
                        )]],
                    );
                }
            }
        }
        let uid = self.uid();
        let original_pass = self.text("pass");
        let pass_changed = !pass.is_empty();
        if pass_changed {
            // PasswordItem::preSave(): hash a new plain password.
            let hash = rupal_password::PhpPassword::default()
                .hash(pass.as_bytes())
                .map_err(form_err)?;
            account.set("pass", vec![vec![("value".to_owned(), DbValue::Str(hash))]]);
        } else {
            account.set(
                "pass",
                vec![vec![(
                    "value".to_owned(),
                    DbValue::Str(original_pass.clone()),
                )]],
            );
        }
        let t = account.entity_type();
        let storage = SqlContentEntityStorage::new(&self.services.conn, t)
            .await
            .map_err(form_err)?;
        let save_ctx = SaveContext {
            time: self.services.time.as_ref(),
            current_user: i64::try_from(self.current_uid).unwrap_or(0),
            default_langcode: &self.default_langcode,
        };
        let saved = storage
            .save(&mut account, &save_ctx)
            .await
            .map_err(form_err)?;
        if self.register {
            return self.after_register(state, ctx, &account, saved).await;
        }
        // ProfileForm::submitForm(): the reset token is used up.
        self.services
            .session
            .remove(&crate::reset::session_token_key(uid));
        // User::postSave(): a new password ends the user's other sessions.
        if pass_changed {
            self.services.sessions.delete_all(uid).await;
            if self.is_own() {
                self.services
                    .sessions
                    .regenerate(&self.services.session)
                    .await;
            }
            let flood = rupal_keyvalue::DatabaseFlood::new(
                Arc::clone(&self.services.conn),
                Arc::clone(&self.services.time),
            );
            let _ = flood
                .clear_by_prefix("user.failed_login_user", &uid.to_string())
                .await;
        }
        state.set_value("uid", Value::Int(i64::try_from(uid).unwrap_or(0)));
        ctx.messenger
            .add_message(t_status("The changes have been saved."), "status");
        Ok(())
    }
}

/// `UserThemeHooks::processPasswordConfirm()` (a `#process` callback that
/// the user module adds to `password_confirm`): the password settings for
/// `user/drupal.user`.
pub fn register_password_confirm_process(
    fctx: &mut FormContext,
    password_strength: bool,
    current_name: &str,
) {
    let mut settings = arr(&[
        ("confirmTitle", t("Passwords match:", &[])),
        ("confirmSuccess", t("yes", &[])),
        ("confirmFailure", t("no", &[])),
        ("showStrengthIndicator", Value::Bool(false)),
    ]);
    if password_strength {
        settings.insert("showStrengthIndicator", Value::Bool(true));
        for (k, v) in [
            ("strengthTitle", "Password strength:"),
            (
                "hasWeaknesses",
                "Recommendations to make your password stronger:",
            ),
            ("tooShort", "Make it at least 12 characters"),
            ("addLowerCase", "Add lowercase letters"),
            ("addUpperCase", "Add uppercase letters"),
            ("addNumbers", "Add numbers"),
            ("addPunctuation", "Add punctuation"),
            ("sameAsUsername", "Make it different from your username"),
            ("weak", "Weak"),
            ("fair", "Fair"),
            ("good", "Good"),
            ("strong", "Strong"),
        ] {
            settings.insert(k, t(v, &[]));
        }
        settings.insert("username", Value::str(current_name));
    }
    let mut callbacks = (*fctx.callbacks).clone();
    callbacks.process(
        "Drupal\\user\\Hook\\UserThemeHooks:processPasswordConfirm",
        move |mut el, _, _| {
            let attached = php::arr_mut(&mut el, "#attached");
            php::push(attached, "library", Value::str("user/drupal.user"));
            php::arr_mut(attached, "drupalSettings")
                .insert("password", Value::Array(settings.clone()));
            Ok(el)
        },
    );
    fctx.callbacks = Arc::new(callbacks);
}

/// `hash_equals()`: compares in constant time for equal lengths.
fn hash_equals(known: &[u8], user: &[u8]) -> bool {
    known.len() == user.len()
        && known
            .iter()
            .zip(user)
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

impl UserForm {
    /// `RegisterForm::save()` after `$account->save()` (admin, no notify).
    async fn after_register(
        &self,
        state: &mut FormState,
        ctx: &FormContext,
        account: &ContentEntity,
        uid: i64,
    ) -> rupal_form::Result<()> {
        let value = |f: &str| {
            account
                .get_value(f, "value")
                .and_then(DbValue::to_php_string)
                .unwrap_or_default()
        };
        state.set_value("uid", Value::Int(uid));
        crate::log::info(
            &self.services,
            &self.log,
            self.current_uid,
            "New user: %name %email.",
            &[
                ("%name", value("name")),
                ("%email", format!("<{}>", value("mail"))),
            ],
        )
        .await;
        let admin = self.admin_create();
        let notify = admin
            && state
                .get_value("notify")
                .is_some_and(|v| !rupal_render::markup::php_empty(v));
        let active = account
            .get_value("status", "value")
            .and_then(DbValue::as_i64)
            .is_some_and(|s| s != 0);
        let uid_u = u64::try_from(uid).unwrap_or(0);
        let name = value("name");
        let url = format!("/user/{uid}");
        let mailer = self
            .mailer
            .as_ref()
            .ok_or_else(|| form_err("no user mailer"))?;
        if admin && !notify {
            // A new administrative account without notification.
            ctx.messenger.add_message(
                t(
                    "Created a new user account for <a href=\":url\">%name</a>. No email has been sent.",
                    &[(":url", Value::str(&url)), ("%name", Value::str(&name))],
                ),
                "status",
            );
        } else if !admin && !self.verify_mail && active {
            // No email verification required: the visitor is logged in.
            let _ = mailer.send("register_no_approval_required", uid_u).await;
            self.finalize_login(uid_u, &name).await?;
            ctx.messenger.add_message(
                t("Registration successful. You are now logged in.", &[]),
                "status",
            );
            state.set_redirect("<front>", PhpArray::new());
        } else if active || notify {
            // No administrator approval required.
            if notify && value("mail").is_empty() {
                ctx.messenger.add_message(
                    t(
                        "The new user <a href=\":url\">%name</a> was created without an email address, so no welcome message was sent.",
                        &[(":url", Value::str(&url)), ("%name", Value::str(&name))],
                    ),
                    "status",
                );
            } else if notify {
                let sent = mailer.send("register_admin_created", uid_u).await;
                if crate::mail::was_sent(&sent) {
                    ctx.messenger.add_message(
                        t(
                            "A welcome message with further instructions has been emailed to the new user <a href=\":url\">%name</a>.",
                            &[(":url", Value::str(&url)), ("%name", Value::str(&name))],
                        ),
                        "status",
                    );
                }
            } else {
                let sent = mailer.send("register_no_approval_required", uid_u).await;
                if crate::mail::was_sent(&sent) {
                    ctx.messenger.add_message(
                        t(
                            "A welcome message with further instructions has been sent to your email address.",
                            &[],
                        ),
                        "status",
                    );
                    state.set_redirect("<front>", PhpArray::new());
                }
            }
        } else {
            // Administrator approval required.
            let _ = mailer.send_register_pending_approval(uid_u).await;
            ctx.messenger.add_message(
                t(
                    "Thank you for applying for an account. Your account is currently pending approval by the site administrator.<br />In the meantime, a welcome message with further instructions has been sent to your email address.",
                    &[],
                ),
                "status",
            );
            state.set_redirect("<front>", PhpArray::new());
        }
        Ok(())
    }

    /// `LoginFinalizer::finalizeLogin()` for the new account: the log entry
    /// (as the new user), the session migrated to user `uid`. The last
    /// login time and `check_logged_in` follow in the controller
    /// (`finalize_login_extras()`).
    async fn finalize_login(&self, uid: u64, name: &str) -> rupal_form::Result<()> {
        let auth = rupal_session::auth::UserAuthentication::new(
            Arc::clone(&self.services.conn),
            Arc::new(rupal_password::PhpPassword::default()),
        );
        let account = auth
            .load(uid)
            .await
            .map_err(form_err)?
            .ok_or_else(|| form_err(format!("user {uid} vanished")))?;
        crate::log::info(
            &self.services,
            &self.log,
            uid,
            "Session opened for %name.",
            &[("%name", name.to_owned())],
        )
        .await;
        rupal_session::auth::finalize_login(
            &self.services.sessions,
            &self.services.session,
            &account,
        )
        .await;
        Ok(())
    }
}

fn t_status(s: &str) -> Value {
    t(s, &[])
}

/// The `#process` callback of the picture widget: the IDs that
/// `ManagedFile::processManagedFile()` makes.
const PICTURE_PROCESS: &str = "Drupal\\user\\rupal::pictureWidgetProcess";
/// The `#after_build` callback of the picture widget: the markup with the
/// IDs and the `#ajax` settings of the visible button.
const PICTURE_AFTER_BUILD: &str = "Drupal\\user\\rupal::pictureWidgetAfterBuild";
/// `ManagedFile::uploadAjaxCallback()` (the buttons' `#ajax['callback']`).
const UPLOAD_AJAX_CALLBACK: &str = "Drupal\\file\\Element\\ManagedFile::uploadAjaxCallback";

/// The `#ajax` of a `managed_file` button before the wrapper ID is known
/// (`processManagedFile()`: the remove button has effect `none`).
fn managed_file_ajax(effect: &str) -> Value {
    let mut query = PhpArray::new();
    query.insert("element_parents", Value::str("user_picture/widget/0"));
    Value::Array(arr(&[
        (
            "callback",
            php::list(&["Drupal\\file\\Element\\ManagedFile", "uploadAjaxCallback"]),
        ),
        (
            "options",
            Value::Array(arr(&[("query", Value::Array(query))])),
        ),
        ("wrapper", Value::Null),
        ("effect", Value::str(effect)),
        (
            "progress",
            Value::Array(arr(&[
                ("type", Value::str("throbber")),
                ("message", Value::Null),
            ])),
        ),
    ]))
}

/// The `image_image` widget of the `user_picture` field: the markup of `rupal_module_image::widget` for the empty widget or
/// the widget with one file (filled in by the `#after_build` callback with
/// the IDs of the build, random in an AJAX request), the `managed_file`
/// buttons as submit elements that are not printed (so that the form API
/// finds the triggering element, its `#limit_validation_errors`, its
/// `#submit` and its `#ajax` callback), and a hidden `file` element so that
/// the form gets `enctype="multipart/form-data"` like PHP. The visible
/// button's `#ajax` settings (`drupalSettings.ajax`)
/// are attached to the widget markup.
fn picture_widget(p: &PictureField, _state: &PictureState) -> PhpArray {
    let button = |name: &str, value: &str, effect: &str| {
        Value::Array(arr(&[
            ("#type", Value::str("submit")),
            ("#name", Value::str(name)),
            ("#value", Value::str(value)),
            ("#validate", Value::Array(PhpArray::new())),
            ("#submit", php::list(&[MANAGED_FILE_SUBMIT])),
            (
                "#limit_validation_errors",
                Value::Array(arr(&[("0", php::list(&["user_picture", "0"]))])),
            ),
            ("#ajax", managed_file_ajax(effect)),
            ("#printed", Value::Bool(true)),
        ]))
    };
    arr(&[
        ("#type", Value::str("container")),
        ("#parents", php::list(&["user_picture_wrapper"])),
        (
            "#attributes",
            Value::Array(arr(&[(
                "class",
                php::list(&[
                    "field--type-image",
                    "field--name-user-picture",
                    "field--widget-image-image",
                ]),
            )])),
        ),
        ("#weight", Value::Int(p.weight)),
        ("#access", Value::Bool(true)),
        (
            "#process",
            php::list(&[
                "Drupal\\Core\\Render\\Element\\Container::processGroup",
                "Drupal\\Core\\Render\\Element\\Container::processContainer",
                PICTURE_PROCESS,
            ]),
        ),
        ("#after_build", php::list(&[PICTURE_AFTER_BUILD])),
        ("widget", Value::Array(PhpArray::new())),
        (
            "user_picture_0_upload_button",
            button("user_picture_0_upload_button", "Upload", "fade"),
        ),
        (
            "user_picture_0_remove_button",
            button("user_picture_0_remove_button", "Remove", "none"),
        ),
        (
            "rupal_enctype",
            Value::Array(arr(&[
                ("#type", Value::str("file")),
                ("#access", Value::Bool(false)),
            ])),
        ),
    ])
}

/// Registers the picture widget's `#process` and `#after_build` callbacks
/// for this request's widget state.
fn register_picture_callbacks(
    callbacks: &mut rupal_form::FormCallbacks,
    p: &PictureField,
    state: &PictureState,
) {
    callbacks.process(PICTURE_PROCESS, |mut el, _state, build| {
        // processManagedFile(): the element's #id (doBuildForm), the AJAX
        // wrapper, the upload input.
        let ids = arr(&[
            (
                "element",
                Value::str(&build.ids.get_unique_id("edit-user_picture-0")),
            ),
            (
                "wrapper",
                Value::str(&build.ids.get_unique_id("ajax-wrapper")),
            ),
            (
                "upload",
                Value::str(&build.ids.get_unique_id("edit-user_picture-0-upload")),
            ),
        ]);
        for b in [
            "user_picture_0_upload_button",
            "user_picture_0_remove_button",
        ] {
            if let Some(Value::Array(button)) = el.get_mut(b)
                && let Some(Value::Array(ajax)) = button.get_mut("#ajax")
            {
                ajax.insert(
                    "wrapper",
                    ids.get("wrapper").cloned().unwrap_or(Value::Null),
                );
            }
        }
        set(&mut el, "#rupal_widget_ids", Value::Array(ids));
        Ok(el)
    });
    let p = p.clone();
    let state = state.clone();
    callbacks.process(PICTURE_AFTER_BUILD, move |mut el, _form_state, _build| {
        let ids = php::arr(&el, "#rupal_widget_ids");
        let child_id = |key: &str| php::str_of(&php::arr(&el, key), "#id");
        let widget_ids = rupal_module_image::widget::WidgetIds {
            element: php::str_of(&ids, "element"),
            wrapper: php::str_of(&ids, "wrapper"),
            upload: php::str_of(&ids, "upload"),
            upload_button: child_id("user_picture_0_upload_button"),
            remove_button: child_id("user_picture_0_remove_button"),
        };
        let field = rupal_module_image::widget::WidgetField {
            name: "user_picture".into(),
            label: p.label.clone(),
            description: p.description.clone(),
            extensions: p.extensions.clone(),
            limit: state.limit.clone(),
            // load_picture() refuses required pictures and alt/title fields.
            required: false,
            alt_field: false,
        };
        let markup = rupal_module_image::widget::markup(&field, state.file.as_ref(), &widget_ids);
        // ManagedFile::getInfo() attaches `file/drupal.file`; the visible
        // button (preRenderManagedFile() hides the other one) brings its
        // `#ajax` settings; processManagedFile() adds the allowed extensions
        // of the upload input (only rendered without a file).
        let visible = if state.file.is_some() {
            "user_picture_0_remove_button"
        } else {
            "user_picture_0_upload_button"
        };
        let button_attached = php::arr(&php::arr(&el, visible), "#attached");
        let mut attached = arr(&[("library", php::list(&["file/drupal.file"]))]);
        attached = rupal_render::metadata::merge_attachments(&attached, &button_attached);
        if state.file.is_none() {
            let list: Vec<&str> = p.extensions.split(' ').filter(|e| !e.is_empty()).collect();
            let elements = arr(&[(
                &format!("#{}", widget_ids.upload) as &str,
                Value::str(&list.join(",")),
            )]);
            let file = arr(&[("elements", Value::Array(elements))]);
            let extra = arr(&[(
                "drupalSettings",
                Value::Array(arr(&[("file", Value::Array(file))])),
            )]);
            attached = rupal_render::metadata::merge_attachments(&attached, &extra);
        }
        set(
            &mut el,
            "widget",
            Value::Array(arr(&[
                ("#markup", rupal_render::markup::markup_value(&markup)),
                ("#attached", Value::Array(attached)),
            ])),
        );
        Ok(el)
    });
}

#[async_trait]
impl FormInterface for UserForm {
    fn form_id(&self) -> String {
        if self.register {
            "user_register_form".into()
        } else {
            "user_form".into()
        }
    }

    fn base_form_id(&self) -> Option<String> {
        self.register.then(|| "user_form".into())
    }

    async fn build_form(
        &self,
        form: PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        let mut form = self.form(form, state);
        set(&mut form, "actions", Value::Array(self.actions()));
        Ok(form)
    }

    async fn validate_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        // ContentEntityForm::validateForm(): the user entity's constraints
        // on the account fields (AccountForm::flagViolations()).
        let (account, pass) = self.build_entity(state);
        let uid = i64::try_from(self.uid()).unwrap_or(0);
        let conn = &self.services.conn;
        let name = account
            .get_value("name", "value")
            .and_then(DbValue::to_php_string)
            .unwrap_or_default();
        let mail = account
            .get_value("mail", "value")
            .and_then(DbValue::to_php_string)
            .unwrap_or_default();
        // ProtectedUserFieldConstraint (own account, not from a reset link).
        if self.is_own() && !self.user_pass_reset {
            let mail_changed = mail != self.text("mail");
            if (mail_changed || !pass.is_empty()) && !self.current_pass_ok(state) {
                for (changed, field, label) in [
                    (!pass.is_empty(), "pass", "Password"),
                    (mail_changed, "mail", "Email"),
                ] {
                    if changed {
                        state.set_error_by_name(
                            field,
                            t(
                                "Your current password is missing or incorrect; it's required to change the %name.",
                                &[("%name", Value::str(label))],
                            ),
                        )?;
                    }
                }
            }
        }
        for message in rupal_form::user::validate_name(&name) {
            state.set_error_by_name("name", Value::str(&message))?;
        }
        let name_taken = !name.is_empty()
            && !conn
                .fetch_all(
                    "SELECT [uid] FROM {users_field_data} WHERE [uid] <> :uid AND LOWER([name]) = LOWER(:name)",
                    &rupal_database::args![":uid" => uid, ":name" => name.clone()],
                )
                .await
                .map_err(form_err)?
                .is_empty();
        if name_taken {
            state.set_error_by_name(
                "name",
                t(
                    "The username %value is already taken.",
                    &[("%value", Value::str(&name))],
                ),
            )?;
        }
        let mail_taken = !mail.is_empty()
            && !conn
                .fetch_all(
                    "SELECT [uid] FROM {users_field_data} WHERE [uid] <> :uid AND LOWER([mail]) = LOWER(:mail)",
                    &rupal_database::args![":uid" => uid, ":mail" => mail.clone()],
                )
                .await
                .map_err(form_err)?
                .is_empty();
        if mail_taken {
            state.set_error_by_name(
                "mail",
                t(
                    "The email address %value is already taken.",
                    &[("%value", Value::str(&mail))],
                ),
            )?;
        }
        // The `AllowedValues` constraint of `timezone`
        // (User::getAllowedTimezones()): a site whose default time zone is a
        // link such as `Etc/UTC` refuses registrations, like PHP.
        let timezone = account
            .get_value("timezone", "value")
            .and_then(DbValue::to_php_string)
            .unwrap_or_default();
        if self.register
            && !timezone.is_empty()
            && !rupal_entity::validation::allowed_timezones()
                .iter()
                .any(|z| z.as_str() == Some(timezone.as_str()))
        {
            state.set_error_by_name(
                "timezone",
                t("The value you selected is not a valid choice.", &[]),
            )?;
        }
        Ok(())
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        Ok(())
    }

    async fn call_method(
        &self,
        method: &str,
        form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        match method {
            "validateForm" => self.validate_form(form, state, ctx).await,
            "submitForm" => Ok(()),
            "save" => self.save(state, ctx).await,
            other => Err(rupal_form::FormError::UnknownCallback(format!("::{other}"))),
        }
    }
}

/// `entity_form.user.default` (`entity.user.edit_form`).
#[plugin(Controller, id = "entity_form.user.default", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.user.default"),
})]
#[derive(Debug)]
pub struct UserEditController;

impl CreatePlugin<Controller> for UserEditController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for UserEditController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "entity.user.edit_form without a request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move { edit_page(ctx, request, false).await })
    }
}

/// `entity_form.user.register` (`user.admin_create`, `/admin/people/create`).
#[plugin(Controller, id = "entity_form.user.register", definition = ControllerDefinition {
    callable: Cow::Borrowed("entity_form.user.register"),
})]
#[derive(Debug)]
pub struct UserRegisterController;

impl CreatePlugin<Controller> for UserRegisterController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for UserRegisterController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "user.admin_create without a request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        // `user.admin_create` and `user.register` (visitors: the route's
        // `_access_user_register` checked `user.settings:register`).
        Box::pin(async move { edit_page(ctx, request, true).await })
    }
}

async fn load_roles(conn: &rupal_database::Connection) -> Result<Vec<(String, String)>, PageError> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let names = storage.list_all("", "user.role.").await.map_err(setup)?;
    let mut roles: Vec<(i64, String, String)> = Vec::new();
    for (_, data) in storage.read_multiple("", &names).await.map_err(setup)? {
        let Value::Array(data) = data else { continue };
        let id = data.get("id").map(php::to_str).unwrap_or_default();
        if id == "anonymous" {
            continue;
        }
        let weight = data
            .get("weight")
            .map(|w| rupal_render::markup::php_number(w) as i64)
            .unwrap_or(0);
        let label = data.get("label").map(php::to_str).unwrap_or_default();
        roles.push((weight, id, label));
    }
    roles.sort_by_key(|r| r.0);
    Ok(roles
        .into_iter()
        .map(|(_, id, label)| (id, label))
        .collect())
}

async fn load_picture(
    conn: &rupal_database::Connection,
) -> Result<Option<PictureField>, PageError> {
    let storage = rupal_config::DatabaseStorage::cached(conn);
    let Some(Value::Array(display)) = storage
        .read("", "core.entity_form_display.user.user.default")
        .await
        .map_err(setup)?
    else {
        return Ok(None);
    };
    let Some(Value::Array(component)) = display
        .get("content")
        .and_then(Value::as_array)
        .and_then(|c| c.get("user_picture"))
        .cloned()
    else {
        return Ok(None);
    };
    if component.get("type").map(php::to_str).as_deref() != Some("image_image") {
        return Err(PageError::NotImplemented(
            "user_picture widget other than image_image".into(),
        ));
    }
    let Some(Value::Array(field)) = storage
        .read("", "field.field.user.user.user_picture")
        .await
        .map_err(setup)?
    else {
        return Ok(None);
    };
    let settings = field
        .get("settings")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    // The stand-in covers the defaults of the standard profile only.
    let plain = |k: &str| settings.get(k).is_none_or(rupal_render::markup::php_empty);
    if !(plain("max_filesize")
        && plain("max_resolution")
        && plain("min_resolution")
        && plain("alt_field")
        && plain("title_field"))
        || field
            .get("required")
            .is_some_and(|r| !rupal_render::markup::php_empty(r))
    {
        return Err(PageError::NotImplemented(
            "user_picture widget with size, resolution, alt or title settings".into(),
        ));
    }
    Ok(Some(PictureField {
        label: field.get("label").map(php::to_str).unwrap_or_default(),
        description: field
            .get("description")
            .map(php::to_str)
            .unwrap_or_default(),
        extensions: settings
            .get("file_extensions")
            .map(php::to_str)
            .unwrap_or_default(),
        weight: component
            .get("weight")
            .map(|w| rupal_render::markup::php_number(w) as i64)
            .unwrap_or(0),
        file_directory: settings
            .get("file_directory")
            .map(php::to_str)
            .unwrap_or_default(),
        preview_style: component
            .get("settings")
            .and_then(Value::as_array)
            .and_then(|s| s.get("preview_image_style"))
            .map(php::to_str)
            .unwrap_or_default(),
        uri_scheme: match storage
            .read("", "field.storage.user.user_picture")
            .await
            .map_err(setup)?
        {
            Some(Value::Array(st)) => st
                .get("settings")
                .and_then(Value::as_array)
                .and_then(|s| s.get("uri_scheme"))
                .map(php::to_str)
                .unwrap_or_else(|| "public".into()),
            _ => "public".into(),
        },
    }))
}

/// The `user_picture` widget value of this request:
/// `ManagedFile::valueCallback()` (every upload of a submitted form is
/// saved as a temporary file) and `ManagedFile::submit()` for the Remove
/// button, then the widget data of the file.
async fn picture_state(
    ctx: &PageContext,
    req: &ControllerRequest,
    p: &PictureField,
    account: &ContentEntity,
    form_id: &str,
    timezone: &str,
) -> Result<PictureState, PageError> {
    let settings = &req.services.settings;
    let limits = settings.upload_limits;
    let mut out = PictureState {
        limit: rupal_file::upload::format_size(limits.upload_max_size() as f64),
        ..PictureState::default()
    };
    if p.uri_scheme != "public" {
        return Err(PageError::NotImplemented(format!(
            "user_picture with uri_scheme {}",
            p.uri_scheme
        )));
    }
    let wrappers = Arc::new(
        rupal_file::stream_wrapper::StreamWrapperManager::from_settings(
            settings,
            ctx.site_root.clone(),
        ),
    );
    let fs = rupal_file::file_system::FileSystem::new(Arc::clone(&wrappers), settings);
    let now = req.services.time.request_time();
    let directory = rupal_module_file::replace_date_tokens(&p.file_directory, now, timezone)
        .map_err(|e| PageError::NotImplemented(e.to_string()))?;
    let file_settings = |path: &[&str]| ctx.config.value("file.settings", path).cloned();
    let flag =
        |path: &[&str]| file_settings(path).is_some_and(|v| !rupal_render::markup::php_empty(&v));
    let sanitize = rupal_file::upload::SanitizeConfig {
        filename_sanitization: rupal_file::upload::FilenameSanitization {
            transliterate: flag(&["filename_sanitization", "transliterate"]),
            replace_whitespace: flag(&["filename_sanitization", "replace_whitespace"]),
            replace_non_alphanumeric: flag(&["filename_sanitization", "replace_non_alphanumeric"]),
            deduplicate_separators: flag(&["filename_sanitization", "deduplicate_separators"]),
            lowercase: flag(&["filename_sanitization", "lowercase"]),
            replacement_character: file_settings(&[
                "filename_sanitization",
                "replacement_character",
            ])
            .map(|v| php::to_str(&v))
            .unwrap_or_else(|| "-".into()),
        },
        allow_insecure_uploads: ctx
            .config
            .value("system.file", &["allow_insecure_uploads"])
            .is_some_and(|v| !rupal_render::markup::php_empty(v)),
    };
    if sanitize.filename_sanitization.transliterate {
        return Err(PageError::NotImplemented(
            "file.settings filename_sanitization.transliterate".into(),
        ));
    }
    let target = rupal_module_file::UploadTarget {
        destination: format!("{}://{}", p.uri_scheme, directory.trim_matches('/')),
        extensions: p.extensions.clone(),
        max_filesize: limits.upload_max_size(),
        is_image: true,
        sanitize,
    };
    let submitted = req.method == "POST"
        && req.post.get("form_id").map(php::to_str).as_deref() == Some(form_id);
    let input_fids = submitted.then(|| {
        req.post
            .get("user_picture")
            .and_then(Value::as_array)
            .and_then(|a| a.get(0))
            .and_then(Value::as_array)
            .and_then(|a| a.get("fids"))
            .map(php::to_str)
            .unwrap_or_default()
    });
    let default_fids: Vec<i64> = account
        .get("user_picture")
        .iter()
        .filter_map(|i| {
            i.iter()
                .find(|(k, _)| k == "target_id")
                .and_then(|(_, v)| v.to_php_string())
                .and_then(|v| v.parse().ok())
        })
        .collect();
    let request = rupal_module_file::managed::ManagedFileRequest {
        parents_prefix: "user_picture_0",
        input_fids: input_fids.as_deref(),
        default_fids,
        // The button's own field (no JavaScript) or ajax.js's
        // `_triggering_element_name`.
        remove_clicked: submitted
            && (req.post.contains_key("user_picture_0_remove_button")
                || req
                    .post
                    .get("_triggering_element_name")
                    .map(php::to_str)
                    .as_deref()
                    == Some("user_picture_0_remove_button")),
    };
    let upload_ctx = rupal_module_file::UploadContext {
        conn: &req.services.conn,
        fs: &fs,
        time: req.services.time.as_ref(),
        uid: i64::try_from(ctx.account.uid).unwrap_or(0),
    };
    let value = rupal_module_file::managed::resolve(&upload_ctx, &target, &request, &req.files)
        .await
        .map_err(setup)?;
    out.upload_errors = value.upload_errors;
    out.refused_upload = value.refused_upload;
    if let Some(f) = value.files.first() {
        let bytes = fs
            .realpath(&f.uri)
            .and_then(|path| std::fs::read(path).ok())
            .unwrap_or_default();
        let info = rupal_module_file::toolkit::image_info(&bytes);
        out.dimensions = info.map(|i| (i.width, i.height));
        let url_ctx = rupal_file::stream_wrapper::UrlContext::new("http://localhost");
        let url = rupal_file::url::FileUrlGenerator::new(&wrappers, &url_ctx)
            .generate_string(&f.uri)
            .map_err(setup)?;
        let style = rupal_module_image::style(ctx, &p.preview_style)
            .ok_or_else(|| PageError::NotImplemented(format!("image style {}", p.preview_style)))?;
        let mut dims = (
            info.map(|i| i64::from(i.width)),
            info.map(|i| i64::from(i.height)),
        );
        style.transform_dimensions(&mut dims);
        out.file = Some(rupal_module_image::widget::WidgetFile {
            fid: f.fid,
            filename: f.filename.clone(),
            url,
            mime: f.filemime.clone(),
            icon_class: rupal_module_file::icon_class(&f.filemime).into(),
            size: rupal_file::upload::format_size(f.filesize as f64),
            preview: (
                p.preview_style.clone(),
                style.build_url(&f.uri, &ctx.config.private_key, &ctx.config.hash_salt),
                dims.0.unwrap_or(0),
                dims.1.unwrap_or(0),
            ),
        });
    }
    Ok(out)
}

/// `FormAjaxSubscriber::onException()` and `FormAjaxResponseBuilder` for the
/// picture widget's buttons: `ManagedFile::uploadAjaxCallback()` replaces
/// the AJAX wrapper with the widget of the rebuilt form.
async fn picture_ajax(form: &UserForm, fctx: FormContext) -> Result<ControllerResponse, PageError> {
    if !form.picture_state.upload_errors.is_empty() {
        return Err(PageError::NotImplemented(
            "status messages of a refused AJAX upload".into(),
        ));
    }
    let mut builder = rupal_form::FormBuilder::new(fctx);
    let mut state = FormState::new();
    set(&mut state.build_info, "args", Value::Array(PhpArray::new()));
    let built = builder
        .build_form_ajax(form, &mut state)
        .await
        .map_err(|e| match e {
            rupal_form::FormError::NotImplemented(m) => PageError::NotImplemented(m),
            other => PageError::Setup(format!("form: {other}")),
        })?;
    let rupal_form::AjaxBuildResult::Ajax(built) = built else {
        return Err(PageError::NotImplemented(
            "ajax_form request that is not an AJAX submission of the user form".into(),
        ));
    };
    if rupal_form::ajax::triggering_callback(&state).as_deref() != Some(UPLOAD_AJAX_CALLBACK) {
        return Err(PageError::NotImplemented(
            "an #ajax callback other than uploadAjaxCallback".into(),
        ));
    }
    let widget = php::arr(&php::arr(&built, "user_picture"), "widget");
    let markup = widget
        .get("#markup")
        .and_then(rupal_render::markup::value_as_markup)
        .unwrap_or_default();
    let mut response = rupal_render::ajax::AjaxResponse::new();
    response.attachments = php::arr(&widget, "#attached");
    // The status messages before the element are empty: the AJAX request
    // has no messages (a refused upload is refused above).
    response.add_command(
        rupal_render::ajax::AjaxCommand::replace(None, markup),
        false,
    );
    let old = php::str_of(&built, "#build_id_old");
    let new = php::str_of(&built, "#build_id");
    if built.contains_key("#build_id_old") && old != new {
        response.add_command(
            rupal_render::ajax::AjaxCommand::UpdateBuildId { old, new },
            true,
        );
    }
    Ok(ControllerResponse::Ajax(Box::new(response)))
}

async fn edit_page(
    ctx: &PageContext,
    req: &ControllerRequest,
    register: bool,
) -> Result<ControllerResponse, PageError> {
    let uid = if register {
        0
    } else {
        ctx.request
            .raw_parameter("user")
            .and_then(|u| u.parse::<i64>().ok())
            .ok_or_else(|| PageError::Setup("no user parameter".into()))?
    };
    // The managed_file AJAX upload and remove (`?ajax_form=1`): only the `drupal_ajax` wrapper format of ajax.js.
    let ajax_form = req.query.contains_key("ajax_form");
    if ajax_form
        && (req.method != "POST"
            || req.query.get("_wrapper_format").map(php::to_str).as_deref() != Some("drupal_ajax"))
    {
        return Err(PageError::NotImplemented(
            "ajax_form without _wrapper_format=drupal_ajax".into(),
        ));
    }
    let conn = &req.services.conn;
    let t = rupal_entity::entity_type::entity_type("user")
        .ok_or_else(|| PageError::Setup("no user entity type".into()))?;
    let storage = SqlContentEntityStorage::new(conn, t).await.map_err(setup)?;
    let account = if register {
        let save_ctx = SaveContext {
            time: req.services.time.as_ref(),
            current_user: i64::try_from(ctx.account.uid).unwrap_or(0),
            default_langcode: "en",
        };
        storage.create(&[], &save_ctx).await.map_err(setup)?
    } else {
        storage
            .load_entity(uid)
            .await
            .map_err(setup)?
            .ok_or_else(|| PageError::Setup(format!("user {uid} vanished")))?
    };
    let uid_u = u64::try_from(uid).unwrap_or(0);
    // AccountForm::form(): the pass-reset-token of the query against the
    // session value of user.reset.login.
    let user_pass_reset = req
        .query
        .get("pass-reset-token")
        .map(php::to_str)
        .filter(|t| !t.is_empty())
        .is_some_and(|token| {
            req.services
                .session
                .get(&crate::reset::session_token_key(uid_u))
                .and_then(|v| v.as_str().map(str::to_owned))
                .is_some_and(|stored| hash_equals(stored.as_bytes(), token.as_bytes()))
        });
    let has = |p: &str| ctx.account.is_admin || ctx.account.permissions.iter().any(|x| x == p);
    let current_name = crate::mail::load_token_user(conn, ctx.account.uid)
        .await
        .map_err(setup)?
        .map(|u| u.name)
        .unwrap_or_default();
    let date = |path: &[&str]| ctx.config.value("system.date", path).cloned();
    let picture = load_picture(conn).await?;
    let picture_state = match &picture {
        Some(p) => {
            let form_id = if register {
                "user_register_form"
            } else {
                "user_form"
            };
            // The request's timezone: the user's own (editing oneself) or
            // the site default.
            let timezone = account
                .get_value("timezone", "value")
                .and_then(DbValue::to_php_string)
                .filter(|t| !t.is_empty() && ctx.account.uid == uid_u)
                .unwrap_or_else(|| {
                    date(&["timezone", "default"])
                        .map(|v| php::to_str(&v))
                        .unwrap_or_else(|| "UTC".into())
                });
            picture_state(ctx, req, p, &account, form_id, &timezone).await?
        }
        None => PictureState::default(),
    };
    let form = UserForm {
        services: req.services.clone(),
        log: LogRequest::of(ctx, req),
        account,
        current_uid: ctx.account.uid,
        current_name,
        administer_users: has("administer users"),
        administer_permissions: has("administer permissions"),
        change_own_username: has("change own username"),
        roles: load_roles(conn).await?,
        user_pass_reset,
        timezone_default: date(&["timezone", "default"])
            .map(|v| php::to_str(&v))
            .unwrap_or_else(|| "UTC".into()),
        timezone_configurable: date(&["timezone", "user", "configurable"])
            .is_some_and(|v| !rupal_render::markup::php_empty(&v)),
        password_strength: ctx
            .config
            .value("user.settings", &["password_strength"])
            .is_some_and(|v| !rupal_render::markup::php_empty(v)),
        picture_state,
        picture,
        theme: ctx.theme.clone(),
        default_langcode: "en".into(),
        input_has_timezone: req
            .post
            .get("timezone")
            .is_some_and(|v| !rupal_render::markup::php_empty(v)),
        register,
        verify_mail: ctx
            .config
            .value("user.settings", &["verify_mail"])
            .is_some_and(|v| !rupal_render::markup::php_empty(v)),
        register_mode: RegisterMode::from_config(
            &ctx.config
                .value("user.settings", &["register"])
                .map(php::to_str)
                .unwrap_or_default(),
        ),
        timezone_user_default: date(&["timezone", "user", "default"])
            .map(|v| rupal_render::markup::php_number(&v) as i64)
            .unwrap_or(0),
        mailer: register.then(|| crate::mail::UserMailer {
            conn: Arc::clone(conn),
            request: crate::mail::MailRequest {
                routes: Some(Arc::clone(&req.services.routes)),
                url_context: rupal_routing::UrlContext::root(
                    "http",
                    rupal_page::form::http_host(ctx),
                ),
                request_time: req.services.time.request_time(),
                hash_salt: ctx.config.hash_salt.clone(),
                current_uid: ctx.account.uid,
            },
            modules: ctx.modules.clone(),
            log: None,
        }),
    };
    let mut fctx = rupal_page::form::form_context(ctx, req);
    register_password_confirm_process(&mut fctx, form.password_strength, &form.current_name);
    let mut callbacks = (*fctx.callbacks).clone();
    if let Some(p) = &form.picture {
        register_picture_callbacks(&mut callbacks, p, &form.picture_state);
    }
    callbacks.handler(
        MANAGED_FILE_SUBMIT,
        |_form: &mut PhpArray, state: &mut FormState| {
            state.rebuild = true;
            Ok(())
        },
    );
    fctx.callbacks = Arc::new(callbacks);
    // default_admin's alter of `user_form` is a theme form alter in
    // rupal-page, shared with the node forms.
    let name = form.text("name");
    if ajax_form {
        return picture_ajax(&form, fctx).await;
    }
    let mut response = rupal_page::form::run_form(&form, fctx).await?;
    if let ControllerResponse::Page(content) = &mut response
        && !register
    {
        // UserController::userTitle().
        content.title = Some(Value::str(&name));
    }
    let new_uid = req.services.session.uid();
    if register && ctx.account.uid == 0 && new_uid > 0 {
        // RegisterForm::save() logged the visitor in (LoginFinalizer).
        return crate::controllers::finalize_login_extras(req, new_uid, response).await;
    }
    Ok(response)
}
