use super::SwitchResult;
use crate::{app_config::AppType, error::AppError, provider::Provider, store::AppState};
use indexmap::IndexMap;
use serde_json::Value;

pub(super) fn read(app: &AppType) -> Result<IndexMap<String, Value>, AppError> {
    match app {
        AppType::Dsh => crate::dsh_config::get_providers(),
        AppType::WorkBuddy => crate::workbuddy_config::get_providers(),
        _ => unreachable!(),
    }
}

pub(super) fn list(
    state: &AppState,
    app: &AppType,
) -> Result<IndexMap<String, Provider>, AppError> {
    let _guard = futures::executor::block_on(state.proxy_service.lock_switch_for_app(app.as_str()));
    if *app == AppType::Dsh {
        super::initialize_dsh_profiles(state)?;
    }
    let mut saved = state.db.get_all_providers(app.as_str())?;
    match read(app) {
        Ok(native) => {
            for (id, config) in native {
                let mut provider = saved.get(&id).cloned().unwrap_or_else(|| {
                    let name = config
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or(&id)
                        .to_string();
                    let mut row = Provider::with_id(id.clone(), name, config.clone(), None);
                    row.category = Some("custom".into());
                    row.icon = Some(
                        if *app == AppType::Dsh {
                            "deepseek"
                        } else {
                            "workbuddy"
                        }
                        .into(),
                    );
                    row
                });
                provider.settings_config = config;
                state.db.save_provider(app.as_str(), &provider)?;
                saved.insert(id, provider);
            }
        }
        Err(error) => log::warn!(
            "Cannot read {} native providers; keeping saved cards: {error}",
            app.as_str()
        ),
    }
    Ok(saved)
}

fn mutate<T>(
    app: &AppType,
    id: &str,
    config: Option<Value>,
    create: bool,
    commit: impl FnOnce() -> Result<T, AppError>,
) -> Result<T, AppError> {
    match app {
        AppType::Dsh => crate::dsh_config::save_and_commit(id, config, create, commit),
        AppType::WorkBuddy => {
            let path = crate::workbuddy_config::config_path();
            let previous = match std::fs::read(&path) {
                Ok(bytes) => Some(bytes),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => return Err(AppError::io(&path, error)),
            };
            match config.as_ref() {
                Some(config) => crate::workbuddy_config::set_provider(id, config)?,
                None => crate::workbuddy_config::remove_provider(id)?,
            }
            match commit() {
                Ok(value) => Ok(value),
                Err(error) => {
                    let restored = match previous {
                        Some(bytes) => crate::config::atomic_write_private(&path, &bytes),
                        None => std::fs::remove_file(&path).map_err(|e| AppError::io(&path, e)),
                    };
                    restored.map_err(|rollback| {
                        AppError::Config(format!("{error}; WorkBuddy rollback failed: {rollback}"))
                    })?;
                    Err(error)
                }
            }
        }
        _ => unreachable!(),
    }
}

pub(super) fn save(
    state: &AppState,
    app: &AppType,
    original: Option<&str>,
    mut provider: Provider,
    add_to_live: bool,
    update: bool,
) -> Result<bool, AppError> {
    let _guard = futures::executor::block_on(state.proxy_service.lock_switch_for_app(app.as_str()));
    if original.is_some_and(|id| id != provider.id) {
        return Err(AppError::InvalidInput(
            "Remove the native provider before changing its key".into(),
        ));
    }
    match app {
        AppType::Dsh => {
            crate::dsh_config::validate_provider(&provider.id, &provider.settings_config)?
        }
        AppType::WorkBuddy => {
            crate::workbuddy_config::validate_provider(&provider.settings_config)?
        }
        _ => unreachable!(),
    }
    let existing = state.db.get_provider_by_id(&provider.id, app.as_str())?;
    if update != existing.is_some() {
        return Err(AppError::InvalidInput(
            "Provider already exists or was removed; refresh the list".into(),
        ));
    }
    let native = read(app)?;
    if !update
        && (if *app == AppType::Dsh {
            crate::dsh_config::provider_key_exists(&provider.id)?
        } else {
            native.contains_key(&provider.id)
        })
    {
        return Err(AppError::InvalidInput(
            "This provider key is already in the native configuration".into(),
        ));
    }
    provider
        .meta
        .get_or_insert_with(Default::default)
        .live_config_managed = Some(add_to_live || native.contains_key(&provider.id));
    let commit = || {
        state
            .db
            .save_provider(app.as_str(), &provider)
            .map(|_| true)
    };
    if add_to_live || (update && native.contains_key(&provider.id)) {
        mutate(
            app,
            &provider.id,
            Some(provider.settings_config.clone()),
            !update,
            commit,
        )
    } else {
        commit()
    }
}

