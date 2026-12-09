//! The AJAX framework's response and commands (`Drupal\Core\Ajax`).
//!
//! A command is a PHP array in the key order of the PHP command's `render()`
//! (the JSON bytes depend on it). Content of insert commands is HTML that the
//! caller rendered; the caller merges the attachments of the rendered content
//! into the response's attachments (`CommandWithAttachedAssetsTrait`).
//! `AjaxResponseAttachmentsProcessor` (asset commands, settings) is in
//! rupal-page, which owns the asset resolver.

use crate::markup::markup_value;
use crate::metadata::merge_attachments;
use rupal_php_compat::{PhpArray, Value};

/// The `method` of an `insert` command (`InsertCommand` and its subclasses).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertMethod {
    /// `InsertCommand`: `method` NULL (the `#ajax['method']` default, `replaceWith`).
    Default,
    /// `ReplaceCommand`.
    ReplaceWith,
    /// `HtmlCommand`.
    Html,
    /// `BeforeCommand`.
    Before,
    /// `AfterCommand`.
    After,
    /// `AppendCommand`.
    Append,
    /// `PrependCommand`.
    Prepend,
}

impl InsertMethod {
    fn value(self) -> Value {
        match self {
            Self::Default => Value::Null,
            Self::ReplaceWith => Value::str("replaceWith"),
            Self::Html => Value::str("html"),
            Self::Before => Value::str("before"),
            Self::After => Value::str("after"),
            Self::Append => Value::str("append"),
            Self::Prepend => Value::str("prepend"),
        }
    }
}

/// A core AJAX command (`CommandInterface::render()`).
#[derive(Debug, Clone, PartialEq)]
pub enum AjaxCommand {
    /// `InsertCommand` and its subclasses: `selector` NULL targets the
    /// element of the AJAX request's wrapper.
    Insert {
        /// The jQuery method.
        method: InsertMethod,
        /// The CSS selector (`None`: NULL).
        selector: Option<String>,
        /// The rendered HTML.
        data: String,
        /// Settings for the behaviors of the new content (`None`: NULL).
        settings: Option<PhpArray>,
    },
    /// `RemoveCommand`.
    Remove {
        /// The selector.
        selector: String,
    },
    /// `ChangedCommand`.
    Changed {
        /// The selector.
        selector: String,
        /// The asterisk selector (`''` by default).
        asterisk: String,
    },
    /// `CssCommand`.
    Css {
        /// The selector.
        selector: String,
        /// The CSS properties.
        argument: PhpArray,
    },
    /// `DataCommand`.
    Data {
        /// The selector.
        selector: String,
        /// The data key.
        name: String,
        /// The value.
        value: Value,
    },
    /// `InvokeCommand`.
    Invoke {
        /// The selector.
        selector: String,
        /// The jQuery method.
        method: String,
        /// The arguments.
        args: PhpArray,
    },
    /// `AlertCommand`.
    Alert {
        /// The text.
        text: String,
    },
    /// `AnnounceCommand`.
    Announce {
        /// The text.
        text: String,
        /// `polite` or `assertive` (`None`: left out).
        priority: Option<String>,
    },
    /// `RedirectCommand`.
    Redirect {
        /// The URL.
        url: String,
    },
    /// `SettingsCommand`.
    Settings {
        /// The settings.
        settings: PhpArray,
        /// Merge into `drupalSettings` (TRUE) or into the next behaviors only.
        merge: bool,
    },
    /// `AddCssCommand`: the attributes of each `<link>`.
    AddCss {
        /// The `#attributes` of the stylesheet links.
        styles: Vec<PhpArray>,
    },
    /// `AddJsCommand`: the attributes of each `<script>`.
    AddJs {
        /// The `#attributes` of the scripts.
        scripts: Vec<PhpArray>,
        /// `head` or `body`.
        selector: String,
    },
    /// `MessageCommand`.
    Message {
        /// The message HTML (already filtered or markup).
        message: String,
        /// `messageWrapperQuerySelector` (`None`: NULL).
        wrapper_query_selector: Option<String>,
        /// `messageOptions`.
        options: PhpArray,
        /// `clearPrevious`.
        clear_previous: bool,
    },
    /// `OpenDialogCommand` (`OpenModalDialogCommand`: selector
    /// `#drupal-modal`, `modal` TRUE).
    OpenDialog {
        /// The dialog selector.
        selector: String,
        /// The dialog title (`dialogOptions.title`).
        settings: Option<PhpArray>,
        /// The rendered content.
        data: String,
        /// `dialogOptions` (with `title` and `modal`).
        dialog_options: PhpArray,
        /// `OpenOffCanvasDialogCommand` adds `effect` and `speed`.
        off_canvas: bool,
    },
    /// `CloseDialogCommand` (`CloseModalDialogCommand`: `#drupal-modal`).
    CloseDialog {
        /// The dialog selector.
        selector: String,
        /// Keep the dialog element.
        persist: bool,
    },
    /// `SetDialogOptionCommand` (`SetDialogTitleCommand`: option `title`).
    SetDialogOption {
        /// The dialog selector.
        selector: String,
        /// The option.
        option_name: String,
        /// The value.
        option_value: Value,
    },
    /// `FocusFirstCommand`.
    FocusFirst {
        /// The selector.
        selector: String,
    },
    /// `ScrollTopCommand`.
    ScrollTop {
        /// The selector.
        selector: String,
    },
    /// `RestripeCommand`.
    Restripe {
        /// The table selector.
        selector: String,
    },
    /// `UpdateBuildIdCommand`.
    UpdateBuildId {
        /// The old build ID.
        old: String,
        /// The new build ID.
        new: String,
    },
    /// `TabledragWarningCommand`.
    TabledragWarning {
        /// The table ID.
        id: String,
        /// The tabledrag instance.
        tabledrag_instance: String,
    },
    /// `BaseCommand` (any command name with `data`).
    Base {
        /// The command name.
        command: String,
        /// The data.
        data: Value,
    },
    /// A module's own command class (`render()` gives `command` and the
    /// other keys in `fields`), e.g. media_library's
    /// `UpdateSelectionCommand` (`updateMediaLibrarySelection`, `mediaIds`)
    /// or views_ui's `viewsSetForm`.
    Custom {
        /// The command name.
        command: String,
        /// The other keys of `render()`, in order.
        fields: PhpArray,
    },
}

