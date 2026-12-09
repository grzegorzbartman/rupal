//! `preSave()` hooks of config entities that a recipe's config creates and
//! that change the stored data: ckeditor5's `hook_editor_presave()`
//! (`Ckeditor5Hooks::editorPresave()`: the List plugin's `styles` property
//! and the Source Editing tags without `<ol type>`/`<ul type>`), which the
//! ckeditor5 crate owns (the text format form saves editors too). Shipped
//! core config is already in this form; recipe config may not be.

pub use rupal_module_ckeditor5::presave::editor_pre_save;
