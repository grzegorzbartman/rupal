//! The logo and favicon uploads of the theme settings:
//! `ThemeSettingsForm::validateForm()` saves each upload with
//! `ManagedFileElementHelper::saveFileUploads()` (a temporary managed file
//! in `temporary://`, the element's `FileExtension` validator) when the
//! file module is installed. The form is in `rupal-module-system`
//! ([`rupal_module_system::theme_settings`]), which adds this handler to its
//! `#validate` list; it records the temporary file's URI in the form state
//! (`set_uploaded()`, never a form value: S-11), and the form's submit
//! copies it to the default scheme.

use rupal_form::{FormCallbacks, FormContext, FormState};
use rupal_module_system::theme_settings::{THEME_SETTINGS_UPLOADS, ThemeSettingsEnv};
use rupal_php_compat::{PhpArray, Value};

fn uploads<'a>(
    form: &'a mut PhpArray,
    state: &'a mut FormState,
    ctx: &'a FormContext,
) -> rupal_form::builder::HandlerFuture<'a> {
    Box::pin(async move {
        let env = ctx
            .services
            .downcast_ref::<ThemeSettingsEnv>()
            .ok_or_else(|| {
                rupal_form::FormError::Logic("theme settings uploads: no services".into())
            })?;
        let request = &env.request;
        let services = &request.services;
        let settings = &services.settings;
        let wrappers = std::sync::Arc::new(
            rupal_file::stream_wrapper::StreamWrapperManager::from_settings(
                settings,
                env.app_root.clone(),
            ),
        );
        let fs =
            rupal_file::file_system::FileSystem::new(std::sync::Arc::clone(&wrappers), settings);
        let sanitize = env.sanitize.clone();
        if sanitize.filename_sanitization.transliterate {
            return Err(rupal_form::FormError::NotImplemented(
                "file.settings filename_sanitization.transliterate".into(),
            ));
        }
        let upload_ctx = crate::UploadContext {
            conn: &services.conn,
            fs: &fs,
            time: services.time.as_ref(),
            uid: i64::try_from(ctx.uid).unwrap_or(0),
        };
        for (kind, extensions) in [
            ("logo", "png gif jpg jpeg apng svg"),
            ("favicon", "ico png gif jpg jpeg apng svg webp"),
        ] {
            if form.get(kind).is_none() {
                continue;
            }
            let field = format!("{kind}_upload");
            let Some(upload) = request.files.get(&["files", &field]) else {
                continue;
            };
            let target = crate::UploadTarget {
                destination: "temporary://".into(),
                extensions: extensions.into(),
                max_filesize: settings.upload_limits.upload_max_size(),
                is_image: false,
                sanitize: sanitize.clone(),
            };
            match crate::save_upload(&upload_ctx, &target, upload)
                .await
                .map_err(|e| rupal_form::FormError::Database(e.to_string()))?
            {
                Ok(file) => {
                    rupal_module_system::theme_settings::set_uploaded(state, kind, &file.uri);
                }
                Err(errors) => {
                    let items: String = errors.iter().map(|e| format!("<li>{e}</li>")).collect();
                    let message = format!(
                        "{}<div class=\"item-list\"><ul>{items}</ul></div>",
                        rupal_form::php::to_str(&rupal_form::php::t(
                            "The specified file %name could not be uploaded.",
                            &[("%name", Value::str(&upload.original_name))],
                        )),
                    );
                    // The element has no #tree parents: its name is the
                    // field.
                    state
                        .set_error_by_name(&field, rupal_render::markup::markup_value(&message))?;
                }
            }
        }
        Ok(())
    })
}

fn register(callbacks: &mut FormCallbacks) {
    callbacks.async_handler(THEME_SETTINGS_UPLOADS, uploads);
}

inventory::submit! {
    rupal_page::form::FormCallbacksRegistration {
        module: "file",
        register,
    }
}
