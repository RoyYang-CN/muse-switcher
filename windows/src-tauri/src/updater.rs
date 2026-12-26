use crate::models::UpdateState;
use std::path::PathBuf;

/// Auto-updater is permanently disabled in the hardened Windows build.
/// Zero outbound network requests are ever made to any release server.
#[allow(dead_code)]
pub const UPDATER_DISABLED: bool = true;

pub fn disabled_update_state(current_version: &str) -> UpdateState {
  let mut st = UpdateState::initial(current_version);
  st.status = "disabled".into();
  st.has_update = false;
  st.message = Some("安全精简版已禁用自动更新检查（零外部更新请求）".into());
  st
}

pub async fn fetch_latest_github_release(current_version: &str) -> UpdateState {
  disabled_update_state(current_version)
}

#[allow(dead_code)]
pub async fn download_and_launch_windows_installer<F>(
  _download_url: &str,
  _expected_size: Option<i64>,
  _expected_sha256_hint: Option<&str>,
  _on_progress: F,
) -> Result<PathBuf, String>
where
  F: FnMut(f64, String),
{
  Err("安全精简版已禁用自动更新与安装程序下载".into())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[tokio::test]
  async fn updater_is_hard_disabled_without_network() {
    assert!(UPDATER_DISABLED);
    let st = fetch_latest_github_release("1.9.9").await;
    assert_eq!(st.status, "disabled");
    assert_eq!(st.current_version, "1.9.9");
    assert!(!st.has_update);
    assert!(st.latest_version.is_none());
    assert!(st.release_url.is_none());
    assert!(st.download_url.is_none());
    let dl = download_and_launch_windows_installer(
      "https://example.com/setup.exe",
      None,
      None,
      |_, _| {},
    )
    .await;
    assert!(dl.is_err());
  }
}