fn opt_str(s: Option<&String>) -> Value {
    s.map_or(Value::Null, |s| Value::str(s))
}

fn list(items: &[PhpArray]) -> Value {
    let mut a = PhpArray::new();
    for i in items {
        a.push(Value::Array(i.clone()));
    }
    Value::Array(a)
}

impl AjaxCommand {
    /// `ReplaceCommand(NULL, $html)`: replaces the AJAX wrapper.
    #[must_use]
    pub fn replace(selector: Option<&str>, data: impl Into<String>) -> Self {
        Self::Insert {
            method: InsertMethod::ReplaceWith,
            selector: selector.map(str::to_owned),
            data: data.into(),
            settings: None,
        }
    }

    /// `OpenModalDialogCommand($title, $content, $options)`.
    #[must_use]
    pub fn open_modal_dialog(title: &str, data: impl Into<String>, mut options: PhpArray) -> Self {
        // OpenModalDialogCommand sets `modal`, then OpenDialogCommand adds
        // the title when the options have none.
        options.insert("modal", Value::Bool(true));
        if !options.contains_key("title") {
            options.insert("title", Value::str(title));
        }
        Self::OpenDialog {
            selector: "#drupal-modal".into(),
            settings: None,
            data: data.into(),
            dialog_options: options,
            off_canvas: false,
        }
    }

