//! The Mail API (`Drupal\Core\Mail`).
//!
//! - [`format`]: `MailFormatHelper::htmlToText()` and `wrapMail()`.
//! - [`MailManager::mail`]: `MailManager::doMail()`: the message array, the
//!   default headers, `hook_mail()` of the sending module ([`MailHook`]),
//!   `hook_mail_alter()` ([`MailAlter`]), the backend chosen by
//!   `system.mail:interface`, `format()` and `mail()`.
//! - Backends ([`MailBackend`]): `php_mail` (`PhpMail`: plain text, sent
//!   with the local `sendmail` like PHP `mail()`) and `test_mail_collector`
//!   (`TestMailCollector`: the message is appended to the state value
//!   `system.test_mail_collector`).

pub mod format;

use async_trait::async_trait;
use rupal_hook::{HookRegistry, ModuleName};
use rupal_keyvalue::State;
use rupal_token::{Token, TokenUser, TokenValue, render_from_html};
use serde_json::{Map, Value as Json};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

/// Errors of the Mail API.
#[derive(Debug, thiserror::Error)]
pub enum MailError {
    /// `system.mail:interface` names a backend that does not exist
    /// (`PluginNotFoundException`).
    #[error("the mail plugin \"{0}\" does not exist")]
    PluginNotFound(String),
    /// A storage error (state).
    #[error("mail storage: {0}")]
    Storage(String),
    /// The module name is not a valid module name.
    #[error("invalid module name {0:?}")]
    Module(String),
}

/// The state key of `TestMailCollector`.
pub const TEST_MAIL_COLLECTOR_STATE: &str = "system.test_mail_collector";

/// `$message['body']` before `format()`: parts that are plain text or
/// markup.
pub type MailBody = Vec<TokenValue>;

/// `$params` of `MailManager::mail()`.
#[derive(Debug, Clone, Default)]
pub struct MailParams {
    /// `$params['account']` (user mails).
    pub account: Option<Arc<TokenUser>>,
    /// Other parameters (JSON shape of the PHP array).
    pub other: Map<String, Json>,
}

/// The message array of `MailManager::doMail()`.
#[derive(Debug, Clone)]
pub struct MailMessage {
    /// `id`: `<module>_<key>`.
    pub id: String,
    /// `module`.
    pub module: String,
    /// `key`.
    pub key: String,
    /// `to`.
    pub to: String,
    /// `from`: `system.site:mail`.
    pub from: String,
    /// `reply-to`.
    pub reply_to: Option<String>,
    /// `langcode`.
    pub langcode: String,
    /// `params`.
    pub params: MailParams,
    /// `send`: `hook_mail_alter()` can cancel.
    pub send: bool,
    /// `subject`.
    pub subject: String,
    /// `body` before `format()`.
    pub body: MailBody,
    /// `body` after `format()`.
    pub formatted_body: Option<String>,
    /// `headers` in PHP array order.
    pub headers: Vec<(String, String)>,
    /// `result`: `None` when not sent or cancelled.
    pub result: Option<bool>,
}

impl MailMessage {
    /// Sets a header (keeps its position).
    pub fn set_header(&mut self, name: &str, value: &str) {
        if let Some(slot) = self.headers.iter_mut().find(|(k, _)| k == name) {
            slot.1 = value.to_owned();
        } else {
            self.headers.push((name.to_owned(), value.to_owned()));
        }
    }

