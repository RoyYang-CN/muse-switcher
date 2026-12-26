use crate::models::{
  load_store, now_ms, save_store_atomic, AccountBotState, AccountPageError, DownloadItemRecord,
  ManagerSnapshot, MuseAccountRecord, MuseStoreFile, QuotaDetail, UpdateState, WindowBounds,
};
use crate::muse_scripts;
use crate::updater::{disabled_update_state, fetch_latest_github_release};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::Mutex;
use url::Url;

const SIDEBAR_WIDTH: f64 = 284.0;
const TOP_BAR_HEIGHT: f64 = 44.0;
const ACCOUNT_SUBBAR_HEIGHT: f64 = 44.0;
const SPLIT_HEADER_HEIGHT: f64 = 32.0;
const SPLIT_DIVIDER_WIDTH: f64 = 6.0;
const MAX_WARM_VIEWS: usize = 8;

/// Stage insets measured by the manager webview, in CSS pixels, together
/// with the CSS viewport they were measured in. WebView2 scales the manager
/// UI for the Windows text-size setting (and page zoom), which shrinks the
/// CSS viewport without changing the window's logical size, so CSS values
/// convert back with window_size / viewport_size.
#[derive(Debug, Clone, Copy)]
struct MeasuredStageLayout {
  sidebar_width: Option<f64>,
  stage_top: Option<f64>,
  top_bar_height: Option<f64>,
  viewport_width: f64,
  viewport_height: f64,
}