    /// `render()`: the command array.
    #[must_use]
    pub fn render(&self) -> PhpArray {
        let mut a = PhpArray::new();
        let mut put = |k: &str, v: Value| {
            a.insert(k, v);
        };
        match self {
            Self::Insert {
                method,
                selector,
                data,
                settings,
            } => {
                put("command", Value::str("insert"));
                put("method", method.value());
                put("selector", opt_str(selector.as_ref()));
                put("data", markup_value(data));
                put(
                    "settings",
                    settings.clone().map_or(Value::Null, Value::Array),
                );
            }
            Self::Remove { selector } => {
                put("command", Value::str("remove"));
                put("selector", Value::str(selector));
            }
            Self::Changed { selector, asterisk } => {
                put("command", Value::str("changed"));
                put("selector", Value::str(selector));
                put("asterisk", Value::str(asterisk));
            }
            Self::Css { selector, argument } => {
                put("command", Value::str("css"));
                put("selector", Value::str(selector));
                put("argument", Value::Array(argument.clone()));
            }
            Self::Data {
                selector,
                name,
                value,
            } => {
                put("command", Value::str("data"));
                put("selector", Value::str(selector));
                put("name", Value::str(name));
                put("value", value.clone());
            }
            Self::Invoke {
                selector,
                method,
                args,
            } => {
                put("command", Value::str("invoke"));
                put("selector", Value::str(selector));
                put("method", Value::str(method));
                put("args", Value::Array(args.clone()));
            }
            Self::Alert { text } => {
                put("command", Value::str("alert"));
                put("text", Value::str(text));
            }
            Self::Announce { text, priority } => {
                put("command", Value::str("announce"));
                put("text", Value::str(text));
                if let Some(p) = priority {
                    put("priority", Value::str(p));
                }
            }
            Self::Redirect { url } => {
                put("command", Value::str("redirect"));
                put("url", Value::str(url));
            }
            Self::Settings { settings, merge } => {
                put("command", Value::str("settings"));
                put("settings", Value::Array(settings.clone()));
                put("merge", Value::Bool(*merge));
            }
            Self::AddCss { styles } => {
                put("command", Value::str("add_css"));
                put("data", list(styles));
            }
            Self::AddJs { scripts, selector } => {
                put("command", Value::str("add_js"));
                put("selector", Value::str(selector));
                put("data", list(scripts));
            }
            Self::Message {
                message,
                wrapper_query_selector,
                options,
                clear_previous,
            } => {
                put("command", Value::str("message"));
                put("message", Value::str(message));
                put(
                    "messageWrapperQuerySelector",
                    opt_str(wrapper_query_selector.as_ref()),
                );
                put("messageOptions", Value::Array(options.clone()));
                put("clearPrevious", Value::Bool(*clear_previous));
            }
            Self::OpenDialog {
                selector,
                settings,
                data,
                dialog_options,
                off_canvas,
            } => {
                let mut options = dialog_options.clone();
                let modal = options
                    .get("modal")
                    .is_some_and(|v| !crate::markup::php_empty(v));
                options.insert("modal", Value::Bool(modal));
                put("command", Value::str("openDialog"));
                put("selector", Value::str(selector));
                put(
                    "settings",
                    settings.clone().map_or(Value::Null, Value::Array),
                );
                put("data", markup_value(data));
                put("dialogOptions", Value::Array(options));
                if *off_canvas {
                    put("effect", Value::str("fade"));
                    put("speed", Value::Int(1000));
                }
            }
            Self::CloseDialog { selector, persist } => {
                put("command", Value::str("closeDialog"));
                put("selector", Value::str(selector));
                put("persist", Value::Bool(*persist));
            }
            Self::SetDialogOption {
                selector,
                option_name,
                option_value,
            } => {
                put("command", Value::str("setDialogOption"));
                put("selector", Value::str(selector));
                put("optionName", Value::str(option_name));
                put("optionValue", option_value.clone());
            }
            Self::FocusFirst { selector } => {
                put("command", Value::str("focusFirst"));
                put("selector", Value::str(selector));
            }
            Self::ScrollTop { selector } => {
                put("command", Value::str("scrollTop"));
                put("selector", Value::str(selector));
            }
            Self::Restripe { selector } => {
                put("command", Value::str("restripe"));
                put("selector", Value::str(selector));
            }
            Self::UpdateBuildId { old, new } => {
                put("command", Value::str("update_build_id"));
                put("old", Value::str(old));
                put("new", Value::str(new));
            }
            Self::TabledragWarning {
                id,
                tabledrag_instance,
            } => {
                put("command", Value::str("tabledragChanged"));
                put("id", Value::str(id));
                put("tabledrag_instance", Value::str(tabledrag_instance));
            }
            Self::Base { command, data } => {
                put("command", Value::str(command));
                put("data", data.clone());
            }
            Self::Custom { command, fields } => {
                put("command", Value::str(command));
                for (k, v) in fields.iter() {
                    a.insert(k.clone(), v.clone());
                }
            }
        }
        a
    }
}

/// `AjaxResponse`: commands and the attachments of their content.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AjaxResponse {
    commands: Vec<AjaxCommand>,
    /// `#attached` of the response (libraries, `drupalSettings`, ...).
    pub attachments: PhpArray,
    /// Insert commands whose content is a render array that the page site
    /// renders before the response is sent (`CommandWithAttachedAssetsTrait`
    /// for content that needs the theme: a form element of an `#ajax`
    /// callback's result): index of the command, the element.
    pending: Vec<(usize, crate::Element)>,
}

impl AjaxResponse {
    /// An empty response.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// `addCommand($command, $prepend)`.
    pub fn add_command(&mut self, command: AjaxCommand, prepend: bool) -> &mut Self {
        if prepend {
            self.commands.insert(0, command);
            for (i, _) in &mut self.pending {
                *i += 1;
            }
        } else {
            self.commands.push(command);
        }
        self
    }

