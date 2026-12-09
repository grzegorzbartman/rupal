//! `ConfigEntityUpdater::update()`: a batched post update over all config
//! entities of one type. The sandbox key, the batch size and `#finished` are
//! PHP's.

use rupal_config::entity::{ConfigEntity, ConfigEntityStorage, core_config_entity_type};
use rupal_php_compat::{PhpArray, Value};

use crate::UpdateError;
use crate::context::UpdateContext;

/// `ConfigEntityUpdater::SANDBOX_KEY`.
pub const SANDBOX_KEY: &str = "config_entity_updater";

/// What to do with each entity: `Some(callback)` saves the entities for
/// which it returns `true`; `None` is PHP's default callback (save when
/// `calculateDependencies()` changes the dependencies), not ported: it fails
/// for any entity.
pub type Callback<'f> = Option<&'f mut dyn FnMut(&ConfigEntity) -> bool>;

/// `\Drupal::classResolver(ConfigEntityUpdater::class)->update($sandbox,
/// $entity_type_id, $callback, $continue_on_error)`.
///
/// # Errors
///
/// An unknown or non-config entity type, another entity type in the same
/// sandbox, a config error, or the default callback on an entity.
pub async fn update(
    ctx: &mut UpdateContext<'_>,
    entity_type_id: &str,
    mut callback: Callback<'_>,
    continue_on_error: bool,
) -> Result<Option<String>, UpdateError> {
    let entity_type = core_config_entity_type(entity_type_id).ok_or_else(|| {
        UpdateError::Failed(format!(
            "The provided entity type ID '{entity_type_id}' is not a configuration entity type"
        ))
    })?;
    let storage = ConfigEntityStorage::new(entity_type.clone(), ctx.config);
    if let Some(state) = ctx.sandbox.data.get(SANDBOX_KEY)
        && state.get("entity_type").and_then(Value::as_str) != Some(entity_type_id)
    {
        return Err(UpdateError::Failed(
            "Updating multiple entity types in the same update function is not supported".into(),
        ));
    }
    if ctx.sandbox.data.get(SANDBOX_KEY).is_none() {
        // `$storage->getQuery()->accessCheck(FALSE)->execute()`: IDs in config
        // name order.
        let mut ids = PhpArray::new();
        let mut count = 0;
        for e in storage.load_multiple_override_free(None).await? {
            if let Some(id) = e.id(&entity_type) {
                ids.insert(id.as_str(), Value::str(&id));
                count += 1;
            }
        }
        let mut state = PhpArray::new();
        state.insert("entity_type", Value::str(entity_type_id));
        state.insert("entities", Value::Array(ids));
        state.insert("count", Value::Int(count));
        state.insert("failed_entity_ids", Value::Array(PhpArray::new()));
        ctx.sandbox.data.insert(SANDBOX_KEY, Value::Array(state));
    }
    let Some(Value::Array(mut state)) = ctx.sandbox.data.remove(SANDBOX_KEY) else {
        return Err(UpdateError::Failed("sandbox lost its state".into()));
    };
    let mut remaining: Vec<String> = state
        .get("entities")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|(_, v)| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let count = state.get("count").and_then(Value::as_int).unwrap_or(0);
    // array_splice($entities, 0, $batch_size).
    let take = remaining.len().min(ctx.entity_update_batch_size());
    let batch: Vec<String> = remaining.drain(..take).collect();
    let mut failed: Vec<String> = state
        .get("failed_entity_ids")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|(_, v)| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    for mut entity in storage.load_multiple_override_free(Some(&batch)).await? {
        let result: Result<(), UpdateError> = async {
            let save = match callback.as_mut() {
                Some(cb) => cb(&entity),
                None => {
                    return Err(UpdateError::NotImplemented(format!(
                        "ConfigEntityUpdater default callback (calculateDependencies()) for {entity_type_id}"
                    )));
                }
            };
            if save {
                storage.save(&mut entity).await?;
            }
            Ok(())
        }
        .await;
        if let Err(e) = result {
            if !continue_on_error {
                return Err(e);
            }
            failed.push(entity.id(&entity_type).unwrap_or_default());
        }
    }
    let mut ids = PhpArray::new();
    for id in &remaining {
        ids.insert(id.as_str(), Value::str(id));
    }
    let mut failed_list = PhpArray::new();
    for f in &failed {
        failed_list.push(Value::str(f));
    }
    state.insert("entities", Value::Array(ids));
    state.insert("failed_entity_ids", Value::Array(failed_list));
    ctx.sandbox.data.insert(SANDBOX_KEY, Value::Array(state));
    ctx.sandbox.finished = Some(if remaining.is_empty() || count == 0 {
        1.0
    } else {
        (count as f64 - remaining.len() as f64) / count as f64
    });
    if failed.is_empty() {
        Ok(None)
    } else {
        Ok(Some(format!(
            "Updates failed for the entity type {}, for {}. Check the logs.",
            entity_type.label(),
            failed.join(", ")
        )))
    }
}
