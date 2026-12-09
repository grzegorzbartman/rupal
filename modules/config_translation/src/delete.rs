//! `ConfigTranslationDeleteForm` (`config_translation_delete_form`): the
//! confirm form of the delete route of every mapper; the submit deletes the
//! `language.<langcode>` override of each config name and flushes the
//! persistent caches.

use std::borrow::Cow;
use std::sync::Arc;

use async_trait::async_trait;
use rupal_config::DatabaseStorage;
use rupal_database::{Args, Connection, Driver};
use rupal_form::php::t;
use rupal_form::{FormContext, FormInterface, FormState};
use rupal_page::controller::{
    Controller, ControllerDefinition, ControllerFuture, ControllerRequest, HtmlController,
};
use rupal_page::{MainContent, PageContext, PageError};
use rupal_php_compat::{PhpArray, Value};
use rupal_plugin::{CreateArgs, CreatePlugin, PluginError, plugin};
use rupal_routing::Url;

use crate::mapper::{ActiveMapper, active_mapper};

/// `ConfigTranslationDeleteForm`.
#[derive(Clone)]
pub struct TranslationDeleteForm {
    mapper: ActiveMapper,
    language: rupal_module_language::language::Language,
    conn: Arc<Connection>,
}

impl std::fmt::Debug for TranslationDeleteForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TranslationDeleteForm")
            .field("mapper", &self.mapper.plugin_id)
            .field("language", &self.language.id)
            .finish_non_exhaustive()
    }
}

impl TranslationDeleteForm {
    /// `getCancelUrl()`: the overview.
    fn cancel_url(&self) -> Url {
        Url::from_route(
            &self.mapper.overview_route_name(),
            self.mapper.base_params.clone(),
            PhpArray::new(),
        )
    }

    fn args(&self) -> [(&'static str, Value); 2] {
        [
            ("%label", self.mapper.title.clone()),
            ("@language", Value::str(&self.language.name)),
        ]
    }
}

/// `Cache::getBins()` → `deleteAll()`: every `cache_*` table emptied.
async fn delete_all_bins(conn: &Connection) -> rupal_database::Result<()> {
    let sql = match conn.driver() {
        Driver::MySql => {
            "SELECT table_name AS name FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name LIKE 'cache\\_%'"
        }
        Driver::PgSql => {
            "SELECT tablename AS name FROM pg_catalog.pg_tables WHERE schemaname = current_schema() AND tablename LIKE 'cache\\_%'"
        }
        Driver::Sqlite => {
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name LIKE 'cache\\_%' ESCAPE '\\'"
        }
    };
    let tables: Vec<String> = conn
        .fetch_all(sql, &Args::default())
        .await?
        .iter()
        .filter_map(|r| r.to_strings().into_iter().next().and_then(|(_, v)| v))
        .collect();
    for table in tables {
        conn.query(&format!("DELETE FROM {table}"), &Args::default())
            .await?;
    }
    Ok(())
}

#[async_trait]
impl FormInterface for TranslationDeleteForm {
    fn form_id(&self) -> String {
        "config_translation_delete_form".into()
    }

    async fn build_form(
        &self,
        form: PhpArray,
        _state: &mut FormState,
        _ctx: &FormContext,
    ) -> rupal_form::Result<PhpArray> {
        Ok(rupal_page::config_entity::confirm_form(
            form,
            t(
                "Are you sure you want to delete the @language translation of %label?",
                &self.args(),
            ),
            t("Delete", &[]),
            &self.cancel_url(),
        ))
    }

    async fn submit_form(
        &self,
        _form: &mut PhpArray,
        state: &mut FormState,
        ctx: &FormContext,
    ) -> rupal_form::Result<()> {
        let err = |e: String| rupal_form::FormError::Database(e);
        let storage = DatabaseStorage::new(&self.conn);
        let collection = format!("language.{}", self.language.id);
        for name in &self.mapper.names {
            let existed = storage
                .delete(&collection, name)
                .await
                .map_err(|e| err(e.to_string()))?;
            if existed {
                rupal_cache::invalidate_tags_now(&self.conn, &[format!("config:{name}")])
                    .await
                    .map_err(|e| err(e.to_string()))?;
                // LanguageConfigOverrideEvents::DELETE_OVERRIDE:
                // LocaleConfigSubscriber::onOverrideChange().
                let reference = self.mapper.data.get(name).cloned().unwrap_or_default();
                let mut locale = rupal_module_locale::config::LocaleConfigManager::load(&self.conn)
                    .await
                    .map_err(|e| err(e.to_string()))?;
                locale
                    .update_locale_storage(name, &self.language.id, &PhpArray::new(), &reference)
                    .await
                    .map_err(|e| err(e.to_string()))?;
            }
        }
        // Flush all persistent caches.
        delete_all_bins(&self.conn)
            .await
            .map_err(|e| err(e.to_string()))?;
        ctx.messenger.add_message(
            t("@language translation of %label was deleted", &self.args()),
            "status",
        );
        state.set_redirect(
            &self.mapper.overview_route_name(),
            self.mapper.base_params.clone(),
        );
        Ok(())
    }
}

/// The controller of the delete routes.
#[plugin(Controller, id = "Drupal\\config_translation\\Form\\ConfigTranslationDeleteForm", definition = ControllerDefinition {
    callable: Cow::Borrowed("Drupal\\config_translation\\Form\\ConfigTranslationDeleteForm"),
})]
#[derive(Debug)]
pub struct DeleteFormController;

impl CreatePlugin<Controller> for DeleteFormController {
    fn create(_args: CreateArgs<'_, Controller>) -> Result<Self, PluginError> {
        Ok(Self)
    }
}

impl HtmlController for DeleteFormController {
    fn main_content(&self, _ctx: &PageContext) -> Result<MainContent, PageError> {
        Err(PageError::NotImplemented(
            "the config translation delete form needs the request".into(),
        ))
    }

    fn handle<'a>(
        &'a self,
        ctx: &'a PageContext,
        request: &'a Arc<ControllerRequest>,
    ) -> ControllerFuture<'a> {
        Box::pin(async move {
            let conn = Arc::clone(&request.services.conn);
            let mapper = active_mapper(ctx, &conn).await?;
            let languages =
                rupal_module_language::language::LanguageList::from_config(&ctx.config.objects);
            let schema = crate::site_schema(ctx)?;
            crate::check_overview_access(&mapper, &schema, &languages)?;
            let source = mapper.langcode().ok_or(PageError::AccessDenied)?;
            let langcode = ctx.request.raw_parameter("langcode").unwrap_or_default();
            // ConfigTranslationFormAccess: an unlocked target language that
            // is not the source; buildForm(): 404 for an unknown language.
            let language = languages
                .get(langcode)
                .cloned()
                .ok_or(PageError::NotFound)?;
            if language.locked || language.id == source {
                return Err(PageError::AccessDenied);
            }
            let form = TranslationDeleteForm {
                mapper,
                language,
                conn,
            };
            let fctx = rupal_page::form::form_context(ctx, request);
            rupal_page::form::run_form(&form, fctx).await
        })
    }
}
