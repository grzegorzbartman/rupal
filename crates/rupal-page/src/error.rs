//! Errors of page assembly.

/// Why a page could not be assembled.
#[derive(Debug, thiserror::Error)]
pub enum PageError {
    /// A part of the page needs code that is not ported yet (a controller,
    /// a block plugin, a hook). The HTTP layer answers 501 with this text.
    #[error("not implemented: {0}")]
    NotImplemented(String),
    /// A render error.
    #[error(transparent)]
    Render(#[from] rupal_render::RenderError),
    /// A plugin error (unknown plugin, bad configuration).
    #[error(transparent)]
    Plugin(#[from] rupal_plugin::PluginError),
    /// An asset library error (the legacy Drupal-theme path).
    #[cfg(feature = "drupal-themes")]
    #[error(transparent)]
    Asset(#[from] rupal_asset::AssetError),
    /// The site data (theme, recorded data) is unusable.
    #[error("page setup: {0}")]
    Setup(String),
    /// A controller threw `AccessDeniedHttpException` (the HTTP layer
    /// renders the `system.403` page; changes the controller made to the
    /// session are kept, as in PHP).
    #[error("access denied")]
    AccessDenied,
    /// A controller threw `NotFoundHttpException` (the HTTP layer renders
    /// the `system.404` page).
    #[error("not found")]
    NotFound,
}

impl PageError {
    /// The not-implemented reason, if this is one (also inside a render
    /// error raised by a lazy builder).
    pub fn not_implemented(&self) -> Option<String> {
        match self {
            Self::NotImplemented(s) => Some(s.clone()),
            Self::Render(e) => {
                let text = e.to_string();
                text.find(NOT_IMPLEMENTED_MARK)
                    .map(|i| text[i + NOT_IMPLEMENTED_MARK.len()..].to_owned())
            }
            // A Form API error passed on as a setup error (`FormError::NotImplemented`
            // carries the mark).
            Self::Setup(text) => text
                .find(NOT_IMPLEMENTED_MARK)
                .map(|i| text[i + NOT_IMPLEMENTED_MARK.len()..].to_owned()),
            _ => None,
        }
    }
}

/// The text that marks a not-implemented error inside a render error (and
/// in `rupal_form::FormError::NotImplemented`, which cannot name this crate).
pub const NOT_IMPLEMENTED_MARK: &str = "rupal not implemented: ";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_not_implemented_through_setup_is_501() {
        let e = rupal_form::FormError::NotImplemented("the #ajax callbacks of form x".into());
        let page = PageError::Setup(format!("form: {e}"));
        assert_eq!(
            page.not_implemented().as_deref(),
            Some("the #ajax callbacks of form x")
        );
        assert_eq!(PageError::Setup("database".into()).not_implemented(), None);
    }
}