    /// The header value.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// The message as the PHP array that `TestMailCollector` stores (JSON
    /// shape; `params.account` is the user ID: Rupal cannot write a PHP
    /// `User` object).
    pub fn to_json(&self) -> Json {
        let mut params = self.params.other.clone();
        if let Some(a) = &self.params.account {
            params.insert("account".into(), Json::from(a.uid));
        }
        let headers: Map<String, Json> = self
            .headers
            .iter()
            .map(|(k, v)| (k.clone(), Json::String(v.clone())))
            .collect();
        let body = match &self.formatted_body {
            Some(b) => Json::String(b.clone()),
            None => Json::Array(
                self.body
                    .iter()
                    .map(|p| Json::String(p.as_str().to_owned()))
                    .collect(),
            ),
        };
        let mut m = Map::new();
        m.insert("id".into(), Json::String(self.id.clone()));
        m.insert("module".into(), Json::String(self.module.clone()));
        m.insert("key".into(), Json::String(self.key.clone()));
        m.insert("to".into(), Json::String(self.to.clone()));
        m.insert("from".into(), Json::String(self.from.clone()));
        m.insert(
            "reply-to".into(),
            self.reply_to.clone().map_or(Json::Null, Json::String),
        );
        m.insert("langcode".into(), Json::String(self.langcode.clone()));
        m.insert("params".into(), Json::Object(params));
        m.insert("send".into(), Json::Bool(self.send));
        m.insert("subject".into(), Json::String(self.subject.clone()));
        m.insert("body".into(), body);
        m.insert("headers".into(), Json::Object(headers));
        Json::Object(m)
    }
}

/// The context of `hook_mail()`.
pub struct MailArgs<'a> {
    /// `$key`.
    pub key: &'a str,
    /// `&$message`.
    pub message: &'a mut MailMessage,
    /// The token service and its environment (config, URLs).
    pub token: &'a Token<'a>,
}

impl fmt::Debug for MailArgs<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MailArgs")
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

rupal_hook::declare_hook! {
    /// `hook_mail()`: invoked only for the module that sends the mail.
    pub struct MailHook: "mail" {
        context<'a> = MailArgs<'a>;
        output = ();
    }
}

/// The context of `hook_mail_alter()`.
#[derive(Debug)]
pub struct MailAlterArgs<'a> {
    /// `&$message`.
    pub message: &'a mut MailMessage,
}

rupal_hook::declare_hook! {
    /// `hook_mail_alter()`.
    pub struct MailAlter: "mail_alter" {
        context<'a> = MailAlterArgs<'a>;
        output = ();
    }
}

/// A mail backend (`MailInterface`).
#[async_trait]
pub trait MailBackend: Send + Sync + fmt::Debug {
    /// `format()`: joins and converts the body.
    fn format(&self, message: MailMessage, base: &format::MailBase) -> MailMessage {
        php_mail_format(message, base)
    }

    /// `mail()`: sends; `true` on success.
    async fn mail(&self, message: &MailMessage, site_mail: &str) -> bool;
}

/// `PhpMail::format()`: `implode("\n\n", $body)`, then `htmlToText()`.
pub fn php_mail_format(mut message: MailMessage, base: &format::MailBase) -> MailMessage {
    let joined = message
        .body
        .iter()
        .map(TokenValue::as_str)
        .collect::<Vec<_>>()
        .join("\n\n");
    let protocols = rupal_component::url_helper::AllowedProtocols::new([
        "http", "https", "ftp", "news", "nntp", "tel", "telnet", "mailto", "irc", "ssh", "sftp",
        "webcal", "rtsp",
    ]);
    message.formatted_body = Some(format::html_to_text(&joined, None, base, &protocols));
    message
}

/// `php_mail`: `PhpMail`.
#[derive(Debug, Default)]
pub struct PhpMail;

/// `PhpMail::_isShellSafe()`.
fn is_shell_safe(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'@' | b'_' | b'-' | b'.'))
}

#[async_trait]
impl MailBackend for PhpMail {
    async fn mail(&self, message: &MailMessage, site_mail: &str) -> bool {
        // The headers without Return-Path (passed as `-f`), as PHP mail().
        let mut return_path = None;
        let mut headers = String::new();
        for (k, v) in &message.headers {
            if k == "Return-Path" {
                return_path = Some(v.clone());
                continue;
            }
            headers.push_str(&format!("{k}: {v}\r\n"));
        }
        let mut args = vec!["-t".to_owned(), "-i".to_owned()];
        if let Some(rp) = return_path.filter(|rp| rp == site_mail || is_shell_safe(rp)) {
            args.push(format!("-f{rp}"));
        }
        let body = message.formatted_body.clone().unwrap_or_default();
        let data = format!(
            "To: {}\r\nSubject: {}\r\n{headers}\r\n{body}",
            message.to, message.subject
        );
        let child = tokio_spawn_sendmail(&args, data.into_bytes());
        child.await
    }
}