    /// An `InsertCommand` whose `data` is `element`, rendered later by the
    /// page site ([`Self::take_pending`], [`Self::set_insert_data`]); its
    /// attachments are merged into the response then.
    pub fn add_insert_element(
        &mut self,
        method: InsertMethod,
        selector: Option<&str>,
        element: crate::Element,
    ) -> &mut Self {
        self.pending.push((self.commands.len(), element));
        self.commands.push(AjaxCommand::Insert {
            method,
            selector: selector.map(str::to_owned),
            data: String::new(),
            settings: None,
        });
        self
    }

    /// `OpenModalDialogCommand($title, $content, $options)` whose content is
    /// `element`, rendered later like [`Self::add_insert_element`].
    pub fn add_open_modal_dialog_element(
        &mut self,
        title: &str,
        options: PhpArray,
        element: crate::Element,
    ) -> &mut Self {
        self.pending.push((self.commands.len(), element));
        self.commands.push(AjaxCommand::open_modal_dialog(
            title,
            String::new(),
            options,
        ));
        self
    }

    /// The elements of [`Self::add_insert_element`] that are not rendered
    /// yet, with the index of their command.
    pub fn take_pending(&mut self) -> Vec<(usize, crate::Element)> {
        std::mem::take(&mut self.pending)
    }

    /// Sets the `data` of the insert command at `index` (the rendered
    /// element of [`Self::take_pending`]).
    pub fn set_insert_data(&mut self, index: usize, html: String) {
        if let Some(AjaxCommand::Insert { data, .. } | AjaxCommand::OpenDialog { data, .. }) =
            self.commands.get_mut(index)
        {
            *data = html;
        }
    }

    /// `addAttachments()`: merges attachments of rendered content.
    pub fn add_attachments(&mut self, attached: &PhpArray) -> &mut Self {
        self.attachments = merge_attachments(&self.attachments, attached);
        self
    }

    /// The commands in order.
    #[must_use]
    pub fn commands(&self) -> &[AjaxCommand] {
        &self.commands
    }

    /// `getCommands()`: the rendered command arrays (a PHP list).
    #[must_use]
    pub fn to_value(&self) -> Value {
        let mut list = PhpArray::new();
        for c in &self.commands {
            list.push(Value::Array(c.render()));
        }
        Value::Array(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(a: &PhpArray) -> Vec<String> {
        a.iter()
            .map(|(k, _)| String::from_utf8_lossy(&k.to_php_string()).into_owned())
            .collect()
    }

    #[test]
    fn pending_insert_elements_follow_prepended_commands() {
        let mut r = AjaxResponse::new();
        r.add_insert_element(InsertMethod::ReplaceWith, None, crate::Element::new());
        r.add_command(
            AjaxCommand::UpdateBuildId {
                old: "a".into(),
                new: "b".into(),
            },
            true,
        );
        let pending = r.take_pending();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].0, 1);
        r.set_insert_data(pending[0].0, "<p>x</p>".into());
        assert!(r.take_pending().is_empty());
        let c = r.commands()[1].render();
        assert_eq!(c.get("method"), Some(&Value::str("replaceWith")));
        // The data is a `Markup` object (a JSON string).
        let data = match c.get("data") {
            Some(Value::Object(o)) => o.prop("string").cloned(),
            other => other.cloned(),
        };
        assert_eq!(data, Some(Value::str("<p>x</p>")));
    }

    #[test]
    fn insert_commands_keep_php_key_order() {
        let c = AjaxCommand::replace(None, "<p>x</p>").render();
        assert_eq!(
            keys(&c),
            ["command", "method", "selector", "data", "settings"]
        );
        assert_eq!(c.get("method"), Some(&Value::str("replaceWith")));
        assert_eq!(c.get("selector"), Some(&Value::Null));
        let open = AjaxCommand::open_modal_dialog("T", "c", PhpArray::new()).render();
        assert_eq!(
            keys(&open),
            ["command", "selector", "settings", "data", "dialogOptions"]
        );
    }

    #[test]
    fn prepend_puts_commands_first() {
        let mut r = AjaxResponse::new();
        r.add_command(AjaxCommand::Alert { text: "b".into() }, false);
        r.add_command(
            AjaxCommand::UpdateBuildId {
                old: "o".into(),
                new: "n".into(),
            },
            true,
        );
        let Value::Array(list) = r.to_value() else {
            panic!("list")
        };
        assert_eq!(
            list.get(0).and_then(|c| c.get("command")),
            Some(&Value::str("update_build_id"))
        );
    }
}
