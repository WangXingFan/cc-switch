use crate::services::workbuddy_account::{
    WorkBuddyAccountManager, WorkBuddyAccountStatus, WorkBuddyLiveState, WorkBuddyQuota,
};
use crate::settings::WorkBuddyEdition;
use std::sync::Arc;
pub struct WorkBuddyAccountState(pub Arc<WorkBuddyAccountManager>);

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkBuddyStatus {
    pub status: WorkBuddyAccountStatus,
    pub live: WorkBuddyLiveState,
}

#[tauri::command]
pub async fn workbuddy_accounts(
    state: tauri::State<'_, WorkBuddyAccountState>,
) -> Result<WorkBuddyStatus, String> {
    let manager = state.0.clone();
    tokio::task::spawn_blocking(move || {
        let edition = crate::workbuddy_config::current_edition();
        Ok(WorkBuddyStatus {
            status: manager.status_for(edition).map_err(|e| e.to_string())?,
            live: manager.live_state_for(edition),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command(rename_all = "camelCase")]
pub async fn workbuddy_account_action(
    action: String,
    account_id: Option<String>,
    state: tauri::State<'_, WorkBuddyAccountState>,
) -> Result<(), String> {
    let manager = state.0.clone();
    tokio::task::spawn_blocking(move || {
        let edition = crate::workbuddy_config::current_edition();
        match action.as_str() {
            "import" => manager.import_current_edition(edition).map(|_| ()),
            "new" => manager.prepare_new_login_edition(edition).map(|_| ()),
            "switch" => manager
                .switch_to_in_edition(account_id.as_deref().ok_or("Missing account")?, edition),
            "remove" => manager.remove(account_id.as_deref().ok_or("Missing account")?),
            _ => return Err("Unknown WorkBuddy action".to_string()),
        }
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command(rename_all = "camelCase")]
pub async fn workbuddy_account_quota(
    account_id: String,
    force: Option<bool>,
    state: tauri::State<'_, WorkBuddyAccountState>,
) -> Result<WorkBuddyQuota, String> {
    crate::services::workbuddy_account::account_quota(
        state.0.clone(),
        account_id,
        force.unwrap_or(false),
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_native_app_live_ids(app: String) -> Result<Vec<String>, String> {
    match app.as_str() {
        "dsh" => crate::dsh_config::get_providers(),
        "workbuddy" => crate::workbuddy_config::get_providers(),
        _ => return Err("Unsupported application".into()),
    }
    .map(|providers| providers.into_keys().collect())
    .map_err(|e| e.to_string())
}

fn try_open_workbuddy_edition(edition: WorkBuddyEdition) -> bool {
    #[cfg(target_os = "macos")]
    {
        let opened = |args: &[&str]| {
            std::process::Command::new("open")
                .args(args)
                .stdin(std::process::Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
        };
        if opened(&["-b", edition.mac_bundle_id()]) {
            return true;
        }
        for app_name in edition.mac_app_names() {
            if opened(&["-a", app_name]) {
                return true;
            }
        }
        false
    }
    #[cfg(windows)]
    {
        let Some(exe) = crate::workbuddy_config::find_windows_exe(edition) else {
            return false;
        };
        std::process::Command::new(&exe)
            .stdin(std::process::Stdio::null())
            .spawn()
            .is_ok()
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        if let Some(bin) = crate::workbuddy_config::find_linux_bin(edition) {
            if std::process::Command::new(bin)
                .stdin(std::process::Stdio::null())
                .spawn()
                .is_ok()
            {
                return true;
            }
        }
        for bin in edition.linux_bin_names() {
            if std::process::Command::new(bin)
                .stdin(std::process::Stdio::null())
                .spawn()
                .is_ok()
            {
                return true;
            }
        }
        false
    }
}

#[tauri::command]
pub async fn workbuddy_account_open_app() -> Result<(), String> {
    tokio::task::spawn_blocking(|| {
        if try_open_workbuddy_edition(crate::workbuddy_config::current_edition()) {
            Ok(())
        } else {
            Err("WorkBuddy is not installed or could not be opened".to_string())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}