async fn tokio_spawn_sendmail(args: &[String], data: Vec<u8>) -> bool {
    use std::io::Write;
    let args = args.to_vec();
    // A blocking child process; mails are rare.
    let run = move || -> bool {
        let Ok(mut child) = std::process::Command::new("/usr/sbin/sendmail")
            .args(&args)
            .stdin(std::process::Stdio::piped())
            .spawn()
        else {
            return false;
        };
        let wrote = child
            .stdin
            .take()
            .is_some_and(|mut stdin| stdin.write_all(&data).is_ok());
        child.wait().is_ok_and(|s| s.success()) && wrote
    };
    run()
}

/// `test_mail_collector`: `TestMailCollector` (stores the message in state).
#[derive(Debug, Clone)]
pub struct TestMailCollector {
    /// The `state` service.
    pub state: Arc<State>,
}

#[async_trait]
impl MailBackend for TestMailCollector {
    async fn mail(&self, message: &MailMessage, _site_mail: &str) -> bool {
        let mut captured = match self.state.get(TEST_MAIL_COLLECTOR_STATE).await {
            Ok(Some(Json::Array(a))) => a,
            Ok(_) => Vec::new(),
            Err(_) => return false,
        };
        captured.push(message.to_json());
        self.state
            .set(TEST_MAIL_COLLECTOR_STATE, Json::Array(captured))
            .await
            .is_ok()
    }
}

/// `plugin.manager.mail`: the backends by plugin ID.
#[derive(Debug, Clone, Default)]
pub struct MailManager {
    backends: BTreeMap<String, Arc<dyn MailBackend>>,
    base: Option<format::MailBase>,
}

/// RFC 2822 `display-name <address>` of Symfony `MailboxHeader`
/// (`Address::toString()`): the name is quoted when it has characters other
/// than atext and spaces.
pub fn mailbox(address: &str, name: &str) -> String {
    if name.is_empty() {
        return address.to_owned();
    }
    let atext = |c: char| c.is_ascii_alphanumeric() || " !#$%&'*+-/=?^_`{|}~".contains(c);
    let phrase = if name.chars().all(atext) {
        name.to_owned()
    } else {
        format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
    };
    format!("{phrase} <{address}>")
}

impl MailManager {
    /// The core backends: `php_mail` and `test_mail_collector` (on `state`).
    pub fn with_core_backends(state: Arc<State>, base: format::MailBase) -> Self {
        let mut m = Self {
            backends: BTreeMap::new(),
            base: Some(base),
        };
        m.register("php_mail", Arc::new(PhpMail));
        m.register("test_mail_collector", Arc::new(TestMailCollector { state }));
        m
    }

    /// Adds a backend (a module's `#[Mail]` plugin).
    pub fn register(&mut self, id: &str, backend: Arc<dyn MailBackend>) {
        self.backends.insert(id.to_owned(), backend);
    }

    /// `getInstance()`: `system.mail:interface` by message ID, module, or
    /// `default`.
    ///
    /// # Errors
    ///
    /// [`MailError::PluginNotFound`].
    pub fn instance(
        &self,
        token: &Token<'_>,
        module: &str,
        key: &str,
    ) -> Result<Arc<dyn MailBackend>, MailError> {
        let env = token.env();
        let id = format!("{module}_{key}");
        let plugin = env
            .config_string("system.mail", &["interface", &id])
            .or_else(|| env.config_string("system.mail", &["interface", module]))
            .or_else(|| env.config_string("system.mail", &["interface", "default"]))
            .unwrap_or_else(|| "php_mail".into());
        self.backends
            .get(&plugin)
            .cloned()
            .ok_or(MailError::PluginNotFound(plugin))
    }