struct WarmEntry {
  webview_label: String,
  ready: bool,
  is_foreground: bool,
  last_used_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AccountQuotaEval {
  tier: u8,
  effective_used_percent: i32,
}

struct InnerState {
  user_data_dir: PathBuf,
  store_path: PathBuf,
  store: MuseStoreFile,
  active_section: String,
  active_account_id: Option<String>,
  modal_open: bool,
  sidebar_collapsed: bool,
  mini_mode: bool,
  measured_layout: Option<MeasuredStageLayout>,
  pre_mini_size: Option<(f64, f64)>,
  split_secondary_account_id: Option<String>,
  split_ratio: f64,
  active_zoom: HashMap<String, f64>,
  notice: Option<String>,
  update_state: UpdateState,
  warm_pool: HashMap<String, WarmEntry>,
  account_errors: HashMap<String, String>,
  account_bot_states: HashMap<String, String>,
  account_auto_approve_counts: HashMap<String, u32>,
  last_notified_at_ms: HashMap<String, i64>,
  syncing_account_ids: HashSet<String>,
  typed_email_hints: HashMap<String, String>,
  downloads: Vec<DownloadItemRecord>,
  pending_dl_by_url: HashMap<String, VecDeque<(String, PathBuf)>>,
  window_bounds_save_seq: u64,
  window_bounds_dirty: bool,
}

pub struct AppManager {
  inner: Mutex<InnerState>,
  minimize_to_tray_flag: AtomicBool,
  download_dir_cache: std::sync::RwLock<String>,
  layout_watchdog_seq: std::sync::atomic::AtomicU64,
}

fn is_safe_account_id(id: &str) -> bool {
  !id.is_empty()
    && id.len() <= 64
    && id
      .bytes()
      .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn safe_profile_dir(user_data_dir: &std::path::Path, account_id: &str) -> Result<PathBuf, String> {
  if !is_safe_account_id(account_id) {
    return Err("无效的账号 ID".into());
  }
  let profiles_root = user_data_dir.join("profiles");
  let _ = fs::create_dir_all(&profiles_root);
  let target = profiles_root.join(account_id);
  if target.parent() != Some(profiles_root.as_path()) {
    return Err("账号数据目录路径越界".into());
  }
  Ok(target)
}

fn is_safe_external_http_url(raw: &str) -> bool {
  url::Url::parse(raw.trim())
    .ok()
    .map(|u| {
      matches!(u.scheme(), "http" | "https")
        && u.host_str().map(|h| !h.is_empty()).unwrap_or(false)
    })
    .unwrap_or(false)
}

fn evaluate_account_quota(acc: &MuseAccountRecord) -> AccountQuotaEval {
  if let Some(qd) = &acc.quota_detail {
    let plan_used = qd.plan_used_percent.unwrap_or(50).clamp(0, 100);
    if plan_used < 100 {
      return AccountQuotaEval {
        tier: 0,
        effective_used_percent: plan_used,
      };
    }
    if let Some(extra_used) = qd.extra_used_percent {
      let eu = extra_used.clamp(0, 100);
      if eu < 100 {
        return AccountQuotaEval {
          tier: 1,
          effective_used_percent: eu,
        };
      }
    }
    return AccountQuotaEval {
      tier: 3,
      effective_used_percent: 100,
    };
  }
  if let Some(rem) = acc.quota_percent {
    let used = (100 - rem).clamp(0, 100);
    return AccountQuotaEval {
      tier: if used >= 100 { 3 } else { 0 },
      effective_used_percent: used,
    };
  }
  AccountQuotaEval {
    tier: 2,
    effective_used_percent: 50,
  }
}

impl AppManager {
  pub fn new(app_version: &str) -> Self {
    let base = dirs::data_dir()
      .unwrap_or_else(|| PathBuf::from("."))
      .join("MuseSwitcher");
    let _ = fs::create_dir_all(&base);
    let store_path = base.join("muse-switcher-store.json");
    let store = load_store(&store_path);
    let active_account_id = store
      .last_active_account_id
      .clone()
      .filter(|id| store.accounts.iter().any(|a| &a.id == id))
      .or_else(|| store.accounts.first().map(|a| a.id.clone()));

    let minimize_to_tray_flag = AtomicBool::new(store.settings.minimize_to_tray);
    let download_dir_cache = std::sync::RwLock::new(store.settings.download_dir.clone());
    Self {
      minimize_to_tray_flag,
      download_dir_cache,
      layout_watchdog_seq: std::sync::atomic::AtomicU64::new(0),
      inner: Mutex::new(InnerState {
        user_data_dir: base,
        store_path,
        store,
        active_section: "accounts".into(),
        active_account_id,
        modal_open: false,
        sidebar_collapsed: false,
        mini_mode: false,
        measured_layout: None,
        pre_mini_size: None,
        split_secondary_account_id: None,
        split_ratio: 0.5,
        active_zoom: HashMap::new(),
        notice: None,
        update_state: disabled_update_state(app_version),
        warm_pool: HashMap::new(),
        account_errors: HashMap::new(),
        account_bot_states: HashMap::new(),
        account_auto_approve_counts: HashMap::new(),
        last_notified_at_ms: HashMap::new(),
        syncing_account_ids: HashSet::new(),
        typed_email_hints: HashMap::new(),
        downloads: Vec::new(),
        pending_dl_by_url: HashMap::new(),
        window_bounds_save_seq: 0,
        window_bounds_dirty: false,
      }),
    }
  }

  pub fn minimize_to_tray_enabled_fast(&self) -> bool {
    self.minimize_to_tray_flag.load(Ordering::Relaxed)
  }

  pub fn saved_window_bounds_sync(&self) -> Option<WindowBounds> {
    self
      .inner
      .try_lock()
      .ok()
      .and_then(|st| st.store.settings.window_bounds.clone())
  }

  pub fn flush_window_bounds_sync(&self, app: &AppHandle) {
    let Ok(mut st) = self.inner.try_lock() else {
      return;
    };
    if !st.mini_mode {
      if let Some(win) = app.get_window("main") {
        if !win.is_minimized().unwrap_or(false) && win.is_visible().unwrap_or(true) {
          let maximized = win.is_maximized().unwrap_or(false);
          let next_opt = if maximized {
            Some(if let Some(mut existing) = st.store.settings.window_bounds.clone() {
              existing.maximized = true;
              existing
            } else {
              WindowBounds {
                x: 100,
                y: 80,
                width: 1360,
                height: 880,
                maximized: true,
              }
            })
          } else if let (Ok(pos), Ok(size)) = (win.outer_position(), win.inner_size()) {
            if size.width >= 980 && size.height >= 640 && pos.x > -10000 && pos.y > -10000 {
              Some(WindowBounds {
                x: pos.x,
                y: pos.y,
                width: size.width,
                height: size.height,
                maximized: false,
              })
            } else {
              None
            }
          } else {
            None
          };
          if let Some(next) = next_opt {
            if st.store.settings.window_bounds.as_ref() != Some(&next) {
              st.store.settings.window_bounds = Some(next);
              st.window_bounds_dirty = true;
            }
          }
        }
      }
    }
    if st.window_bounds_dirty {
      st.window_bounds_save_seq = st.window_bounds_save_seq.wrapping_add(1);
      save_store_atomic(&st.store, &st.store_path);
      st.window_bounds_dirty = false;
    }
  }

  pub async fn save_window_bounds_from_window(&self, app: &AppHandle, flush_now: bool) {
    let Some(win) = app.get_window("main") else {
      return;
    };
    if win.is_minimized().unwrap_or(false) || !win.is_visible().unwrap_or(true) {
      return;
    }
    let maximized = win.is_maximized().unwrap_or(false);
    let (next_bounds, seq) = {
      let mut st = self.inner.lock().await;
      if st.mini_mode {
        return;
      }
      let next = if maximized {
        if let Some(mut existing) = st.store.settings.window_bounds.clone() {
          existing.maximized = true;
          existing
        } else {
          WindowBounds {
            x: 100,
            y: 80,
            width: 1360,
            height: 880,
            maximized: true,
          }
        }
      } else {
        let Ok(pos) = win.outer_position() else {
          return;
        };
        let Ok(size) = win.inner_size() else {
          return;
        };
        if size.width < 980 || size.height < 640 || pos.x <= -10000 || pos.y <= -10000 {
          return;
        }
        WindowBounds {
          x: pos.x,
          y: pos.y,
          width: size.width,
          height: size.height,
          maximized: false,
        }
      };
      let unchanged = st.store.settings.window_bounds.as_ref() == Some(&next);
      if unchanged && (!flush_now || !st.window_bounds_dirty) {
        return;
      }
      st.store.settings.window_bounds = Some(next.clone());
      st.window_bounds_dirty = true;
      st.window_bounds_save_seq = st.window_bounds_save_seq.wrapping_add(1);
      (next, st.window_bounds_save_seq)
    };
    if !flush_now {
      tokio::time::sleep(Duration::from_millis(600)).await;
    }
    let mut st = self.inner.lock().await;
    if st.window_bounds_dirty
      && st.window_bounds_save_seq == seq
      && st.store.settings.window_bounds.as_ref() == Some(&next_bounds)
    {
      save_store_atomic(&st.store, &st.store_path);
      st.window_bounds_dirty = false;
    }
  }

  fn make_snapshot_locked(&self, st: &InnerState) -> ManagerSnapshot {
    ManagerSnapshot {
      platform: if cfg!(windows) { "win32" } else { "darwin" }.into(),
      app_version: st.update_state.current_version.clone(),
      active_section: st.active_section.clone(),
      accounts: st.store.accounts.clone(),
      active_account_id: st.active_account_id.clone(),
      warm_account_ids: st
        .warm_pool
        .iter()
        .filter(|(k, e)| e.ready || Some((*k).clone()) == st.active_account_id)
        .map(|(k, _)| k.clone())
        .collect(),
      account_errors: st
        .account_errors
        .iter()
        .map(|(k, v)| AccountPageError {
          account_id: k.clone(),
          message: v.clone(),
        })
        .collect(),
      account_bot_states: {
        let mut all_ids: HashSet<String> = st.account_bot_states.keys().cloned().collect();
        for k in st.account_auto_approve_counts.keys() {
          all_ids.insert(k.clone());
        }
        all_ids
          .into_iter()
          .map(|k| AccountBotState {
            status: st
              .account_bot_states
              .get(&k)
              .cloned()
              .unwrap_or_else(|| "idle".into()),
            auto_approve_count: st.account_auto_approve_counts.get(&k).copied(),
            account_id: k,
          })
          .collect()
      },
      syncing_account_ids: st.syncing_account_ids.iter().cloned().collect(),
      settings: st.store.settings.clone(),
      notice: st.notice.clone(),
      user_data_dir: st.user_data_dir.to_string_lossy().to_string(),
      update_state: st.update_state.clone(),
      downloads: st.downloads.clone(),
    }
  }

  fn emit_snapshot_value(app: &AppHandle, snap: &ManagerSnapshot) {
    if let Some(mgr_wv) = app.get_webview("manager") {
      if let Ok(json) = serde_json::to_string(snap) {
        let js = format!("window.__museOnSnapshot && window.__museOnSnapshot({json});");
        let _ = mgr_wv.eval(&js);
      }
    }
  }

  async fn emit_snapshot(&self, app: &AppHandle) -> ManagerSnapshot {
    let snap = {
      let st = self.inner.lock().await;
      self.make_snapshot_locked(&st)
    };
    Self::emit_snapshot_value(app, &snap);
    snap
  }

  async fn persist_and_emit(&self, app: &AppHandle) -> ManagerSnapshot {
    let snap = {
      let st = self.inner.lock().await;
      save_store_atomic(&st.store, &st.store_path);
      self.make_snapshot_locked(&st)
    };
    Self::emit_snapshot_value(app, &snap);
    snap
  }

  fn stage_bounds_for_window(
    app: &AppHandle,
    sidebar_collapsed: bool,
    mini_mode: bool,
    measured: Option<MeasuredStageLayout>,
  ) -> (f64, f64, f64, f64) {
    let (win_w, win_h) = app
      .get_window("main")
      .and_then(|w| {
        let sz = w.inner_size().ok()?;
        let sf = w.scale_factor().ok().unwrap_or(1.0).max(0.5);
        Some(((sz.width as f64) / sf, (sz.height as f64) / sf))
      })
      .unwrap_or((1360.0, 880.0));
    let (fx, fy) = measured
      .map(|m| {
        (
          (win_w / m.viewport_width).clamp(0.5, 2.5),
          (win_h / m.viewport_height).clamp(0.5, 2.5),
        )
      })
      .unwrap_or((1.0, 1.0));
    let left_w = if sidebar_collapsed || mini_mode {
      0.0
    } else {
      measured
        .and_then(|m| m.sidebar_width)
        .map(|v| (v * fx).clamp(120.0, (win_w - 200.0).max(120.0)))
        .unwrap_or(SIDEBAR_WIDTH)
    };
    let top_inset = if mini_mode {
      measured
        .and_then(|m| m.top_bar_height)
        .map(|v| (v * fy).clamp(20.0, 160.0))
        .unwrap_or(TOP_BAR_HEIGHT)
    } else {
      measured
        .and_then(|m| m.stage_top)
        .map(|v| (v * fy).clamp(40.0, (win_h - 200.0).max(40.0)))
        .unwrap_or(TOP_BAR_HEIGHT + ACCOUNT_SUBBAR_HEIGHT)
    };
    let w = (win_w - left_w).max(200.0);
    let h = (win_h - top_inset).max(200.0);
    (left_w, top_inset, w, h)
  }

  fn apply_layout_locked(app: &AppHandle, st: &mut InnerState) {
    let Some(main_win) = app.get_window("main") else {
      return;
    };
    if main_win.is_minimized().unwrap_or(false) {
      return;
    }
    let (win_w, win_h) = main_win
      .inner_size()
      .ok()
      .map(|sz| {
        let sf = main_win.scale_factor().ok().unwrap_or(1.0).max(0.5);
        ((sz.width as f64) / sf, (sz.height as f64) / sf)
      })
      .unwrap_or((1360.0, 880.0));
    if win_w < 100.0 || win_h < 100.0 {
      return;
    }

    if let Some(mgr_wv) = app.get_webview("manager") {
      let _ = mgr_wv.set_bounds(tauri::Rect {
        position: LogicalPosition::new(0.0, 0.0).into(),
        size: LogicalSize::new(win_w, win_h).into(),
      });
    }

    let show_stage =
      st.active_section == "accounts" && !st.modal_open && st.active_account_id.is_some();
    let (left_w, top_inset, stage_w, stage_h) =
      Self::stage_bounds_for_window(app, st.sidebar_collapsed, st.mini_mode, st.measured_layout);
    let split_active = show_stage
      && !st.mini_mode
      && st.split_secondary_account_id.as_deref().is_some_and(|sid| {
        st.active_account_id.as_deref() != Some(sid)
          && st.store.accounts.iter().any(|a| a.id == sid)
      });

    let (pane_top, pane_h, left_pane_w, right_pane_x, right_pane_w) = if split_active {
      let split_header_h =
        SPLIT_HEADER_HEIGHT * (top_inset / (TOP_BAR_HEIGHT + ACCOUNT_SUBBAR_HEIGHT)).clamp(0.5, 2.5);
      let pt = top_inset + split_header_h;
      let ph = (stage_h - split_header_h).max(160.0);
      let usable_w = (stage_w - SPLIT_DIVIDER_WIDTH).max(240.0);
      let lw = (usable_w * st.split_ratio.clamp(0.28, 0.72)).round();
      let rw = (usable_w - lw).max(120.0);
      (pt, ph, lw, left_w + lw + SPLIT_DIVIDER_WIDTH, rw)
    } else {
      (top_inset, stage_h, stage_w, left_w, stage_w)
    };

    for (acc_id, entry) in st.warm_pool.iter_mut() {
      let is_primary = show_stage && st.active_account_id.as_deref() == Some(acc_id.as_str());
      let is_secondary =
        split_active && st.split_secondary_account_id.as_deref() == Some(acc_id.as_str());
      let should_show = is_primary || is_secondary;
      let Some(wv) = app.get_webview(&entry.webview_label) else {
        continue;
      };
      if should_show {
        let became_fg = !entry.is_foreground;
        let (bx, bw) = if is_secondary {
          (right_pane_x, right_pane_w)
        } else {
          (left_w, left_pane_w)
        };
        let _ = wv.set_bounds(tauri::Rect {
          position: LogicalPosition::new(bx, pane_top).into(),
          size: LogicalSize::new(bw, pane_h).into(),
        });
        let _ = wv.show();
        entry.is_foreground = true;
        let _ = wv.eval("window.__museSetBgSuspended && window.__museSetBgSuspended(false);");
        if became_fg && entry.ready {
          let _ = wv.eval(muse_scripts::FOREGROUND_RESUME_REFLOW_JS);
        }
      } else {
        entry.is_foreground = false;
        let _ = wv.hide();
        if st.store.settings.pause_background_connections {
          let _ = wv.eval("window.__museSetBgSuspended && window.__museSetBgSuspended(true);");
        }
      }
    }
  }

  pub async fn recompute_bounds(&self, app: &AppHandle) {
    let mut st = self.inner.lock().await;
    Self::apply_layout_locked(app, &mut st);
  }

  pub(crate) fn schedule_layout_watchdog(self: &Arc<Self>, app: &AppHandle) {
    let seq = self
      .layout_watchdog_seq
      .fetch_add(1, Ordering::SeqCst)
      .wrapping_add(1);
    let mgr = Arc::clone(self);
    let app_c = app.clone();
    tauri::async_runtime::spawn(async move {
      for delay_ms in [300u64, 700u64, 2000u64] {
        tokio::time::sleep(Duration::from_millis(delay_ms)).await;
        if mgr.layout_watchdog_seq.load(Ordering::SeqCst) != seq {
          return;
        }
        mgr.recompute_bounds(&app_c).await;
      }
    });
  }

  async fn eval_json(wv: &tauri::Webview, js: &str) -> Option<Value> {
    let (tx, rx) = tokio::sync::oneshot::channel::<String>();
    let cell = Arc::new(std::sync::Mutex::new(Some(tx)));
    let inner = Arc::clone(&cell);
    wv.eval_with_callback(js, move |raw| {
      if let Some(sender) = inner.lock().unwrap().take() {
        let _ = sender.send(raw);
      }
    })
    .ok()?;
    let raw = tokio::time::timeout(Duration::from_millis(5000), rx)
      .await
      .ok()?
      .ok()?;
    if let Ok(inner_str) = serde_json::from_str::<String>(&raw) {
      if let Ok(v) = serde_json::from_str::<Value>(&inner_str) {
        return Some(v);
      }
    }
    serde_json::from_str::<Value>(&raw).ok()
  }

  fn is_valid_absolute_or_unc_download_path(p: &str) -> bool {
    let bytes = p.as_bytes();
    if bytes.len() >= 3
      && bytes[0].is_ascii_alphabetic()
      && bytes[1] == b':'
      && (bytes[2] == b'\\' || bytes[2] == b'/')
    {
      return true;
    }
    if let Some(rest) = p.strip_prefix("\\\\") {
      let mut parts = rest.split('\\').filter(|s| !s.is_empty());
      return parts.next().is_some() && parts.next().is_some();
    }
    #[cfg(not(windows))]
    if p.starts_with('/') {
      return true;
    }
    false
  }

  fn validate_download_dir(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
      return Ok(String::new());
    }
    if trimmed.bytes().any(|b| b < 0x20 || b == 0x7f) {
      return Err("下载目录路径包含非法控制字符".into());
    }
    if !Self::is_valid_absolute_or_unc_download_path(trimmed) {
      return Err(
        "下载目录必须是绝对路径（例如 D:\\Downloads）或 UNC 路径（例如 \\\\server\\share）".into(),
      );
    }
    let pb = PathBuf::from(trimmed);
    if pb.exists() {
      if !pb.is_dir() {
        return Err("该路径是一个文件而非文件夹".into());
      }
    } else if let Err(e) = fs::create_dir_all(&pb) {
      return Err(format!("无法创建或访问下载目录：{e}"));
    }
    Ok(trimmed.to_string())
  }

  fn effective_downloads_dir(custom: &str) -> PathBuf {
    let trimmed = custom.trim();
    if !trimmed.is_empty() && Self::is_valid_absolute_or_unc_download_path(trimmed) {
      let pb = PathBuf::from(trimmed);
      if pb.is_dir() || (!pb.exists() && fs::create_dir_all(&pb).is_ok()) {
        return pb;
      }
    }
    dirs::download_dir().unwrap_or_else(std::env::temp_dir)
  }

  fn unique_downloads_dest(suggested: &str, custom_dir: &str) -> PathBuf {
    let dl_dir = Self::effective_downloads_dir(custom_dir);
    let _ = fs::create_dir_all(&dl_dir);
    let base_name = std::path::Path::new(suggested.trim())
      .file_name()
      .and_then(|s| s.to_str())
      .unwrap_or("");
    let raw_clean: String = base_name
      .chars()
      .filter(|c| !c.is_control())
      .map(|c| match c {
        '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
        _ => c,
      })
      .collect();
    let clean = raw_clean.trim_start_matches('.').trim().to_string();
    let safe = if clean.is_empty() || clean == "." || clean == ".." {
      format!("muse-file-{}", now_ms())
    } else {
      clean
    };
    let mut candidate = dl_dir.join(&safe);
    if !candidate.exists() {
      return candidate;
    }
    let stem = candidate
      .file_stem()
      .and_then(|s| s.to_str())
      .unwrap_or("muse-file")
      .to_string();
    let ext = candidate
      .extension()
      .and_then(|s| s.to_str())
      .map(|s| s.to_string());
    for n in 1..999 {
      let name = match &ext {
        Some(e) => format!("{stem} ({n}).{e}"),
        None => format!("{stem} ({n})"),
      };
      candidate = dl_dir.join(name);
      if !candidate.exists() {
        return candidate;
      }
    }
    let ts_name = match &ext {
      Some(e) => format!("{stem}-{}.{e}", now_ms()),
      None => format!("{stem}-{}", now_ms()),
    };
    dl_dir.join(ts_name)
  }

  fn effective_warm_limit(st: &InnerState) -> usize {
    if st.store.settings.isolate_same_proxy_keep_alive {
      return 1;
    }
    st.store
      .settings
      .same_proxy_warm_limit
      .clamp(1, MAX_WARM_VIEWS as i32) as usize
  }

  fn reclaim_idle_background_views_locked(
    app: &AppHandle,
    st: &mut InnerState,
    force_all: bool,
  ) -> usize {
    if !force_all && !st.store.settings.pause_background_connections {
      return 0;
    }
    let now = now_ms();
    let threshold_ms: i64 = if force_all { 0 } else { 4 * 60 * 1000 };
    let to_evict: Vec<String> = st
      .warm_pool
      .iter()
      .filter(|(acc_id, entry)| {
        if st.active_account_id.as_deref() == Some(acc_id.as_str()) {
          return false;
        }
        if st.split_secondary_account_id.as_deref() == Some(acc_id.as_str()) {
          return false;
        }
        if entry.is_foreground {
          return false;
        }
        if st.syncing_account_ids.contains(*acc_id) {
          return false;
        }
        if !force_all {
          if let Some(bot) = st.account_bot_states.get(*acc_id) {
            if bot == "working" || bot == "needs_auth" {
              return false;
            }
          }
        }
        force_all || (now - entry.last_used_ms >= threshold_ms)
      })
      .map(|(k, _)| k.clone())
      .collect();
    let count = to_evict.len();
    for id in to_evict {
      if let Some(rem) = st.warm_pool.remove(&id) {
        if let Some(wv) = app.get_webview(&rem.webview_label) {
          let _ = wv.close();
        }
      }
    }
    count
  }

  fn enforce_warm_limit_locked(
    app: &AppHandle,
    st: &mut InnerState,
    target_id: &str,
    reserving: bool,
  ) {
    let limit = Self::effective_warm_limit(st).min(MAX_WARM_VIEWS);
    let extra = if reserving && !st.warm_pool.contains_key(target_id) {
      1
    } else {
      0
    };
    while st.warm_pool.len() + extra > limit {
      let victim = st
        .warm_pool
        .iter()
        .filter(|(k, _)| {
          k.as_str() != target_id
            && st.active_account_id.as_deref() != Some(k.as_str())
            && st.split_secondary_account_id.as_deref() != Some(k.as_str())
        })
        .min_by_key(|(_, e)| e.last_used_ms)
        .map(|(k, _)| k.clone());
      let Some(vid) = victim else { break };
      if let Some(removed) = st.warm_pool.remove(&vid) {
        if let Some(wv) = app.get_webview(&removed.webview_label) {
          let _ = wv.close();
        }
      }
    }
  }

  async fn ensure_account_view(
    self: &Arc<Self>,
    app: &AppHandle,
    account_id: &str,
    foreground: bool,
  ) -> Result<String, String> {
    let (acc, profile_dir, sidebar_collapsed, mini_mode, measured_layout) = {
      let mut st = self.inner.lock().await;
      let acc = st
        .store
        .accounts
        .iter()
        .find(|a| a.id == account_id)
        .cloned()
        .ok_or_else(|| "账号不存在".to_string())?;
      if let Some(entry) = st.warm_pool.get_mut(account_id) {
        entry.last_used_ms = now_ms();
        let lbl = entry.webview_label.clone();
        if foreground {
          Self::apply_layout_locked(app, &mut st);
        }
        return Ok(lbl);
      }
      Self::enforce_warm_limit_locked(app, &mut st, account_id, true);
      let prof = safe_profile_dir(&st.user_data_dir, &acc.id)?;
      let _ = fs::create_dir_all(&prof);
      (acc, prof, st.sidebar_collapsed, st.mini_mode, st.measured_layout)
    };

    let label = format!("acc-{}", acc.id);
    let main_win = app
      .get_window("main")
      .ok_or_else(|| "主窗口不存在".to_string())?;
    let (left_w, top_inset, stage_w, stage_h) =
      Self::stage_bounds_for_window(app, sidebar_collapsed, mini_mode, measured_layout);

    let url = Url::parse("https://muse.ai/").unwrap();
    let mut builder = tauri::webview::WebviewBuilder::new(
      label.clone(),
      tauri::WebviewUrl::External(url),
    )
    .disable_drag_drop_handler()
    .data_directory(profile_dir)
    .focused(foreground)
    .additional_browser_args(
      "--disable-popup-blocking --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection",
    )
    .on_new_window(|url, _features| {
      let scheme = url.scheme();
      if scheme == "https" || scheme == "http" || scheme == "about" {
        tauri::webview::NewWindowResponse::Allow
      } else {
        tauri::webview::NewWindowResponse::Deny
      }
    })
    .initialization_script(muse_scripts::BACKGROUND_RAF_INIT_JS)
    .initialization_script(muse_scripts::BACKGROUND_SUSPEND_INIT_JS)
    .initialization_script(muse_scripts::NET_HOOK_INIT_JS)
    .initialization_script(muse_scripts::RUNTIME_INIT_JS);

    if let Some(tz) = acc.timezone.as_deref().filter(|s| !s.trim().is_empty()) {
      builder = builder.initialization_script(&muse_scripts::timezone_override_js(tz));
    }

    let mgr_dl = Arc::clone(self);
    let app_dl = app.clone();
    builder = builder.on_download(move |_wv, event| mgr_dl.handle_download_event(&app_dl, event));

    let mgr_load = Arc::clone(self);
    let app_load = app.clone();
    let acc_id_load = acc.id.clone();
    builder = builder.on_page_load(move |_wv, payload| {
      if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
        let mgr_c = Arc::clone(&mgr_load);
        let app_c = app_load.clone();
        let aid = acc_id_load.clone();
        tauri::async_runtime::spawn(async move {
          {
            let mut st = mgr_c.inner.lock().await;
            if let Some(e) = st.warm_pool.get_mut(&aid) {
              e.ready = true;
            }
          }
          mgr_c.sync_auto_approve_to_account(&app_c, &aid).await;
          mgr_c.probe_account_view(&app_c, &aid).await;
        });
      }
    });

    let wv = main_win
      .add_child(
        builder,
        LogicalPosition::new(left_w, top_inset),
        LogicalSize::new(stage_w, stage_h),
      )
      .map_err(|e| format!("创建账号视图失败：{e}"))?;

    if !foreground {
      let _ = wv.hide();
    }

    {
      let mut st = self.inner.lock().await;
      st.warm_pool.insert(
        acc.id.clone(),
        WarmEntry {
          webview_label: label.clone(),
          ready: false,
          is_foreground: foreground,
          last_used_ms: now_ms(),
        },
      );
      Self::apply_layout_locked(app, &mut st);
    }
    self.emit_snapshot(app).await;
    Ok(label)
  }