pub(super) fn enable(state: &AppState, app: &AppType, id: &str) -> Result<SwitchResult, AppError> {
    let _guard = futures::executor::block_on(state.proxy_service.lock_switch_for_app(app.as_str()));
    let row = state
        .db
        .get_provider_by_id(id, app.as_str())?
        .ok_or_else(|| AppError::InvalidInput("Provider not found".into()))?;
    if !read(app)?.contains_key(id) {
        mutate(app, id, Some(row.settings_config), true, || Ok(()))?;
    }
    Ok(SwitchResult::default())
}

pub(super) fn remove(state: &AppState, app: &AppType, id: &str) -> Result<(), AppError> {
    let _guard = futures::executor::block_on(state.proxy_service.lock_switch_for_app(app.as_str()));
    let native = read(app)?;
    let mut provider = state
        .db
        .get_provider_by_id(id, app.as_str())?
        .ok_or_else(|| AppError::InvalidInput("Provider not found".into()))?;
    if let Some(config) = native.get(id) {
        provider.settings_config = config.clone();
    }
    provider
        .meta
        .get_or_insert_with(Default::default)
        .live_config_managed = Some(false);
    mutate(app, id, None, false, || {
        state.db.save_provider(app.as_str(), &provider)
    })
}

pub(super) fn delete(state: &AppState, app: &AppType, id: &str) -> Result<(), AppError> {
    let _guard = futures::executor::block_on(state.proxy_service.lock_switch_for_app(app.as_str()));
    if *app == AppType::WorkBuddy {
        crate::workbuddy_config::remove_provider_from_all_editions(id)?;
        return state.db.delete_provider(app.as_str(), id);
    }
    mutate(app, id, None, false, || {
        state.db.delete_provider(app.as_str(), id)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Arc;

    #[test]
    #[serial_test::serial]
    fn dsh_catalog_and_native_membership_survive_edit_remove_and_readd() {
        let dir = tempfile::tempdir().unwrap();
        let previous = std::env::var_os("DSH_HOME");
        std::env::set_var("DSH_HOME", dir.path());
        let state = AppState::new(Arc::new(crate::database::Database::memory().unwrap()));
        let mut row = Provider::with_id(
            "gateway".into(),
            "Gateway".into(),
            json!({
                "name":"Gateway", "api":"openai-completions", "options":{"baseURL":"https://example.com/v1","apiKey":"test-key"},
                "models":{"test-model":{"name":"Test","limit":{"context":128000,"output":8192}}}
            }),
            None,
        );
        save(&state, &AppType::Dsh, None, row.clone(), true, false).unwrap();
        assert!(read(&AppType::Dsh).unwrap().contains_key("gateway"));
        row.settings_config["options"]["apiKey"] = json!("changed-key");
        save(&state, &AppType::Dsh, Some("gateway"), row, false, true).unwrap();
        assert_eq!(
            read(&AppType::Dsh).unwrap()["gateway"]["options"]["apiKey"],
            "changed-key"
        );
        remove(&state, &AppType::Dsh, "gateway").unwrap();
        assert!(!read(&AppType::Dsh).unwrap().contains_key("gateway"));
        assert!(state
            .db
            .get_provider_by_id("gateway", "dsh")
            .unwrap()
            .is_some());
        enable(&state, &AppType::Dsh, "gateway").unwrap();
        assert_eq!(
            read(&AppType::Dsh).unwrap()["gateway"]["options"]["apiKey"],
            "changed-key"
        );
        delete(&state, &AppType::Dsh, "gateway").unwrap();
        assert!(state
            .db
            .get_provider_by_id("gateway", "dsh")
            .unwrap()
            .is_none());
        match previous {
            Some(value) => std::env::set_var("DSH_HOME", value),
            None => std::env::remove_var("DSH_HOME"),
        }
    }
}
