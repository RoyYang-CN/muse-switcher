use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> i64 {
  SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map(|d| d.as_millis() as i64)
    .unwrap_or(0)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaDetail {
  pub plan_label: String,
  pub plan_value: String,
  pub plan_subtext: Option<String>,
  pub plan_used_percent: Option<i32>,
  pub extra_label: Option<String>,
  pub extra_value: Option<String>,
  pub extra_subtext: Option<String>,
  pub extra_used_percent: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MuseAccountRecord {
  pub id: String,
  pub alias: String,
  #[serde(default)]
  pub email: Option<String>,
  #[serde(default)]
  pub display_name: Option<String>,
  #[serde(default)]
  pub note: String,
  #[serde(default = "now_ms")]
  pub created_at_ms: i64,
  #[serde(default)]
  pub auto_alias: bool,
  #[serde(default)]
  pub timezone: Option<String>,
  #[serde(default)]
  pub avatar_url: Option<String>,
  #[serde(default)]
  pub quota_text: Option<String>,
  #[serde(default)]
  pub quota_percent: Option<i32>,
  #[serde(default)]
  pub quota_detail: Option<QuotaDetail>,
  #[serde(default = "default_unknown")]
  pub auth_state: String,
  #[serde(default)]
  pub last_synced_at_ms: Option<i64>,
  #[serde(default)]
  pub pinned: bool,
  #[serde(default)]
  pub tags: Vec<String>,
  #[serde(default)]
  pub email_locked: bool,
}

fn default_unknown() -> String {
  "unknown".to_string()
}

fn default_true() -> bool {
  true
}

fn default_system() -> String {
  "system".to_string()
}

fn default_warm_limit() -> i32 {
  2
}

fn default_sync_mins() -> i32 {
  15
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowBounds {
  pub x: i32,
  pub y: i32,
  pub width: u32,
  pub height: u32,
  #[serde(default)]
  pub maximized: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
  #[serde(default = "default_system")]
  pub theme: String,
  #[serde(default = "default_true")]
  pub minimize_to_tray: bool,
  /// Independent optional auto-approve switch; strictly defaults to false.
  #[serde(default)]
  pub auto_approve: bool,
  #[serde(default = "default_true")]
  pub auto_approve_prefer_single: bool,
  #[serde(default)]
  pub isolate_same_proxy_keep_alive: bool,
  #[serde(default = "default_warm_limit")]
  pub same_proxy_warm_limit: i32,
  #[serde(default = "default_true")]
  pub pause_background_connections: bool,
  #[serde(default = "default_true")]
  pub desktop_notifications: bool,
  #[serde(default = "default_sync_mins")]
  pub silent_sync_interval_mins: i32,
  #[serde(default)]
  pub download_dir: String,
  /// Auto update checks are permanently disabled in the hardened build.
  #[serde(default)]
  pub auto_check_updates: bool,
  #[serde(default)]
  pub window_bounds: Option<WindowBounds>,
}

impl Default for AppSettings {
  fn default() -> Self {
    Self {
      theme: default_system(),
      minimize_to_tray: true,
      auto_approve: false,
      auto_approve_prefer_single: true,
      isolate_same_proxy_keep_alive: false,
      same_proxy_warm_limit: default_warm_limit(),
      pause_background_connections: true,
      desktop_notifications: true,
      silent_sync_interval_mins: default_sync_mins(),
      download_dir: String::new(),
      auto_check_updates: false,
      window_bounds: None,
    }
  }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateState {
  pub status: String,
  pub current_version: String,
  pub latest_version: Option<String>,
  pub has_update: bool,
  pub release_title: Option<String>,
  pub release_notes: Option<String>,
  pub release_url: Option<String>,
  pub download_url: Option<String>,
  pub asset_name: Option<String>,
  pub asset_size: Option<i64>,
  #[serde(default)]
  pub asset_sha256: Option<String>,
  pub published_at: Option<String>,
  pub checked_at_ms: Option<i64>,
  pub progress: f64,
  pub message: Option<String>,
}

impl UpdateState {
  pub fn initial(ver: &str) -> Self {
    Self {
      status: "disabled".to_string(),
      current_version: ver.to_string(),
      latest_version: None,
      has_update: false,
      release_title: None,
      release_notes: None,
      release_url: None,
      download_url: None,
      asset_name: None,
      asset_size: None,
      asset_sha256: None,
      published_at: None,
      checked_at_ms: None,
      progress: 0.0,
      message: Some("安全精简版已禁用自动更新检查".to_string()),
    }
  }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountPageError {
  pub account_id: String,
  pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountBotState {
  pub account_id: String,
  pub status: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub auto_approve_count: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadItemRecord {
  pub id: String,
  pub filename: String,
  pub path: String,
  pub received_bytes: i64,
  pub total_bytes: i64,
  pub status: String,
  pub error: Option<String>,
  pub updated_at_ms: i64,
}

fn default_store_ver() -> i32 {
  3
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MuseStoreFile {
  #[serde(default = "default_store_ver")]
  pub version: i32,
  #[serde(default)]
  pub accounts: Vec<MuseAccountRecord>,
  #[serde(default)]
  pub last_active_account_id: Option<String>,
  #[serde(default)]
  pub settings: AppSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagerSnapshot {
  pub platform: String,
  pub app_version: String,
  pub active_section: String,
  pub accounts: Vec<MuseAccountRecord>,
  pub active_account_id: Option<String>,
  pub warm_account_ids: Vec<String>,
  pub account_errors: Vec<AccountPageError>,
  pub account_bot_states: Vec<AccountBotState>,
  pub syncing_account_ids: Vec<String>,
  pub settings: AppSettings,
  pub notice: Option<String>,
  pub user_data_dir: String,
  pub update_state: UpdateState,
  pub downloads: Vec<DownloadItemRecord>,
}

pub fn create_default_store() -> MuseStoreFile {
  MuseStoreFile {
    version: 3,
    accounts: vec![],
    last_active_account_id: None,
    settings: AppSettings::default(),
  }
}

pub fn load_store(path: &Path) -> MuseStoreFile {
  let Ok(raw) = fs::read_to_string(path) else {
    return create_default_store();
  };
  let Ok(mut parsed) = serde_json::from_str::<MuseStoreFile>(&raw) else {
    return create_default_store();
  };
  // Hard-enforce auto-update disabled even when reading legacy store files.
  parsed.settings.auto_check_updates = false;
  parsed
}

pub fn save_store_atomic(store: &MuseStoreFile, path: &Path) {
  if let Some(dir) = path.parent() {
    let _ = fs::create_dir_all(dir);
  }
  let Ok(json) = serde_json::to_string_pretty(store) else {
    return;
  };
  let tmp = path.with_extension(format!("tmp.{}", uuid::Uuid::new_v4()));
  if fs::write(&tmp, json).is_ok() {
    if fs::rename(&tmp, path).is_err() {
      let _ = fs::copy(&tmp, path);
      let _ = fs::remove_file(&tmp);
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn auto_approve_and_auto_update_default_strictly_false() {
    let settings = AppSettings::default();
    assert!(!settings.auto_approve);
    assert!(settings.auto_approve_prefer_single);
    assert!(!settings.auto_check_updates);

    let store = create_default_store();
    assert!(!store.settings.auto_approve);
    assert!(!store.settings.auto_check_updates);

    let from_empty: AppSettings = serde_json::from_str("{}").unwrap();
    assert!(!from_empty.auto_approve);
    assert!(!from_empty.auto_check_updates);
  }

  #[test]
  fn load_store_forces_auto_check_updates_false_and_ignores_removed_fields() {
    let dir = std::env::temp_dir().join(format!("muse-models-test-{}", uuid::Uuid::new_v4()));
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("store.json");
    fs::write(
      &path,
      r#"{
        "version": 3,
        "accounts": [],
        "groupChats": [{"id": "g1", "name": "legacy"}],
        "relay": {"enabled": true},
        "settings": {
          "autoCheckUpdates": true,
          "theme": "dark"
        }
      }"#,
    )
    .unwrap();
    let loaded = load_store(&path);
    assert_eq!(loaded.settings.theme, "dark");
    assert!(!loaded.settings.auto_approve);
    assert!(!loaded.settings.auto_check_updates);
    let _ = fs::remove_dir_all(&dir);
  }
}