  fn handle_download_event(
    self: &Arc<Self>,
    app: &AppHandle,
    event: tauri::webview::DownloadEvent<'_>,
  ) -> bool {
    match event {
      tauri::webview::DownloadEvent::Requested { url, destination } => {
        let suggested = destination
          .file_name()
          .and_then(|n| n.to_str())
          .map(|s| s.to_string())
          .or_else(|| {
            url
              .path_segments()
              .and_then(|s| s.last())
              .filter(|s| !s.is_empty())
              .map(|s| s.to_string())
          })
          .unwrap_or_else(|| format!("muse-file-{}", now_ms()));
        let custom_dir = self
          .download_dir_cache
          .read()
          .ok()
          .map(|g| g.clone())
          .unwrap_or_default();
        let dest = Self::unique_downloads_dest(&suggested, &custom_dir);
        *destination = dest.clone();
        let dl_id = uuid::Uuid::new_v4().to_string();
        let url_key = url.as_str().to_string();
        let fname = dest
          .file_name()
          .and_then(|n| n.to_str())
          .unwrap_or("file")
          .to_string();
        let path_str = dest.to_string_lossy().to_string();

        let mgr = Arc::clone(self);
        let app_c = app.clone();
        tauri::async_runtime::spawn(async move {
          {
            let mut st = mgr.inner.lock().await;
            st.pending_dl_by_url
              .entry(url_key)
              .or_default()
              .push_back((dl_id.clone(), dest.clone()));
            st.downloads.insert(
              0,
              DownloadItemRecord {
                id: dl_id.clone(),
                filename: fname,
                path: path_str,
                received_bytes: 0,
                total_bytes: 0,
                status: "downloading".into(),
                error: None,
                updated_at_ms: now_ms(),
              },
            );
            if st.downloads.len() > 12 {
              st.downloads.truncate(12);
            }
          }
          mgr.emit_snapshot(&app_c).await;
          loop {
            tokio::time::sleep(Duration::from_millis(180)).await;
            let mut changed = false;
            let still_active = {
              let mut st = mgr.inner.lock().await;
              if let Some(item) = st.downloads.iter_mut().find(|d| d.id == dl_id) {
                if item.status != "downloading" {
                  false
                } else {
                  if let Ok(meta) = fs::metadata(&item.path) {
                    let sz = meta.len() as i64;
                    if sz != item.received_bytes {
                      item.received_bytes = sz;
                      item.updated_at_ms = now_ms();
                      changed = true;
                    }
                  }
                  true
                }
              } else {
                false
              }
            };
            if changed {
              mgr.emit_snapshot(&app_c).await;
            }
            if !still_active {
              break;
            }
          }
        });
        true
      }
      tauri::webview::DownloadEvent::Finished { url, path, success } => {
        let url_key = url.as_str().to_string();
        let mgr = Arc::clone(self);
        let app_c = app.clone();
        tauri::async_runtime::spawn(async move {
          {
            let mut st = mgr.inner.lock().await;
            let popped = st
              .pending_dl_by_url
              .get_mut(&url_key)
              .and_then(VecDeque::pop_front);
            if let Some((dl_id, planned)) = popped {
              let final_path = path.unwrap_or(planned);
              let final_size = fs::metadata(&final_path).map(|m| m.len() as i64).unwrap_or(0);
              if let Some(item) = st.downloads.iter_mut().find(|d| d.id == dl_id) {
                item.path = final_path.to_string_lossy().to_string();
                if success {
                  item.status = "done".into();
                  item.received_bytes = final_size.max(item.received_bytes);
                  item.total_bytes = final_size.max(item.total_bytes);
                  item.error = None;
                } else if item.status != "canceled" {
                  item.status = "error".into();
                  item.error = Some("下载未完成".into());
                }
                item.updated_at_ms = now_ms();
              }
            }
          }
          mgr.emit_snapshot(&app_c).await;
        });
        true
      }
      _ => true,
    }
  }

