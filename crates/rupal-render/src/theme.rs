//! The theme layer seen from the renderer (`ThemeManagerInterface::render()`).
//!
//! The renderer calls [`ThemeManager::render`] for `#theme` and for each
//! `#theme_wrappers` hook. The theme layer (theme registry, preprocess,
//! Twig through `rupal-twig`) implements this trait in a later crate. It
//! gets the renderer and the render context, so a template can render the
//! child render arrays of its variables and their metadata bubbles.

use crate::{Element, RenderContext, RenderError, Renderer};
use rupal_php_compat::PhpArray;

/// `ThemeManagerInterface` (the part the renderer uses).
#[async_trait::async_trait]
pub trait ThemeManager: Send + Sync + std::fmt::Debug {
    /// `render($hook, $variables)`. `Ok(None)` is PHP `FALSE`: the hook is
    /// not implemented and the renderer renders the children itself. A
    /// missing hook in PHP returns `''`, which is `Ok(Some(String::new()))`.
    async fn render(
        &self,
        hook: &str,
        element: &Element,
        renderer: &Renderer,
        context: &mut RenderContext,
    ) -> Result<Option<String>, RenderError>;

    /// `twig->renderInline($template, $context)` for `#type => inline_template`.
    fn render_inline(&self, _template: &str, _context: &PhpArray) -> Result<String, RenderError> {
        Err(RenderError::Theme(
            "inline templates need a Twig theme layer".into(),
        ))
    }

    /// `#type => inline_template` from the renderer: like
    /// [`ThemeManager::render_inline`], but render arrays that the template
    /// prints (component slots, `icon()`) and `attach_library()` render with
    /// the renderer and bubble into `context`.
    async fn render_inline_template(
        &self,
        template: &str,
        context: &PhpArray,
        _renderer: &Renderer,
        _render_context: &mut RenderContext,
    ) -> Result<String, RenderError> {
        self.render_inline(template, context)
    }

    /// `ThemeRegistry::has()`: whether the theme registry has the hook.
    /// The renderer asks it for `#theme` lists of candidate hooks (the
    /// first registered candidate wins, else the last). The default says
    /// yes, so the first candidate wins.
    fn has_hook(&self, _hook: &str) -> bool {
        true
    }

    /// Starts an in-place render that may be undone: the theme layer journals its per-response state (the
    /// seen HTML IDs). Returns a mark for [`ThemeManager::end_attempt`].
    fn begin_attempt(&self) -> usize {
        0
    }

    /// Ends the attempt of `mark`; `undo`: it stopped, forget its state.
    fn end_attempt(&self, _mark: usize, _undo: bool) {}

    /// The active theme name (element info is per theme).
    fn active_theme(&self) -> &str {
        ""
    }
}

/// A theme layer without hooks: each hook renders as `''` (PHP logs
/// "Theme hook %hook not found." and returns an empty string).
#[derive(Debug, Clone, Copy, Default)]
pub struct NullTheme;

#[async_trait::async_trait]
impl ThemeManager for NullTheme {
    async fn render(
        &self,
        _hook: &str,
        _element: &Element,
        _renderer: &Renderer,
        _context: &mut RenderContext,
    ) -> Result<Option<String>, RenderError> {
        Ok(Some(String::new()))
    }
}