    /// `MailManager::mail()` / `doMail()`.
    ///
    /// # Errors
    ///
    /// [`MailError`] for an unknown backend or module name.
    #[allow(clippy::too_many_arguments)]
    pub async fn mail(
        &self,
        hooks: &HookRegistry,
        token: &Token<'_>,
        module: &str,
        key: &str,
        to: &str,
        langcode: &str,
        params: MailParams,
        reply: Option<&str>,
        send: bool,
    ) -> Result<MailMessage, MailError> {
        let env = token.env();
        let site_mail = env
            .config_string("system.site", &["mail"])
            .unwrap_or_default();
        let site_name = env
            .config_string("system.site", &["name"])
            .unwrap_or_default();
        let mut message = MailMessage {
            id: format!("{module}_{key}"),
            module: module.to_owned(),
            key: key.to_owned(),
            to: to.to_owned(),
            from: site_mail.clone(),
            reply_to: reply.map(str::to_owned),
            langcode: langcode.to_owned(),
            params,
            send: true,
            subject: String::new(),
            body: Vec::new(),
            formatted_body: None,
            headers: Vec::new(),
            result: None,
        };
        for (k, v) in [
            ("MIME-Version", "1.0"),
            (
                "Content-Type",
                "text/plain; charset=utf-8; format=flowed; delsp=yes",
            ),
            ("Content-Transfer-Encoding", "8Bit"),
            ("X-Mailer", "Drupal"),
        ] {
            message.set_header(k, v);
        }
        let from = if site_mail.is_empty() {
            site_mail.clone()
        } else {
            mailbox(&site_mail, &site_name)
        };
        // `$headers['From'] = $headers['Sender'] = $headers['Return-Path']`
        // assigns right to left: this is the key order.
        message.set_header("Return-Path", &site_mail);
        message.set_header("Sender", &site_mail);
        message.set_header("From", &from);
        if let Some(r) = reply.filter(|r| !r.is_empty()) {
            message.set_header("Reply-to", r);
        }
        let module_name = rupal_hook::find_module(module)
            .map(|m| m.name)
            .ok_or_else(|| MailError::Module(module.to_owned()))?;
        invoke_mail(hooks, module_name, key, &mut message, token);
        hooks.invoke_all::<MailAlter>(&mut MailAlterArgs {
            message: &mut message,
        });
        let system = self.instance(token, module, key)?;
        let base = self.base.clone().unwrap_or(format::MailBase {
            base_url: env.complete_base_url(),
            base_path: format!("{}/", env.base_path()),
        });
        // Markup body parts: root-relative URLs become absolute.
        for part in &mut message.body {
            if let TokenValue::Markup(s) = part {
                *s = rupal_component::html::transform_root_relative_urls_to_absolute(
                    s,
                    &scheme_and_host(&base.base_url),
                );
            }
        }
        let mut message = system.format(message, &base);
        if send {
            if message.send {
                if !message.subject.is_empty() {
                    message.subject = render_from_html(&message.subject);
                }
                message.result = Some(system.mail(&message, &site_mail).await);
            } else {
                message.result = None;
            }
        }
        Ok(message)
    }
}

fn invoke_mail(
    hooks: &HookRegistry,
    module: ModuleName,
    key: &str,
    message: &mut MailMessage,
    token: &Token<'_>,
) {
    hooks.invoke::<MailHook>(
        module,
        &mut MailArgs {
            key,
            message,
            token,
        },
    );
}

/// `Request::getSchemeAndHttpHost()` from a base URL.
fn scheme_and_host(base_url: &str) -> String {
    let Some(p) = base_url.find("://") else {
        return base_url.to_owned();
    };
    match base_url[p + 3..].find('/') {
        Some(q) => base_url[..p + 3 + q].to_owned(),
        None => base_url.to_owned(),
    }
}