  async fn sync_auto_approve_to_account(&self, app: &AppHandle, account_id: &str) {
    let (label, js) = {
      let st = self.inner.lock().await;
      let Some(entry) = st.warm_pool.get(account_id) else {
        return;
      };
      let auto_enabled = st.store.settings.auto_approve;
      let prefer_single = st.store.settings.auto_approve_prefer_single;
      let js = format!(
        "(() => {{ window.__museAutoApprove = {}; window.__museAutoApprovePreferAlways = {}; window.__museAutoApproveAllPermissions = false; window.__museAutoApproveCooldownMs = 4000; window.__museAutoApproveExtraDanger = \"\"; }})();",
        if auto_enabled { "true" } else { "false" },
        if prefer_single { "false" } else { "true" },
      );
      (entry.webview_label.clone(), js)
    };
    if let Some(wv) = app.get_webview(&label) {
      let _ = wv.eval(&js);
    }
  }

  async fn sync_auto_approve_to_all(&self, app: &AppHandle) {
    let ids: Vec<String> = self.inner.lock().await.warm_pool.keys().cloned().collect();
    for id in ids {
      self.sync_auto_approve_to_account(app, &id).await;
    }
  }

  pub async fn probe_account_view(self: &Arc<Self>, app: &AppHandle, account_id: &str) {
    let label = {
      let st = self.inner.lock().await;
      match st.warm_pool.get(account_id) {
        Some(e) => e.webview_label.clone(),
        None => return,
      }
    };
    let Some(wv) = app.get_webview(&label) else {
      return;
    };
    let Some(obj) = Self::eval_json(&wv, muse_scripts::IDENTITY_PROBE_JS).await else {
      return;
    };

    let mut changed = false;
    {
      let mut st = self.inner.lock().await;
      let Some(idx) = st.store.accounts.iter().position(|a| a.id == account_id) else {
        return;
      };
      if let Some(typed) = obj.get("typed").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        st.typed_email_hints.insert(account_id.into(), typed.into());
      }
      if let Some(pe) = obj.get("pageError").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        if st.account_errors.get(account_id).map(String::as_str) != Some(pe) {
          st.account_errors.insert(account_id.into(), pe.into());
          changed = true;
        }
      } else if st.account_errors.remove(account_id).is_some() {
        changed = true;
      }

      let bot_status = obj
        .get("botStatus")
        .and_then(|v| v.as_str())
        .unwrap_or("idle");
      let prev_bot_status = st
        .account_bot_states
        .get(account_id)
        .cloned()
        .unwrap_or_else(|| "idle".into());
      if prev_bot_status != bot_status {
        let alias = st.store.accounts[idx].alias.clone();
        st.account_bot_states
          .insert(account_id.into(), bot_status.into());
        changed = true;
        if let Some((n_title, n_body)) = Self::prepare_bot_transition_notification_locked(
          app,
          &mut st,
          account_id,
          &alias,
          &prev_bot_status,
          bot_status,
        ) {
          let app_n = app.clone();
          tauri::async_runtime::spawn_blocking(move || {
            let _ = app_n
              .notification()
              .builder()
              .title(&n_title)
              .body(&n_body)
              .show();
          });
        }
      }
      if let Some(cnt) = obj
        .get("autoApproveCount")
        .and_then(|v| v.as_u64())
        .map(|n| n as u32)
      {
        if st.account_auto_approve_counts.get(account_id).copied() != Some(cnt) {
          st.account_auto_approve_counts.insert(account_id.into(), cnt);
          changed = true;
        }
      }

      if obj.get("loggedOut").and_then(|v| v.as_bool()) == Some(true) {
        if st.store.accounts[idx].auth_state != "logged_out" {
          st.store.accounts[idx].auth_state = "logged_out".into();
          changed = true;
        }
      } else if obj.get("auth").and_then(|v| v.as_bool()) == Some(true) {
        if st.store.accounts[idx].auth_state != "authenticated" {
          st.store.accounts[idx].auth_state = "authenticated".into();
          changed = true;
        }
      }

      let email_auth = obj.get("emailAuthoritative").and_then(|v| v.as_bool()) == Some(true);
      let typed = if obj.get("auth").and_then(|v| v.as_bool()) == Some(true) {
        st.typed_email_hints.get(account_id).cloned()
      } else {
        None
      };
      let detected_email = obj
        .get("email")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(String::from)
        .or_else(|| typed.clone());
      if let Some(email) = detected_email {
        let is_authoritative = email_auth || (typed.as_deref() == Some(email.as_str()));
        let can_update = st.store.accounts[idx].email.is_none()
          || (is_authoritative && !st.store.accounts[idx].email_locked);
        if can_update && st.store.accounts[idx].email.as_deref() != Some(email.as_str()) {
          st.store.accounts[idx].email = Some(email.clone());
          if st.store.accounts[idx].auto_alias
            || st.store.accounts[idx].alias.starts_with("待登录账号")
            || st.store.accounts[idx].alias.starts_with("Muse 账号")
          {
            st.store.accounts[idx].alias = email;
            st.store.accounts[idx].auto_alias = true;
          }
          changed = true;
        }
      }

      if let Some(dn) = obj
        .get("displayName")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
      {
        if st.store.accounts[idx].display_name.as_deref() != Some(dn) {
          st.store.accounts[idx].display_name = Some(dn.into());
          changed = true;
        }
      }
      if let Some(av) = obj
        .get("avatar")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
      {
        if st.store.accounts[idx].avatar_url.as_deref() != Some(av) {
          st.store.accounts[idx].avatar_url = Some(av.into());
          changed = true;
        }
      }
      if let Some(qd_val) = obj.get("quotaDetail").filter(|v| !v.is_null()) {
        if let Ok(qd) = serde_json::from_value::<QuotaDetail>(qd_val.clone()) {
          if st.store.accounts[idx].quota_detail.as_ref() != Some(&qd) {
            st.store.accounts[idx].quota_text = obj
              .get("quotaText")
              .and_then(|v| v.as_str())
              .map(String::from)
              .or_else(|| Some(qd.plan_value.clone()));
            st.store.accounts[idx].quota_percent =
              obj.get("quotaPct").and_then(|v| v.as_i64()).map(|n| n as i32);
            st.store.accounts[idx].quota_detail = Some(qd);
            st.store.accounts[idx].last_synced_at_ms = Some(now_ms());
            changed = true;
          }
        }
      }
    }
    if changed {
      self.persist_and_emit(app).await;
    }
  }

  pub async fn probe_background_bot_status(&self, app: &AppHandle, account_id: &str) {
    let label = {
      let st = self.inner.lock().await;
      match st.warm_pool.get(account_id) {
        Some(e) if e.ready => e.webview_label.clone(),
        _ => return,
      }
    };
    let Some(wv) = app.get_webview(&label) else {
      return;
    };
    let Some(val) = Self::eval_json(&wv, muse_scripts::LIGHT_BOT_STATUS_PROBE_JS).await else {
      return;
    };
    let (status_owned, cnt_opt): (String, Option<u32>) = if let Some(s) = val.as_str() {
      let trimmed = s.trim();
      if trimmed.starts_with('{') {
        if let Ok(obj) = serde_json::from_str::<Value>(trimmed) {
          (
            obj
              .get("status")
              .and_then(|v| v.as_str())
              .unwrap_or("")
              .to_string(),
            obj
              .get("autoApproveCount")
              .and_then(|v| v.as_u64())
              .map(|n| n as u32),
          )
        } else {
          (String::new(), None)
        }
      } else {
        (trimmed.to_string(), None)
      }
    } else if let Some(obj) = val.as_object() {
      (
        obj
          .get("status")
          .and_then(|v| v.as_str())
          .unwrap_or("")
          .to_string(),
        obj
          .get("autoApproveCount")
          .and_then(|v| v.as_u64())
          .map(|n| n as u32),
      )
    } else {
      return;
    };
    let valid_status = matches!(status_owned.as_str(), "idle" | "working" | "needs_auth");
    let (changed, pending_toast) = {
      let mut st = self.inner.lock().await;
      let mut c = false;
      let mut toast: Option<(String, String)> = None;
      if valid_status {
        let prev_status = st
          .account_bot_states
          .get(account_id)
          .cloned()
          .unwrap_or_else(|| "idle".into());
        if prev_status != status_owned {
          let alias = st
            .store
            .accounts
            .iter()
            .find(|a| a.id == account_id)
            .map(|a| a.alias.clone())
            .unwrap_or_else(|| account_id.to_string());
          st.account_bot_states
            .insert(account_id.into(), status_owned.clone());
          c = true;
          toast = Self::prepare_bot_transition_notification_locked(
            app,
            &mut st,
            account_id,
            &alias,
            &prev_status,
            &status_owned,
          );
        }
      }
      if let Some(cnt) = cnt_opt {
        if st.account_auto_approve_counts.get(account_id).copied() != Some(cnt) {
          st.account_auto_approve_counts.insert(account_id.into(), cnt);
          c = true;
        }
      }
      (c, toast)
    };
    if let Some((n_title, n_body)) = pending_toast {
      let app_n = app.clone();
      tauri::async_runtime::spawn_blocking(move || {
        let _ = app_n
          .notification()
          .builder()
          .title(&n_title)
          .body(&n_body)
          .show();
      });
    }
    if changed {
      self.emit_snapshot(app).await;
    }
  }

  fn prepare_bot_transition_notification_locked(
    app: &AppHandle,
    st: &mut InnerState,
    account_id: &str,
    alias: &str,
    prev: &str,
    next: &str,
  ) -> Option<(String, String)> {
    if !st.store.settings.desktop_notifications {
      return None;
    }
    let is_completion = prev == "working" && next == "idle";
    let is_auth = prev != "needs_auth" && next == "needs_auth";
    if !is_completion && !is_auth {
      return None;
    }
    let is_fg_account = st.active_section == "accounts"
      && (st.active_account_id.as_deref() == Some(account_id)
        || st.split_secondary_account_id.as_deref() == Some(account_id));
    let window_hidden_or_unfocused = app
      .get_window("main")
      .map(|w| {
        !w.is_visible().unwrap_or(false)
          || w.is_minimized().unwrap_or(false)
          || !w.is_focused().unwrap_or(false)
      })
      .unwrap_or(true);
    if is_fg_account && !window_hidden_or_unfocused {
      return None;
    }
    let now = now_ms();
    let throttle_key = format!("{account_id}:{next}");
    if let Some(&last_ts) = st.last_notified_at_ms.get(&throttle_key) {
      if now - last_ts < 15_000 {
        return None;
      }
    }
    st.last_notified_at_ms.insert(throttle_key, now);
    let (title, body) = if is_auth {
      (
        "Muse 等待授权确认".to_string(),
        format!("{alias} 需要你前往页面点击确认"),
      )
    } else {
      (
        "Muse 任务已完成".to_string(),
        format!("{alias} 已完成当前回复"),
      )
    };
    Some((title, body))
  }

  pub async fn run_startup_tasks(self: &Arc<Self>, app: &AppHandle) {
    let active = {
      let st = self.inner.lock().await;
      st.active_account_id.clone()
    };
    if let Some(aid) = active {
      let _ = self.ensure_account_view(app, &aid, true).await;
    }

    // 5s live probe loop (foreground identity/quota/avatar sync + lightweight background needs_auth check)
    let mgr_probe = Arc::clone(self);
    let app_probe = app.clone();
    tauri::async_runtime::spawn(async move {
      let mut idle_ticks: u32 = 0;
      loop {
        tokio::time::sleep(Duration::from_secs(5)).await;
        let window_hidden = app_probe
          .get_window("main")
          .map(|w| !w.is_visible().unwrap_or(true) || w.is_minimized().unwrap_or(false))
          .unwrap_or(true);
        let (fg, bg_ids, has_active_work) = {
          let st = mgr_probe.inner.lock().await;
          let fg = st.active_account_id.clone();
          let bgs: Vec<String> = st
            .warm_pool
            .iter()
            .filter(|(k, e)| Some((*k).clone()) != fg && e.ready)
            .map(|(k, _)| k.clone())
            .collect();
          let auto_approve_active = st.store.settings.auto_approve;
          let active_work = auto_approve_active
            || st
              .account_bot_states
              .values()
              .any(|s| s == "working" || s == "needs_auth");
          (fg, bgs, active_work)
        };
        if window_hidden && !has_active_work {
          idle_ticks = idle_ticks.wrapping_add(1);
          if idle_ticks % 4 != 0 {
            continue;
          }
        } else {
          idle_ticks = 0;
        }
        if let Some(id) = fg {
          mgr_probe.probe_account_view(&app_probe, &id).await;
        }
        for bg in bg_ids {
          mgr_probe.probe_background_bot_status(&app_probe, &bg).await;
        }
        let freed = {
          let mut st = mgr_probe.inner.lock().await;
          Self::reclaim_idle_background_views_locked(&app_probe, &mut st, false)
        };
        if freed > 0 {
          let _ = mgr_probe.emit_snapshot(&app_probe).await;
        }
      }
    });
  }

  pub async fn dispatch(
    self: &Arc<Self>,
    app: &AppHandle,
    method: &str,
    args: Vec<Value>,
  ) -> Result<Value, String> {
    let arg0 = args.first().cloned().unwrap_or(Value::Null);
    let arg1 = args.get(1).cloned().unwrap_or(Value::Null);

    match method {
      "getSnapshot" => {
        let st = self.inner.lock().await;
        Ok(serde_json::to_value(self.make_snapshot_locked(&st)).unwrap_or(Value::Null))
      }

      "setSection" => {
        let raw_sec = arg0.as_str().unwrap_or("accounts");
        let sec = if raw_sec == "settings" {
          "settings".to_string()
        } else {
          "accounts".to_string()
        };
        let active_to_open = {
          let mut st = self.inner.lock().await;
          st.active_section = sec.clone();
          st.notice = None;
          if sec == "accounts" {
            st.active_account_id.clone()
          } else {
            None
          }
        };
        if let Some(aid) = active_to_open {
          let _ = self.ensure_account_view(app, &aid, true).await;
        }
        {
          let mut st = self.inner.lock().await;
          Self::apply_layout_locked(app, &mut st);
        }
        if sec == "accounts" {
          self.schedule_layout_watchdog(app);
        }
        Ok(serde_json::to_value(self.emit_snapshot(app).await).unwrap())
      }

      "setModalOpen" => {
        let open = arg0.as_bool().unwrap_or(false);
        {
          let mut st = self.inner.lock().await;
          st.modal_open = open;
          Self::apply_layout_locked(app, &mut st);
        }
        if !open {
          self.schedule_layout_watchdog(app);
        }
        Ok(Value::Bool(true))
      }

      "setSidebarCollapsed" => {
        let collapsed = arg0.as_bool().unwrap_or(false);
        {
          let mut st = self.inner.lock().await;
          st.sidebar_collapsed = collapsed;
          Self::apply_layout_locked(app, &mut st);
        }
        Ok(Value::Bool(true))
      }

      "reportStageLayout" => {
        let num = |k: &str| {
          arg0
            .get(k)
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite() && *v > 0.0)
        };
        if let (Some(vw), Some(vh)) = (num("viewportWidth"), num("viewportHeight")) {
          let mut st = self.inner.lock().await;
          let prev = st.measured_layout;
          st.measured_layout = Some(MeasuredStageLayout {
            sidebar_width: num("sidebarWidth").or(prev.and_then(|p| p.sidebar_width)),
            stage_top: num("stageTop").or(prev.and_then(|p| p.stage_top)),
            top_bar_height: num("topBarHeight").or(prev.and_then(|p| p.top_bar_height)),
            viewport_width: vw,
            viewport_height: vh,
          });
          Self::apply_layout_locked(app, &mut st);
        }
        Ok(Value::Bool(true))
      }

      "startWindowDrag" => {
        if let Some(win) = app.get_window("main") {
          let _ = win.start_dragging();
        }
        Ok(Value::Bool(true))
      }

      "toggleWindowZoom" => {
        if let Some(win) = app.get_window("main") {
          if win.is_maximized().unwrap_or(false) {
            let _ = win.unmaximize();
          } else {
            let _ = win.maximize();
          }
        }
        Ok(Value::Bool(true))
      }

      "setMiniMode" => {
        let next = arg0.as_bool().unwrap_or(false);
        let mut st = self.inner.lock().await;
        if next != st.mini_mode {
          st.mini_mode = next;
          if let Some(win) = app.get_window("main") {
            if next {
              if let (Ok(sz), Ok(sf)) = (win.inner_size(), win.scale_factor()) {
                let sf = sf.max(0.5);
                st.pre_mini_size = Some(((sz.width as f64) / sf, (sz.height as f64) / sf));
              }
              let _ = win.unmaximize();
              let _ = win.set_min_size(Some(tauri::Size::Logical(LogicalSize::new(360.0, 500.0))));
              let _ = win.set_size(tauri::Size::Logical(LogicalSize::new(420.0, 680.0)));
              let _ = win.set_always_on_top(true);
            } else {
              let _ = win.set_always_on_top(false);
              let _ = win.set_min_size(Some(tauri::Size::Logical(LogicalSize::new(980.0, 640.0))));
              let (rw, rh) = st.pre_mini_size.unwrap_or((1360.0, 880.0));
              let _ = win.set_size(tauri::Size::Logical(LogicalSize::new(rw, rh)));
            }
          }
          Self::apply_layout_locked(app, &mut st);
        }
        Ok(json!({ "mini": st.mini_mode }))
      }

      "setSplitView" => {
        let raw_id = arg0.as_str().unwrap_or("").trim().to_string();
        let raw_ratio = arg1.as_f64().unwrap_or(-1.0);
        let ensure_id: Option<String> = {
          let mut st = self.inner.lock().await;
          if raw_ratio > 0.0 {
            st.split_ratio = raw_ratio.clamp(0.28, 0.72);
          }
          if raw_id.is_empty() {
            st.split_secondary_account_id = None;
            None
          } else if st.store.accounts.iter().any(|a| a.id == raw_id)
            && st.active_account_id.as_deref() != Some(raw_id.as_str())
          {
            st.split_secondary_account_id = Some(raw_id.clone());
            Some(raw_id)
          } else {
            None
          }
        };
        if let Some(sec_id) = ensure_id {
          let _ = self.ensure_account_view(app, &sec_id, true).await;
        }
        let mut st = self.inner.lock().await;
        Self::apply_layout_locked(app, &mut st);
        Ok(json!({
          "secondaryAccountId": st.split_secondary_account_id,
          "ratio": st.split_ratio
        }))
      }

      "setActiveMuseZoom" => {
        let delta = arg0.as_f64().unwrap_or(0.0);
        let next_zoom = {
          let mut st = self.inner.lock().await;
          let Some(id) = st.active_account_id.clone() else {
            return Ok(json!({ "zoomPercent": 100 }));
          };
          let cur = st.active_zoom.get(&id).copied().unwrap_or(1.0);
          let next = if delta == 0.0 {
            1.0
          } else {
            (cur + delta).clamp(0.6, 1.8)
          };
          st.active_zoom.insert(id, next);
          next
        };
        if let Some(wv) = self.active_muse_webview(app).await {
          let _ = wv.eval(&format!("document.documentElement.style.zoom = '{next_zoom:.2}';"));
        }
        Ok(json!({ "zoomPercent": (next_zoom * 100.0).round() as i64 }))
      }

      "freeBackgroundMemory" => {
        let (freed, warm_count) = {
          let mut st = self.inner.lock().await;
          let f = Self::reclaim_idle_background_views_locked(app, &mut st, true);
          (f, st.warm_pool.len())
        };
        if freed > 0 {
          let _ = self.emit_snapshot(app).await;
        }
        Ok(json!({ "freed": freed, "warmCount": warm_count }))
      }

      "sendTestNotification" => match app
        .notification()
        .builder()
        .title("Muse Switcher 测试通知")
        .body("Windows 系统桌面通知已正常工作，后台任务完成或等待授权时会在这里提醒你。")
        .show()
      {
        Ok(_) => Ok(json!({ "ok": true })),
        Err(e) => Ok(json!({ "ok": false, "error": format!("系统通知发送失败：{e}") })),
      },

      "createAccount" => {
        let raw_alias = arg0.get("alias").and_then(|v| v.as_str()).unwrap_or("").trim();
        let note = arg0
          .get("note")
          .and_then(|v| v.as_str())
          .unwrap_or("")
          .chars()
          .take(120)
          .collect::<String>();
        let timezone = arg0
          .get("timezone")
          .and_then(|v| v.as_str())
          .map(str::trim)
          .filter(|s| !s.is_empty())
          .map(String::from);
        let tags: Vec<String> = arg0
          .get("tags")
          .and_then(|v| v.as_array())
          .map(|arr| {
            arr
              .iter()
              .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
              .filter(|s| !s.is_empty())
              .collect()
          })
          .unwrap_or_default();
        let pinned = arg0.get("pinned").and_then(|v| v.as_bool()).unwrap_or(false);

        let id = uuid::Uuid::new_v4().to_string();
        let new_id = {
          let mut st = self.inner.lock().await;
          let count = st.store.accounts.len() + 1;
          let alias = if !raw_alias.is_empty() {
            raw_alias.chars().take(48).collect()
          } else {
            format!("待登录账号 {count}")
          };
          st.store.accounts.push(MuseAccountRecord {
            id: id.clone(),
            alias,
            email: None,
            display_name: None,
            note,
            created_at_ms: now_ms(),
            auto_alias: raw_alias.is_empty(),
            timezone,
            avatar_url: None,
            quota_text: None,
            quota_percent: None,
            quota_detail: None,
            auth_state: "unknown".into(),
            last_synced_at_ms: None,
            pinned,
            tags,
            email_locked: false,
          });
          st.active_account_id = Some(id.clone());
          st.store.last_active_account_id = Some(id.clone());
          st.active_section = "accounts".into();
          st.notice = Some("已创建独立隔离 Muse 账号容器".into());
          id
        };
        let _ = self.ensure_account_view(app, &new_id, true).await;
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "selectAccount" => {
        let id = arg0.as_str().ok_or("缺少账号 ID")?.to_string();
        {
          let mut st = self.inner.lock().await;
          if !st.store.accounts.iter().any(|a| a.id == id) {
            return Err("账号不存在".into());
          }
          let prev_active = st.active_account_id.clone();
          if st.split_secondary_account_id.as_deref() == Some(id.as_str()) {
            st.split_secondary_account_id = prev_active.filter(|p| p != &id);
          }
          st.active_account_id = Some(id.clone());
          st.store.last_active_account_id = Some(id.clone());
          st.notice = None;
          st.active_section = "accounts".into();
        }
        let _ = self.ensure_account_view(app, &id, true).await;
        self.schedule_layout_watchdog(app);
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "updateAccount" => {
        let id = arg0
          .get("accountId")
          .and_then(|v| v.as_str())
          .ok_or("缺少 accountId")?
          .to_string();
        let mut needs_recreate = false;
        {
          let mut st = self.inner.lock().await;
          let idx = st
            .store
            .accounts
            .iter()
            .position(|a| a.id == id)
            .ok_or("账号不存在")?;
          if let Some(a) = arg0
            .get("alias")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
          {
            let next: String = a.chars().take(48).collect();
            if next != st.store.accounts[idx].alias && !next.starts_with("待登录账号") {
              st.store.accounts[idx].alias = next;
              st.store.accounts[idx].auto_alias = false;
            }
          }
          if let Some(n) = arg0.get("note").and_then(|v| v.as_str()) {
            st.store.accounts[idx].note = n.chars().take(120).collect();
          }
          if arg0.get("email").is_some() {
            let raw_em = arg0
              .get("email")
              .and_then(|v| v.as_str())
              .unwrap_or("")
              .trim()
              .to_lowercase();
            if raw_em.is_empty() {
              st.store.accounts[idx].email = None;
              st.store.accounts[idx].email_locked = false;
            } else if st.store.accounts[idx].email.as_deref() != Some(raw_em.as_str()) {
              st.store.accounts[idx].email = Some(raw_em.chars().take(120).collect());
              st.store.accounts[idx].email_locked = true;
            }
          }
          if let Some(tags_arr) = arg0.get("tags").and_then(|v| v.as_array()) {
            st.store.accounts[idx].tags = tags_arr
              .iter()
              .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
              .filter(|s| !s.is_empty())
              .collect();
          }
          if let Some(pin) = arg0.get("pinned").and_then(|v| v.as_bool()) {
            st.store.accounts[idx].pinned = pin;
          }
          if arg0.get("timezone").is_some() {
            let ntz = arg0
              .get("timezone")
              .and_then(|v| v.as_str())
              .map(str::trim)
              .filter(|s| !s.is_empty())
              .map(String::from);
            if st.store.accounts[idx].timezone != ntz {
              st.store.accounts[idx].timezone = ntz;
              needs_recreate = true;
            }
          }
          if needs_recreate {
            if let Some(rem) = st.warm_pool.remove(&id) {
              if let Some(wv) = app.get_webview(&rem.webview_label) {
                let _ = wv.close();
              }
            }
          }
          st.notice = Some("已保存账号配置".into());
        }
        if needs_recreate {
          let is_fg = self.inner.lock().await.active_account_id.as_deref() == Some(id.as_str());
          let _ = self.ensure_account_view(app, &id, is_fg).await;
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "togglePinAccount" => {
        let id = arg0.as_str().ok_or("缺少账号 ID")?;
        {
          let mut st = self.inner.lock().await;
          if let Some(a) = st.store.accounts.iter_mut().find(|a| a.id == id) {
            a.pinned = !a.pinned;
          }
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "deleteAccount" => {
        let id = arg0.as_str().ok_or("缺少账号 ID")?.to_string();
        if !is_safe_account_id(&id) {
          return Err("无效的账号 ID".into());
        }
        let prof_dir = {
          let mut st = self.inner.lock().await;
          let existed = st.store.accounts.iter().any(|a| a.id == id);
          if !existed {
            return Err("账号不存在".into());
          }
          if let Some(rem) = st.warm_pool.remove(&id) {
            if let Some(wv) = app.get_webview(&rem.webview_label) {
              let _ = wv.close();
            }
          }
          st.store.accounts.retain(|a| a.id != id);
          st.account_auto_approve_counts.remove(&id);
          if st.split_secondary_account_id.as_deref() == Some(id.as_str()) {
            st.split_secondary_account_id = None;
          }
          if st.active_account_id.as_deref() == Some(id.as_str()) {
            st.active_account_id = st.store.accounts.first().map(|a| a.id.clone());
            st.store.last_active_account_id = st.active_account_id.clone();
          }
          st.account_errors.remove(&id);
          st.account_bot_states.remove(&id);
          st.notice = Some("已删除账号及其隔离数据目录".into());
          safe_profile_dir(&st.user_data_dir, &id)?
        };
        if prof_dir.exists() {
          let _ = fs::remove_dir_all(prof_dir);
        }
        {
          let mut st = self.inner.lock().await;
          Self::apply_layout_locked(app, &mut st);
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "reorderAccounts" => {
        if let Some(ids) = arg0.as_array() {
          let order: Vec<String> = ids
            .iter()
            .filter_map(|v| v.as_str().map(String::from))
            .collect();
          let mut st = self.inner.lock().await;
          let mut map: HashMap<String, MuseAccountRecord> = st
            .store
            .accounts
            .drain(..)
            .map(|a| (a.id.clone(), a))
            .collect();
          for id in order {
            if let Some(a) = map.remove(&id) {
              st.store.accounts.push(a);
            }
          }
          for (_, rem) in map {
            st.store.accounts.push(rem);
          }
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "clearAccountSession" => {
        let id = arg0.as_str().ok_or("缺少账号 ID")?.to_string();
        if !is_safe_account_id(&id) {
          return Err("无效的账号 ID".into());
        }
        let prof_dir = {
          let mut st = self.inner.lock().await;
          if !st.store.accounts.iter().any(|a| a.id == id) {
            return Err("账号不存在".into());
          }
          if let Some(rem) = st.warm_pool.remove(&id) {
            if let Some(wv) = app.get_webview(&rem.webview_label) {
              let _ = wv.close();
            }
          }
          if let Some(a) = st.store.accounts.iter_mut().find(|a| a.id == id) {
            a.email = None;
            a.email_locked = false;
            a.avatar_url = None;
            a.quota_text = None;
            a.quota_percent = None;
            a.quota_detail = None;
            a.auth_state = "logged_out".into();
          }
          st.account_auto_approve_counts.remove(&id);
          st.notice = Some("已清理该账号会话，请重新登录".into());
          safe_profile_dir(&st.user_data_dir, &id)?
        };
        if prof_dir.exists() {
          let _ = fs::remove_dir_all(&prof_dir);
        }
        let is_fg = self.inner.lock().await.active_account_id.as_deref() == Some(id.as_str());
        let _ = self.ensure_account_view(app, &id, is_fg).await;
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "refreshAccountQuota" => {
        let target_id = arg0.as_str().filter(|s| !s.is_empty()).map(String::from);
        let ids: Vec<String> = {
          let st = self.inner.lock().await;
          if let Some(t) = target_id {
            vec![t]
          } else {
            st.warm_pool.keys().cloned().collect()
          }
        };
        for id in ids {
          if let Some(lbl) = self
            .inner
            .lock()
            .await
            .warm_pool
            .get(&id)
            .map(|e| e.webview_label.clone())
          {
            if let Some(wv) = app.get_webview(&lbl) {
              let _ = wv.eval(
                "window.__museRefreshBackendQuota && window.__museRefreshBackendQuota(true);",
              );
            }
          }
          tokio::time::sleep(Duration::from_millis(400)).await;
          self.probe_account_view(app, &id).await;
        }
        Ok(serde_json::to_value(self.emit_snapshot(app).await).unwrap())
      }

      "reloadActiveMuse" => {
        if let Some(wv) = self.active_muse_webview(app).await {
          let _ = wv.eval("location.reload();");
        }
        Ok(Value::Bool(true))
      }

      "navigateActiveMuse" => {
        let action = arg0.as_str().unwrap_or("home");
        if let Some(wv) = self.active_muse_webview(app).await {
          match action {
            "back" => {
              let _ = wv.eval("history.back();");
            }
            "forward" => {
              let _ = wv.eval("history.forward();");
            }
            _ => {
              let _ = wv.eval("location.href = 'https://muse.ai/';");
            }
          }
        }
        Ok(Value::Bool(true))
      }

      "copyActiveMuseUrl" => {
        let url_str = self
          .active_muse_webview(app)
          .await
          .and_then(|wv| wv.url().ok())
          .map(|u| u.to_string())
          .unwrap_or_else(|| "https://muse.ai/".into());
        let write_clipboard = arg0.as_bool().unwrap_or(true);
        if write_clipboard {
          if let Ok(mut cb) = arboard::Clipboard::new() {
            let _ = cb.set_text(url_str.clone());
          }
          {
            let mut st = self.inner.lock().await;
            st.notice = Some("已复制当前 Muse 页面链接".into());
          }
          self.emit_snapshot(app).await;
        }
        Ok(json!({ "url": url_str }))
      }

      "switchToBestQuotaAccount" => {
        let best_id = {
          let st = self.inner.lock().await;
          self.pick_best_quota_locked(&st, st.active_account_id.as_deref())
        };
        let Some(target) = best_id else {
          return Err("暂无其他可用账号".into());
        };
        {
          let mut st = self.inner.lock().await;
          st.active_account_id = Some(target.clone());
          st.store.last_active_account_id = Some(target.clone());
          st.active_section = "accounts".into();
          st.notice = Some("已切换到额度最充裕的账号".into());
        }
        let _ = self.ensure_account_view(app, &target, true).await;
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "openMetaAccountCenter" => {
        let id = arg0.as_str().ok_or("缺少账号 ID")?.to_string();
        {
          let mut st = self.inner.lock().await;
          if let Some(a) = st.store.accounts.iter_mut().find(|a| a.id == id) {
            a.email_locked = false;
          }
          st.active_account_id = Some(id.clone());
          st.active_section = "accounts".into();
          st.notice = Some("已打开 Meta 账户中心（将自动同步真实登录邮箱）".into());
        }
        let lbl = self.ensure_account_view(app, &id, true).await?;
        if let Some(wv) = app.get_webview(&lbl) {
          let _ = wv.eval("location.href = 'https://accountscenter.meta.com/';");
        }
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "openExternalUrl" => {
        if let Some(u) = arg0.as_str().filter(|s| is_safe_external_http_url(s)) {
          let _ = open::that(u.trim());
        }
        Ok(Value::Bool(true))
      }

      "revealDownload" => {
        let p = arg0.as_str().unwrap_or("").trim();
        if !p.is_empty() && PathBuf::from(p).exists() {
          #[cfg(windows)]
          {
            let _ = std::process::Command::new("explorer")
              .arg(format!("/select,{p}"))
              .spawn();
          }
          #[cfg(not(windows))]
          {
            let _ = open::that(PathBuf::from(p).parent().unwrap_or(std::path::Path::new(".")));
          }
        } else {
          let custom_dir = self
            .download_dir_cache
            .read()
            .ok()
            .map(|g| g.clone())
            .unwrap_or_default();
          let dl = Self::effective_downloads_dir(&custom_dir);
          let _ = open::that(dl);
        }
        Ok(Value::Bool(true))
      }

      "openDataDir" => {
        let dir = {
          let st = self.inner.lock().await;
          st.user_data_dir.clone()
        };
        let _ = open::that(dir);
        Ok(Value::Bool(true))
      }

      "pickDownloadDir" => {
        let cur_dir = self
          .download_dir_cache
          .read()
          .ok()
          .map(|g| g.clone())
          .unwrap_or_default();
        let start_dir = Self::effective_downloads_dir(&cur_dir);
        let picked = tokio::task::spawn_blocking(move || {
          rfd::FileDialog::new()
            .set_directory(&start_dir)
            .pick_folder()
            .map(|p| p.to_string_lossy().to_string())
        })
        .await
        .ok()
        .flatten();
        Ok(picked.map(Value::String).unwrap_or(Value::Null))
      }

      "cancelDownload" => {
        let id = arg0.as_str().unwrap_or("");
        {
          let mut st = self.inner.lock().await;
          if let Some(d) = st.downloads.iter_mut().find(|x| x.id == id) {
            d.status = "canceled".into();
            d.updated_at_ms = now_ms();
          }
        }
        Ok(serde_json::to_value(self.emit_snapshot(app).await).unwrap())
      }

      "clearFinishedDownloads" => {
        {
          let mut st = self.inner.lock().await;
          st.downloads.retain(|d| d.status == "downloading");
        }
        Ok(serde_json::to_value(self.emit_snapshot(app).await).unwrap())
      }

      "updateSettings" => {
        {
          let mut st = self.inner.lock().await;
          if let Some(t) = arg0.get("theme").and_then(|v| v.as_str()) {
            st.store.settings.theme = t.into();
          }
          if let Some(m) = arg0.get("minimizeToTray").and_then(|v| v.as_bool()) {
            st.store.settings.minimize_to_tray = m;
            self.minimize_to_tray_flag.store(m, Ordering::Relaxed);
          }
          if let Some(a) = arg0.get("autoApprove").and_then(|v| v.as_bool()) {
            st.store.settings.auto_approve = a;
          }
          if let Some(ps) = arg0.get("autoApprovePreferSingle").and_then(|v| v.as_bool()) {
            st.store.settings.auto_approve_prefer_single = ps;
          }
          if let Some(lim) = arg0.get("sameProxyWarmLimit").and_then(|v| v.as_i64()) {
            let c = lim.clamp(1, MAX_WARM_VIEWS as i64) as i32;
            st.store.settings.same_proxy_warm_limit = c;
            st.store.settings.isolate_same_proxy_keep_alive = c <= 1;
          } else if let Some(iso) = arg0
            .get("isolateSameProxyKeepAlive")
            .and_then(|v| v.as_bool())
          {
            st.store.settings.isolate_same_proxy_keep_alive = iso;
            st.store.settings.same_proxy_warm_limit = if iso {
              1
            } else {
              st.store.settings.same_proxy_warm_limit.max(2)
            };
          }
          if let Some(pbg) = arg0
            .get("pauseBackgroundConnections")
            .and_then(|v| v.as_bool())
          {
            st.store.settings.pause_background_connections = pbg;
          }
          if let Some(dn) = arg0.get("desktopNotifications").and_then(|v| v.as_bool()) {
            st.store.settings.desktop_notifications = dn;
          }
          if let Some(iv) = arg0
            .get("silentSyncIntervalMins")
            .and_then(|v| v.as_i64())
          {
            st.store.settings.silent_sync_interval_mins = iv.clamp(0, 120) as i32;
          }
          if let Some(dl_raw) = arg0.get("downloadDir").and_then(|v| v.as_str()) {
            let validated = Self::validate_download_dir(dl_raw)?;
            st.store.settings.download_dir = validated.clone();
            if let Ok(mut guard) = self.download_dir_cache.write() {
              *guard = validated;
            }
          }
          // Permanently keep auto_check_updates disabled.
          st.store.settings.auto_check_updates = false;
        }
        self.sync_auto_approve_to_all(app).await;
        Ok(serde_json::to_value(self.persist_and_emit(app).await).unwrap())
      }

      "checkForUpdates" => {
        let ver = {
          let st = self.inner.lock().await;
          st.update_state.current_version.clone()
        };
        let disabled = fetch_latest_github_release(&ver).await;
        {
          let mut st = self.inner.lock().await;
          st.update_state = disabled;
        }
        Ok(serde_json::to_value(self.emit_snapshot(app).await).unwrap())
      }

      "installUpdate" => Err("安全精简版已禁用自动更新与安装程序下载".into()),

      _ => Err(format!("安全精简版不支持或已禁用此方法: {method}")),
    }
  }

  async fn active_muse_webview(&self, app: &AppHandle) -> Option<tauri::Webview> {
    let label = {
      let st = self.inner.lock().await;
      let id = st.active_account_id.as_ref()?;
      st.warm_pool.get(id)?.webview_label.clone()
    };
    app.get_webview(&label)
  }

  fn pick_best_quota_locked(&self, st: &InnerState, excluding: Option<&str>) -> Option<String> {
    let mut cands: Vec<(MuseAccountRecord, AccountQuotaEval)> = st
      .store
      .accounts
      .iter()
      .filter(|a| {
        Some(a.id.as_str()) != excluding
          && a.auth_state != "logged_out"
          && !st.account_errors.contains_key(&a.id)
      })
      .map(|a| (a.clone(), evaluate_account_quota(a)))
      .collect();
    cands.sort_by_key(|(_, e)| (e.tier, e.effective_used_percent));
    cands.first().map(|(a, _)| a.id.clone())
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn validates_safe_account_ids_and_profile_dir() {
    assert!(is_safe_account_id("a1b2c3d4-e5f6-4789-abcd-0123456789ef"));
    assert!(is_safe_account_id("legacy_acc_1"));
    assert!(!is_safe_account_id(""));
    assert!(!is_safe_account_id("../evil"));
    assert!(!is_safe_account_id("foo/bar"));
    assert!(!is_safe_account_id("foo\\bar"));
    assert!(!is_safe_account_id("acc.with.dots"));

    let base = std::env::temp_dir().join(format!("muse-prof-test-{}", uuid::Uuid::new_v4()));
    assert!(safe_profile_dir(&base, "valid-acc-1").is_ok());
    assert!(safe_profile_dir(&base, "../escape").is_err());
    let _ = fs::remove_dir_all(&base);
  }

  #[test]
  fn external_http_url_guard_blocks_non_http_schemes() {
    assert!(is_safe_external_http_url("https://muse.ai/"));
    assert!(is_safe_external_http_url("http://example.com"));
    assert!(!is_safe_external_http_url("file:///C:/Windows/System32/cmd.exe"));
    assert!(!is_safe_external_http_url("javascript:alert(1)"));
    assert!(!is_safe_external_http_url(""));
  }

  #[test]
  fn download_dir_path_validation_accepts_absolute_and_unc_only() {
    assert!(AppManager::is_valid_absolute_or_unc_download_path(
      "D:\\Downloads"
    ));
    assert!(AppManager::is_valid_absolute_or_unc_download_path(
      "D:/MuseFiles/out"
    ));
    assert!(AppManager::is_valid_absolute_or_unc_download_path(
      "\\\\nas01\\share\\muse"
    ));
    assert!(AppManager::is_valid_absolute_or_unc_download_path(
      "\\\\192.168.1.10\\public"
    ));
    assert!(!AppManager::is_valid_absolute_or_unc_download_path(
      "D:relative\\path"
    ));
    assert!(!AppManager::is_valid_absolute_or_unc_download_path(
      "downloads\\muse"
    ));
    assert!(!AppManager::is_valid_absolute_or_unc_download_path(
      "\\\\onlyserver"
    ));
    assert!(!AppManager::is_valid_absolute_or_unc_download_path("\\\\"));
    assert!(AppManager::validate_download_dir("   ").unwrap().is_empty());
    assert!(AppManager::validate_download_dir("D:\\bad\npath").is_err());
    assert!(AppManager::validate_download_dir("relative/dir").is_err());
  }

  #[test]
  fn quota_evaluator_prefers_lowest_used_and_extra_fallback() {
    let mk_acc = |id: &str, plan_used: i32, extra_used: Option<i32>| MuseAccountRecord {
      id: id.into(),
      alias: id.into(),
      email: None,
      display_name: None,
      note: String::new(),
      created_at_ms: 0,
      auto_alias: false,
      timezone: None,
      avatar_url: None,
      quota_text: None,
      quota_percent: None,
      quota_detail: Some(QuotaDetail {
        plan_label: "Plan".into(),
        plan_value: format!("{plan_used}%"),
        plan_subtext: None,
        plan_used_percent: Some(plan_used),
        extra_label: extra_used.map(|_| "Extra".into()),
        extra_value: extra_used.map(|e| format!("{e}%")),
        extra_subtext: None,
        extra_used_percent: extra_used,
      }),
      auth_state: "authenticated".into(),
      last_synced_at_ms: None,
      pinned: false,
      tags: vec![],
      email_locked: false,
    };
    let a = evaluate_account_quota(&mk_acc("a", 85, None));
    let b = evaluate_account_quota(&mk_acc("b", 20, None));
    let c = evaluate_account_quota(&mk_acc("c", 100, Some(30)));
    let d = evaluate_account_quota(&mk_acc("d", 100, Some(100)));
    assert!((b.tier, b.effective_used_percent) < (a.tier, a.effective_used_percent));
    assert!((a.tier, a.effective_used_percent) < (c.tier, c.effective_used_percent));
    assert!((c.tier, c.effective_used_percent) < (d.tier, d.effective_used_percent));
  }
}
