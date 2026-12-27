import { COMMON_TIMEZONE_PRESETS } from "../shared/account-network";
import { buildQuotaHoverTooltip } from "../shared/diagnostics";
import type {
  DownloadItemRecord,
  LanguageMode,
  ManagerSnapshot,
  MuseAccountRecord,
} from "../shared/types";
import {
  createAutoApproveController,
  DEFAULT_AUTO_APPROVE,
  normalizeAutoApproveSetting,
} from "./auto-approve-guard";
import type { HardenedSection, MuseDesktopApi } from "./bridge";
import { createNativeMuseApi } from "./bridge";
import { loadLanguagePref, resolveLang, saveLanguagePref, t } from "./i18n";
import { applyLocaleDomPass, translateZhToKo } from "./i18n-dom";
import { BRAND_LOGO_SVG, ICO } from "./icons";

const api: MuseDesktopApi = createNativeMuseApi();
let snapshot: ManagerSnapshot | null = null;
let localToast: { text: string; isError: boolean } | null = null;
let dismissedSnapshotNotice: string | null = null;
let lastSeenSnapshotNotice: string | null = null;
let snapshotNoticeTimer: number | null = null;
let toastTimer: number | null = null;

// Local UI state
let sidebarCollapsed = false;
let accountSearch = "";
let selectedAccountTag = "";
let languagePref: LanguageMode = loadLanguagePref();
let miniMode = false;
let splitSecondaryAccountId: string | null = null;
let splitRatio = 0.5;
let lastPendingAuthIds = new Set<string>();
let draggedAccountId: string | null = null;
let lastRenderedShellHtml = "";
let lastRenderedShellLang = "";
let lastReportedStageLayout = "";
let modalNeedsAnim = false;
let stageLayoutTimer: number | null = null;

const PIN_STORAGE_KEY = "muse_switcher_privacy_pin_v1";
const DYNAMIC_ACCENT_KEY = "muse_switcher_dynamic_accent_v1";

let privacyPin: string = (() => {
  try {
    return localStorage.getItem(PIN_STORAGE_KEY) || "";
  } catch {
    return "";
  }
})();
let appLocked = Boolean(privacyPin);
let lockError = "";

let dynamicAvatarAccent: boolean = (() => {
  try {
    return localStorage.getItem(DYNAMIC_ACCENT_KEY) === "1";
  } catch {
    return false;
  }
})();
const avatarAccentCache = new Map<string, string>();
let activeAccentAppliedUrl = "";

type ModalState =
  | null
  | {
      kind: "account";
      editingId: string | null;
      alias: string;
      email: string;
      note: string;
      tags: string;
      timezone: string;
    }
  | { kind: "downloads" }
  | { kind: "pin_setup"; error?: string }
  | { kind: "auto_approve_confirm" };

let modal: ModalState = null;

const autoApproveController = createAutoApproveController({
  initialEnabled: DEFAULT_AUTO_APPROVE,
  persist: async (enabled) => {
    snapshot = await api.updateSettings({ autoApprove: enabled });
    return normalizeAutoApproveSetting(snapshot.settings.autoApprove);
  },
});

function isWinPlatform(): boolean {
  return snapshot?.platform === "win32";
}

function modKeyLabel(): string {
  return isWinPlatform() ? "Ctrl+" : "⌘";
}

function revealInFolderLabel(): string {
  return isWinPlatform() ? "在资源管理器中显示" : "在访达中显示";
}

function resolvedUiLang() {
  return resolveLang(languagePref);
}

function bi(zh: string, en: string): string {
  const lang = resolvedUiLang();
  if (lang === "zh-CN") return zh;
  if (lang === "ko-KR") {
    const ko = translateZhToKo(zh);
    return ko !== zh ? ko : en;
  }
  return en;
}

function pickLocaleField(zh: string, en: string): string {
  const lang = resolvedUiLang();
  if (lang === "zh-CN") return zh;
  if (lang === "ko-KR") {
    const ko = translateZhToKo(zh);
    return ko !== zh ? ko : en;
  }
  return en;
}

function cycleLanguageMode(): LanguageMode {
  const cur = resolvedUiLang();
  if (cur === "zh-CN") return "en-US";
  if (cur === "en-US") return "ko-KR";
  return "zh-CN";
}

function langToggleButtonLabel(): string {
  const cur = resolvedUiLang();
  if (cur === "zh-CN") return "EN";
  if (cur === "en-US") return "한";
  return "中";
}

function langToggleButtonTitle(): string {
  const cur = resolvedUiLang();
  if (cur === "zh-CN") return "Switch to English (then 한국어 / 中文)";
  if (cur === "en-US") return "한국어로 전환 (다음: 中文 / English)";
  return "切换为简体中文（下一项：English / 한국어）";
}

function esc(s: unknown): string {
  return String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function showToast(text: string, isError = false): void {
  localToast = { text, isError };
  if (toastTimer) window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    localToast = null;
    render();
  }, 4200);
  render();
}

function activeSection(): HardenedSection {
  return snapshot?.activeSection === "settings" ? "settings" : "accounts";
}

function getActiveAccount(): MuseAccountRecord | null {
  if (!snapshot?.activeAccountId) return null;
  return snapshot.accounts.find((a) => a.id === snapshot!.activeAccountId) || null;
}

function isSplitViewActive(): boolean {
  return Boolean(
    !miniMode &&
      activeSection() === "accounts" &&
      splitSecondaryAccountId &&
      snapshot &&
      snapshot.activeAccountId &&
      splitSecondaryAccountId !== snapshot.activeAccountId &&
      snapshot.accounts.some((a) => a.id === splitSecondaryAccountId)
  );
}

async function openSplitView(preferredSecondaryId?: string): Promise<void> {
  if (!snapshot || snapshot.accounts.length < 2) {
    showToast(bi("至少需要 2 个账号才能开启分屏对照", "Need at least 2 accounts for Split View"), true);
    return;
  }
  const activeId = snapshot.activeAccountId;
  const candidate =
    (preferredSecondaryId &&
      preferredSecondaryId !== activeId &&
      snapshot.accounts.find((a) => a.id === preferredSecondaryId)?.id) ||
    (splitSecondaryAccountId &&
      splitSecondaryAccountId !== activeId &&
      snapshot.accounts.find((a) => a.id === splitSecondaryAccountId)?.id) ||
    snapshot.accounts.find((a) => a.id !== activeId)?.id ||
    null;
  if (!candidate) return;
  if (activeSection() !== "accounts") {
    snapshot = await api.setSection("accounts");
  }
  const res = await api.setSplitView(candidate, splitRatio);
  splitSecondaryAccountId = res.secondaryAccountId;
  if (typeof res.ratio === "number" && res.ratio > 0) splitRatio = res.ratio;
  render();
  scheduleStageLayoutReport();
}

async function closeSplitView(): Promise<void> {
  if (!splitSecondaryAccountId) return;
  splitSecondaryAccountId = null;
  await api.setSplitView(null);
  render();
  scheduleStageLayoutReport();
}

async function swapSplitAccounts(): Promise<void> {
  if (!snapshot || !splitSecondaryAccountId || !snapshot.activeAccountId) return;
  const prevPrimary = snapshot.activeAccountId;
  const prevSecondary = splitSecondaryAccountId;
  splitSecondaryAccountId = prevPrimary;
  snapshot = await api.selectAccount(prevSecondary);
  await api.setSplitView(prevPrimary, splitRatio);
  render();
}

function applyTheme(): void {
  const mode = snapshot?.settings.theme ?? "system";
  const dark =
    mode === "dark" ||
    (mode === "system" && window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
}

function applyDynamicAvatarAccent(): void {
  const rootEl = document.documentElement;
  if (!dynamicAvatarAccent) {
    if (activeAccentAppliedUrl) {
      rootEl.style.removeProperty("--primary");
      rootEl.style.removeProperty("--primary-hover");
      rootEl.style.removeProperty("--primary-soft");
      rootEl.style.removeProperty("--primary-soft-border");
      rootEl.style.removeProperty("--card-active-border");
      activeAccentAppliedUrl = "";
    }
    return;
  }
  const acc = getActiveAccount();
  const url = acc?.avatarUrl || "";
  if (!url) {
    if (activeAccentAppliedUrl) {
      rootEl.style.removeProperty("--primary");
      rootEl.style.removeProperty("--primary-hover");
      rootEl.style.removeProperty("--primary-soft");
      rootEl.style.removeProperty("--primary-soft-border");
      rootEl.style.removeProperty("--card-active-border");
      activeAccentAppliedUrl = "";
    }
    return;
  }
  const applyHex = (hex: string) => {
    const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex);
    if (!m) return;
    const r = parseInt(m[1], 16);
    const g = parseInt(m[2], 16);
    const b = parseInt(m[3], 16);
    const dr = Math.max(0, Math.round(r * 0.85));
    const dg = Math.max(0, Math.round(g * 0.85));
    const db = Math.max(0, Math.round(b * 0.85));
    rootEl.style.setProperty("--primary", `rgb(${r}, ${g}, ${b})`);
    rootEl.style.setProperty("--primary-hover", `rgb(${dr}, ${dg}, ${db})`);
    rootEl.style.setProperty("--primary-soft", `rgba(${r}, ${g}, ${b}, 0.12)`);
    rootEl.style.setProperty("--primary-soft-border", `rgba(${r}, ${g}, ${b}, 0.28)`);
    rootEl.style.setProperty("--card-active-border", `rgba(${r}, ${g}, ${b}, 0.5)`);
    activeAccentAppliedUrl = url;
  };
  const cached = avatarAccentCache.get(url);
  if (cached) {
    if (activeAccentAppliedUrl !== url) applyHex(cached);
    return;
  }
  const img = new Image();
  img.crossOrigin = "anonymous";
  img.onload = () => {
    try {
      const c = document.createElement("canvas");
      c.width = 16;
      c.height = 16;
      const ctx = c.getContext("2d");
      if (!ctx) return;
      ctx.drawImage(img, 0, 0, 16, 16);
      const data = ctx.getImageData(0, 0, 16, 16).data;
      let bestScore = -1;
      let br = 0;
      let bg = 100;
      let bb = 224;
      for (let i = 0; i < data.length; i += 4) {
        if (data[i + 3] < 120) continue;
        const r = data[i];
        const g = data[i + 1];
        const b = data[i + 2];
        const max = Math.max(r, g, b);
        const min = Math.min(r, g, b);
        const sat = max === 0 ? 0 : (max - min) / max;
        const lum = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
        if (lum < 0.15 || lum > 0.88) continue;
        const score = sat * (1 - Math.abs(lum - 0.48));
        if (score > bestScore) {
          bestScore = score;
          br = r;
          bg = g;
          bb = b;
        }
      }
      const hex = `#${br.toString(16).padStart(2, "0")}${bg.toString(16).padStart(2, "0")}${bb.toString(16).padStart(2, "0")}`;
      avatarAccentCache.set(url, hex);
      if (getActiveAccount()?.avatarUrl === url && dynamicAvatarAccent) applyHex(hex);
    } catch {
      // ignore CORS taint
    }
  };
  img.src = url;
}

const AVATAR_GRADIENTS = [
  "linear-gradient(135deg, #0064e0 0%, #38bdf8 100%)",
  "linear-gradient(135deg, #2563eb 0%, #7c3aed 100%)",
  "linear-gradient(135deg, #059669 0%, #14b8a6 100%)",
  "linear-gradient(135deg, #d97706 0%, #f59e0b 100%)",
  "linear-gradient(135deg, #e11d48 0%, #fb7185 100%)",
  "linear-gradient(135deg, #4f46e5 0%, #06b6d4 100%)",
  "linear-gradient(135deg, #0f766e 0%, #22c55e 100%)",
  "linear-gradient(135deg, #7c2d12 0%, #ea580c 100%)",
];

function avatarGradientFor(seed: string): string {
  let h = 0;
  for (let i = 0; i < seed.length; i++) {
    h = ((h << 5) - h + seed.charCodeAt(i)) | 0;
  }
  return AVATAR_GRADIENTS[Math.abs(h) % AVATAR_GRADIENTS.length];
}

async function openModal(next: ModalState): Promise<void> {
  if (modal?.kind === "auto_approve_confirm" && next?.kind !== "auto_approve_confirm") {
    autoApproveController.cancelEnable();
  }
  modalNeedsAnim = next !== null && modal === null;
  modal = next;
  await api.setModalOpen(Boolean(next));
  render();
  modalNeedsAnim = false;
}

async function toggleSidebar(): Promise<void> {
  sidebarCollapsed = !sidebarCollapsed;
  await api.setSidebarCollapsed(sidebarCollapsed);
  render();
  scheduleStageLayoutReport();
}

function formatDownloadSize(bytes: number): string {
  if (!bytes || bytes <= 0) return "0 B";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

function renderSidebarDownloadPill(): string {
  const items = snapshot?.downloads || [];
  if (items.length === 0) return "";
  const active = items.filter((d) => d.status === "downloading");
  const latest = active[0] || items[0];
  const isDownloading = active.length > 0;
  const isError = !isDownloading && latest.status === "error";
  const hasTotal = (latest.totalBytes || 0) > 0;
  const pct = hasTotal ? Math.min(100, Math.round((latest.receivedBytes / latest.totalBytes) * 100)) : 0;
  const titleText = isDownloading
    ? active.length > 1
      ? `正在下载 ${active.length} 个文件…`
      : latest.filename
    : latest.status === "done"
      ? `已下载 · ${latest.filename}`
      : isError
        ? `下载失败 · ${latest.filename}`
        : `已取消 · ${latest.filename}`;
  const subText = isDownloading
    ? hasTotal
      ? `${formatDownloadSize(latest.receivedBytes)} / ${formatDownloadSize(latest.totalBytes)} (${pct}%)`
      : `${formatDownloadSize(latest.receivedBytes)} · 下载中…`
    : latest.status === "done"
      ? `${formatDownloadSize(latest.totalBytes || latest.receivedBytes)} · 点击查看`
      : isError
        ? latest.error || "下载出错"
        : "点击查看下载列表";

  return `
    <div class="dl-pill ${isDownloading ? "downloading" : latest.status === "done" ? "done" : "err"}" id="btn-open-downloads-modal" title="点击管理下载文件">
      <div class="dl-pill-ico">${ICO.download}</div>
      <div class="dl-pill-main">
        <div class="dl-pill-title" id="dl-pill-title">${esc(titleText)}</div>
        <div class="dl-pill-sub" id="dl-pill-sub">${esc(subText)}</div>
        ${
          isDownloading
            ? `<div class="dl-pill-bar"><div class="dl-pill-bar-fill ${hasTotal ? "" : "indet"}" id="dl-pill-bar-fill" style="width:${hasTotal ? pct : 38}%"></div></div>`
            : ""
        }
      </div>
      ${
        latest.status === "done"
          ? `<button class="icon-op dl-pill-reveal" data-reveal-download="${esc(latest.path)}" title="${revealInFolderLabel()}">${ICO.folder}</button>`
          : ""
      }
    </div>
  `;
}

function renderSubViewNotice(): string {
  const showSnapshotNotice = snapshot?.notice && snapshot.notice !== dismissedSnapshotNotice;
  if (localToast) {
    return `<div class="notice-bar ${localToast.isError ? "error" : ""}">
      <span class="notice-bar-text">${esc(localToast.text)}</span>
      <button class="notice-bar-close" id="btn-dismiss-notice" title="关闭提示">${ICO.close}</button>
    </div>`;
  }
  if (showSnapshotNotice) {
    return `<div class="notice-bar">
      <span class="notice-bar-text">${esc(snapshot!.notice!)}</span>
      <button class="notice-bar-close" id="btn-dismiss-notice" title="关闭提示">${ICO.close}</button>
    </div>`;
  }
  return "";
}

function formatAccountShortcutBadge(idx: number): string {
  if (idx < 9) return `${modKeyLabel()}${idx + 1}`;
  if (idx === 9) return `${modKeyLabel()}0`;
  if (idx < 19) return `${isWinPlatform() ? "Ctrl+Alt+" : "⌥⌘"}${idx - 9}`;
  if (idx === 19) return `${isWinPlatform() ? "Ctrl+Alt+" : "⌥⌘"}0`;
  return `#${idx + 1}`;
}

function getAccountRemainingPercentLocal(acc: MuseAccountRecord): number | null {
  if (acc.quotaDetail && typeof acc.quotaDetail.planUsedPercent === "number") {
    return Math.max(0, Math.min(100, 100 - acc.quotaDetail.planUsedPercent));
  }
  if (typeof acc.quotaPercent === "number" && Number.isFinite(acc.quotaPercent)) {
    return Math.max(0, Math.min(100, Math.round(acc.quotaPercent)));
  }
  return null;
}

function filterAccountsLocal(
  accounts: MuseAccountRecord[],
  query: string,
  tagFilter: string
): MuseAccountRecord[] {
  const q = query.trim().toLowerCase();
  return accounts.filter((acc) => {
    if (tagFilter === "__available__") {
      if (acc.authState === "logged_out") return false;
      const rem = getAccountRemainingPercentLocal(acc);
      if (rem !== null && rem <= 0) return false;
    } else if (tagFilter) {
      const tags = (acc.tags || []).map((t) => t.trim());
      if (!tags.includes(tagFilter)) return false;
    }
    if (!q) return true;
    const hay = [acc.alias, acc.email || "", acc.displayName || "", acc.note || "", ...(acc.tags || [])]
      .join(" ")
      .toLowerCase();
    return hay.includes(q);
  });
}

// ------------------------------------------------------------------ Top Bar

function renderTopBar(): string {
  if (!snapshot) return "";
  if (miniMode) {
    const chips = snapshot.accounts
      .map((acc) => {
        const active = acc.id === snapshot?.activeAccountId;
        const avHtml = acc.avatarUrl
          ? `<img src="${esc(acc.avatarUrl)}" alt="" />`
          : esc((acc.alias || "M").slice(0, 1).toUpperCase());
        return `
          <button class="mini-acc-chip ${active ? "active" : ""}" data-mini-select-acc="${esc(acc.id)}" data-no-drag="1" title="${esc(acc.alias)}">
            <span class="mini-acc-av" style="${acc.avatarUrl ? "" : `background:${avatarGradientFor(acc.id)}`}">${avHtml}</span>
            <span>${esc(acc.alias.slice(0, 10))}</span>
          </button>
        `;
      })
      .join("");
    return `
      <header class="topbar mini-topbar" data-window-drag="1">
        <div class="topbar-left" style="gap:6px;flex:1;min-width:0">
          <div class="mini-acc-rail" data-no-drag="1">${chips}</div>
        </div>
        <div class="topbar-right" style="gap:4px">
          <button class="top-icon-btn" id="btn-toggle-mini-mode" data-no-drag="1" title="${t("miniExpand", languagePref)} (${modKeyLabel()}M)">${ICO.layout}</button>
        </div>
      </header>
    `;
  }

  const sec = activeSection();
  const isDark = document.documentElement.dataset.theme === "dark";
  const hasSidebar = sec === "accounts";
  const pendingAuthIds = new Set(
    (snapshot.accountBotStates || []).filter((b) => b.status === "needs_auth").map((b) => b.accountId)
  );
  const pendingAuthCount = snapshot.accounts.filter((a) => pendingAuthIds.has(a.id)).length;

  const primaryCta =
    sec === "settings"
      ? `<button class="btn sm" id="btn-back-workspace" data-no-drag="1">${t("backWorkspace", languagePref)}</button>`
      : `<button class="btn sm primary" id="btn-top-primary-cta" data-no-drag="1">${ICO.plus} ${t("addAccount", languagePref)}</button>`;

  return `
    <header class="topbar" data-window-drag="1">
      <div class="topbar-left">
        ${
          hasSidebar
            ? `<button class="top-icon-btn ${sidebarCollapsed ? "" : "active"} ${sidebarCollapsed && pendingAuthCount > 0 ? "has-alert-dot" : ""}" id="btn-toggle-sidebar" data-no-drag="1" title="${pendingAuthCount > 0 ? `有 ${pendingAuthCount} 个账号等待确认，展开侧栏查看` : `展开 / 收起侧栏 (${modKeyLabel()}\\)`}">${ICO.sidebar}</button>`
            : ""
        }
        <div class="brand-pill">
          <div class="brand-mark">${BRAND_LOGO_SVG}</div>
          <span class="brand-name">Multi Muse</span>
        </div>
        <span class="version-pill" data-no-drag="1" title="${bi("安全精简版 · 零多余端口 · 零外部更新请求", "Hardened Minimal Edition · Zero Extra Ports · Offline")}">v${esc(snapshot.appVersion)}</span>
      </div>

      <nav class="topbar-nav" data-no-drag="1">
        <button class="nav-pill ${sec === "accounts" ? "active" : ""}" data-nav="accounts">
          ${ICO.layers}
          <span>${t("navAccounts", languagePref)}</span>
          ${
            pendingAuthCount > 0
              ? `<span class="nav-alert-pill" title="${bi(`${pendingAuthCount} 个账号等待确认/批准`, `${pendingAuthCount} account(s) awaiting approval`)}">${t("pendingApprovalCount", languagePref)} ${pendingAuthCount}</span>`
              : snapshot.accounts.length > 0
                ? `<span class="nav-count">${snapshot.accounts.length}</span>`
                : ""
          }
        </button>
      </nav>

      <div class="topbar-right">
        ${
          snapshot.accounts.length > 1
            ? `<button class="top-icon-btn ${isSplitViewActive() ? "active" : ""}" id="btn-toggle-split-view" data-no-drag="1" title="${bi("双号分屏对照", "Split View")} (${modKeyLabel()}⇧\\)">${ICO.columns}</button>`
            : ""
        }
        <button class="top-icon-btn" id="btn-toggle-mini-mode" data-no-drag="1" title="${t("miniModeTitle", languagePref)}">${ICO.miniWin}</button>
        ${
          privacyPin
            ? `<button class="top-icon-btn" id="btn-lock-now" data-no-drag="1" title="${t("settingsPinLockNow", languagePref)}">${ICO.lock}</button>`
            : ""
        }
        <button class="top-icon-btn ${sec === "settings" ? "active" : ""}" data-nav="settings" data-no-drag="1" title="${bi("偏好设置", "Settings")}">${ICO.settings}</button>
        <button class="top-icon-btn top-lang-btn" id="btn-toggle-lang" data-no-drag="1" data-no-i18n="1" title="${langToggleButtonTitle()}">${langToggleButtonLabel()}</button>
        <button class="top-icon-btn" id="btn-toggle-theme" data-no-drag="1" title="切换深浅色主题">${isDark ? ICO.sun : ICO.moon}</button>
        <div class="top-divider"></div>
        ${primaryCta}
      </div>
    </header>
  `;
}

// ------------------------------------------------------------------ Account Card & Sidebar

function renderAccountCard(acc: MuseAccountRecord, idx: number): string {
  if (!snapshot) return "";
  const isActive = snapshot.activeAccountId === acc.id;
  const isWarm = snapshot.warmAccountIds.includes(acc.id);
  const isSyncing = (snapshot.syncingAccountIds || []).includes(acc.id);
  const pageErr = snapshot.accountErrors.find((e) => e.accountId === acc.id);
  const botState = (snapshot.accountBotStates || []).find((b) => b.accountId === acc.id)?.status || "idle";
  const statusCls = pageErr
    ? "err"
    : acc.authState === "logged_out"
      ? "err"
      : botState === "needs_auth"
        ? "warn pulse"
        : botState === "working"
          ? "working pulse"
          : acc.authState === "authenticated"
            ? "ok"
            : "warn";

  const uiLocaleForAcc = resolvedUiLang();
  const quotaHoverTip = buildQuotaHoverTooltip(acc, uiLocaleForAcc);
  const initial = (acc.alias || "M").slice(0, 1).toUpperCase();
  const grad = avatarGradientFor(acc.id || acc.alias);

  const authBadge =
    acc.authState === "authenticated"
      ? `<span class="badge ok">${bi("已登录", "Signed in")}</span>`
      : acc.authState === "logged_out"
        ? `<span class="badge danger">${bi("未登录", "Signed out")}</span>`
        : `<span class="badge muted">${bi("待登录", "Pending")}</span>`;

  let quotaHtml = "";
  if (acc.quotaDetail) {
    const d = acc.quotaDetail;
    const pct = d.planUsedPercent ?? 0;
    const fillCls = pct >= 95 ? "danger" : pct >= 80 ? "warn" : "";
    const extraPct = typeof d.extraUsedPercent === "number" ? d.extraUsedPercent : null;
    const extraFillCls = extraPct !== null ? (extraPct >= 95 ? "danger" : extraPct >= 80 ? "warn" : "") : "";
    quotaHtml = `
      <div class="quota-box"${quotaHoverTip ? ` title="${esc(quotaHoverTip)}"` : ""}>
        <div class="quota-row">
          <span class="quota-label">${esc(d.planLabel)}</span>
          <strong class="quota-val">${esc(d.planValue)}</strong>
        </div>
        ${
          typeof d.planUsedPercent === "number"
            ? `<div class="quota-bar"><div class="quota-fill ${fillCls}" style="width:${pct}%"></div></div>`
            : ""
        }
        ${d.planSubtext ? `<div class="quota-row"><span style="color:var(--text-muted)">${esc(d.planSubtext)}</span></div>` : ""}
        ${
          d.extraLabel
            ? `<div class="quota-row quota-row-extra">
                <span class="quota-label">${esc(d.extraLabel)}</span>
                <strong class="quota-val">${esc(d.extraValue || "")}</strong>
              </div>
              ${extraPct !== null ? `<div class="quota-bar"><div class="quota-fill ${extraFillCls}" style="width:${extraPct}%"></div></div>` : ""}`
            : ""
        }
      </div>
    `;
  } else if (acc.quotaText && acc.quotaText !== "正在同步额度…") {
    quotaHtml = `<div class="quota-box"><div class="quota-row"><span>额度</span><strong>${esc(acc.quotaText)}</strong></div></div>`;
  } else if (isSyncing && acc.authState !== "logged_out") {
    quotaHtml = `<div class="quota-box"><div class="quota-row"><span style="color:var(--text-muted)">正在同步额度与状态…</span></div><div class="quota-bar"><div class="quota-fill syncing" style="width:45%"></div></div></div>`;
  }

  const subText =
    acc.email ||
    acc.note ||
    (acc.authState === "authenticated"
      ? isSyncing
        ? "已登录 · 正在同步邮箱与额度…"
        : "已登录（点邮箱图标识别）"
      : "待登录");

  if (!isActive) {
    let compactBarPct: number | null = null;
    let compactBarCls = "";
    let compactQuotaLabel = "";
    if (acc.authState === "logged_out") {
      compactQuotaLabel = "未登录";
    } else if (pageErr) {
      compactQuotaLabel = "状态异常";
    } else if (acc.quotaDetail) {
      const d = acc.quotaDetail;
      const pPct = typeof d.planUsedPercent === "number" ? d.planUsedPercent : null;
      const ePct = typeof d.extraUsedPercent === "number" ? d.extraUsedPercent : null;
      const safePlanLabel = d.planLabel || bi("基础额度", "Plan");
      if (pPct !== null && pPct >= 100 && ePct !== null) {
        compactBarPct = ePct;
        compactBarCls = ePct >= 95 ? "danger" : ePct >= 80 ? "warn" : "";
        compactQuotaLabel = `基础已满 · 额外 ${ePct}%`;
      } else if (pPct !== null) {
        compactBarPct = pPct;
        compactBarCls = pPct >= 95 ? "danger" : pPct >= 80 ? "warn" : "";
        compactQuotaLabel = `${safePlanLabel} ${pPct}%`;
      } else {
        compactQuotaLabel = d.planValue || safePlanLabel;
      }
    } else if (isSyncing) {
      compactQuotaLabel = "同步额度中…";
    } else if (acc.quotaText && acc.quotaText !== "正在同步额度…") {
      compactQuotaLabel = acc.quotaText;
    } else {
      compactQuotaLabel = acc.email || "点击切换";
    }

    const needsAuth = botState === "needs_auth";
    const compactTitle = `${acc.email || acc.alias}${needsAuth ? " · 等待确认 / 批准，点击前往" : isWarm ? " · 已后台预热，点击秒切" : ""}`;
    const warmPill = needsAuth
      ? `<span class="compact-warm-pill warn pulse-badge">待确认</span>`
      : botState === "working"
        ? `<span class="compact-warm-pill working">工作中</span>`
        : isWarm
          ? `<span class="compact-warm-pill" title="已后台预热，点击即可秒切">秒切</span>`
          : "";
    const pinBadge = acc.pinned ? `<span class="acc-pin-badge" title="已置顶">${ICO.pin}</span>` : "";
    const tagPills =
      acc.tags && acc.tags.length > 0
        ? `<div class="acc-tag-row compact">${acc.tags.slice(0, 3).map((tg) => `<span class="acc-tag-pill">${esc(tg)}</span>`).join("")}</div>`
        : "";

    return `
      <div class="acc-card compact ${isWarm ? "warm-ready" : ""} ${acc.pinned ? "pinned" : ""} ${needsAuth ? "needs-auth" : ""}" data-select-account="${esc(acc.id)}" draggable="true" title="${esc(compactTitle)}">
        <div class="acc-head">
          <div class="acc-avatar-wrap">
            <div class="acc-avatar compact ${acc.avatarUrl ? "has-photo" : ""}" style="${acc.avatarUrl ? "" : `background:${grad}`}">
              ${acc.avatarUrl ? `<img src="${esc(acc.avatarUrl)}" alt="" draggable="false" />` : esc(initial)}
            </div>
            <span class="acc-status-ring ${statusCls}"></span>
          </div>
          <div class="acc-main">
            <div class="acc-name-row">
              ${pinBadge}
              <span class="acc-name">${esc(acc.alias)}</span>
              ${warmPill}
              <span class="kbd">${formatAccountShortcutBadge(idx)}</span>
            </div>
            ${
              needsAuth
                ? `<div class="compact-auth-hint">等待确认 / 批准 · 点击前往处理</div>`
                : `<div class="compact-quota-row"${quotaHoverTip ? ` title="${esc(quotaHoverTip)}"` : ""}>
                    ${
                      isSyncing && compactBarPct === null
                        ? `<div class="quota-bar compact"><div class="quota-fill syncing" style="width:45%"></div></div>`
                        : compactBarPct !== null
                          ? `<div class="quota-bar compact"><div class="quota-fill ${compactBarCls}" style="width:${compactBarPct}%"></div></div>`
                          : ""
                    }
                    <span class="compact-quota-text ${pageErr || acc.authState === "logged_out" ? "danger" : ""}">${esc(compactQuotaLabel)}</span>
                  </div>`
            }
            ${tagPills}
          </div>
        </div>
      </div>
    `;
  }

  return `
    <div class="acc-card active ${acc.pinned ? "pinned" : ""} ${botState === "needs_auth" ? "needs-auth" : ""}" data-select-account="${esc(acc.id)}" draggable="true">
      <div class="acc-head">
        <div class="acc-avatar-wrap">
          <div class="acc-avatar ${acc.avatarUrl ? "has-photo" : ""}" style="${acc.avatarUrl ? "" : `background:${grad}`}">
            ${acc.avatarUrl ? `<img src="${esc(acc.avatarUrl)}" alt="" draggable="false" />` : esc(initial)}
          </div>
          <span class="acc-status-ring ${statusCls}" title="${esc(pageErr?.message || (botState === "working" ? "Muse Bot 工作中" : botState === "needs_auth" ? "等待授权确认" : acc.authState))}"></span>
        </div>
        <div class="acc-main">
          <div class="acc-name-row">
            ${acc.pinned ? `<span class="acc-pin-badge" title="已置顶">${ICO.pin}</span>` : ""}
            <span class="acc-name">${esc(acc.alias)}</span>
            <span class="kbd">${formatAccountShortcutBadge(idx)}</span>
          </div>
          <div class="acc-sub">${esc(subText)}</div>
        </div>
      </div>

      ${pageErr ? `<div class="msg-err">${esc(pageErr.message)}</div>` : ""}
      ${quotaHtml}

      <div class="acc-meta-row">
        ${authBadge}
        ${botState === "working" ? `<span class="badge">工作中</span>` : botState === "needs_auth" ? `<span class="badge warn">待授权</span>` : isWarm ? `<span class="badge ok">在线</span>` : ""}
        ${isSyncing ? `<span class="badge muted">同步中</span>` : ""}
        ${(acc.tags || []).map((tg) => `<span class="acc-tag-pill">${esc(tg)}</span>`).join("")}
      </div>

      <div class="acc-ops" data-stop-prop="1">
        <button class="btn xs ghost" data-edit-account="${esc(acc.id)}" title="账号备注 / 标签 / 时区">${ICO.sliders} 配置</button>
        <div class="spacer"></div>
        <button class="icon-op ${acc.pinned ? "active" : ""}" data-pin-account="${esc(acc.id)}" title="${acc.pinned ? "取消置顶" : "置顶账号"}">${ICO.pin}</button>
        <button class="icon-op" data-meta-center="${esc(acc.id)}" title="打开 Meta 账户中心识别邮箱">${ICO.mail}</button>
        <button class="icon-op" data-clear-account="${esc(acc.id)}" title="清理容器并重新登录">${ICO.logout}</button>
        <button class="icon-op danger" data-delete-account="${esc(acc.id)}" title="删除账号">${ICO.trash}</button>
      </div>
    </div>
  `;
}

function renderSidebar(): string {
  if (!snapshot || activeSection() !== "accounts") return "";
  const hideSidebarNotice = sidebarCollapsed || miniMode;
  const noticeHtml = hideSidebarNotice ? "" : renderSubViewNotice();
  const collapsedCls = sidebarCollapsed ? "collapsed" : "";

  const allTags = Array.from(
    new Set(snapshot.accounts.flatMap((a) => a.tags || []).map((tg) => tg.trim()).filter(Boolean))
  );
  if (selectedAccountTag && selectedAccountTag !== "__available__" && !allTags.includes(selectedAccountTag)) {
    selectedAccountTag = "";
  }
  const allowedIds = new Set(filterAccountsLocal(snapshot.accounts, accountSearch, selectedAccountTag).map((a) => a.id));
  const filtered = snapshot.accounts
    .map((acc, idx) => ({ acc, idx }))
    .filter(({ acc }) => allowedIds.has(acc.id))
    .sort((a, b) => Number(Boolean(b.acc.pinned)) - Number(Boolean(a.acc.pinned)) || a.idx - b.idx);

  const tagBarHtml =
    allTags.length > 0 || snapshot.accounts.length >= 4
      ? `<div class="tag-filter-row">
          <button class="tag-chip ${selectedAccountTag === "" ? "active" : ""}" data-filter-tag="">${bi("全部", "All")}</button>
          <button class="tag-chip ${selectedAccountTag === "__available__" ? "active" : ""}" data-filter-tag="__available__">${bi("可用", "Ready")}</button>
          ${allTags.map((tg) => `<button class="tag-chip ${selectedAccountTag === tg ? "active" : ""}" data-filter-tag="${esc(tg)}">${esc(tg)}</button>`).join("")}
        </div>`
      : "";

  const cards =
    snapshot.accounts.length === 0
      ? `<div class="hint-text" style="padding:18px 8px;text-align:center">暂无 Muse 账号。<br/>点击右上角「添加账号」开始使用。</div>`
      : filtered.length === 0
        ? `<div class="hint-text" style="padding:16px 8px;text-align:center">未找到匹配的账号。</div>`
        : filtered.map(({ acc, idx }) => renderAccountCard(acc, idx)).join("");

  const bgPendingAuth = snapshot.accounts.filter(
    (a) =>
      a.id !== snapshot!.activeAccountId &&
      (snapshot!.accountBotStates || []).some((b) => b.accountId === a.id && b.status === "needs_auth")
  );
  const pendingAuthBanner =
    bgPendingAuth.length > 0
      ? `<button class="auth-alert-banner" data-select-account="${esc(bgPendingAuth[0].id)}" title="点击立即切换到该账号处理确认">
          <span class="auth-alert-dot"></span>
          <span class="auth-alert-text">${
            bgPendingAuth.length === 1
              ? `「${esc(bgPendingAuth[0].alias)}」等待确认 / 批准`
              : `${bgPendingAuth.length} 个账号等待确认：${bgPendingAuth.slice(0, 2).map((a) => esc(a.alias)).join("、")}`
          }</span>
          <span class="auth-alert-go">前往 →</span>
        </button>`
      : "";

  return `
    <aside class="sidebar ${collapsedCls}">
      <div class="sidebar-top">
        <div class="search-box">
          <span class="search-box-ico">${ICO.search}</span>
          <input class="search-input" id="account-search-input" placeholder="筛选账号 / 邮箱 / 标签…" value="${esc(accountSearch)}" />
        </div>
        <button class="icon-op" id="btn-refresh-all" title="刷新所有账号额度">${ICO.refresh}</button>
      </div>
      ${tagBarHtml}
      ${pendingAuthBanner}
      ${noticeHtml}
      <div class="sidebar-body">${cards}</div>
      ${renderSidebarDownloadPill()}
      <div class="sidebar-foot">
        <span>${snapshot.accounts.length} 账号 · ${snapshot.warmAccountIds.length} 已预热</span>
        <span class="hint-text">${bi("物理隔离", "Isolated")}</span>
      </div>
    </aside>
  `;
}

// ------------------------------------------------------------------ Stages

function renderAccountsStage(): string {
  const acc = getActiveAccount();
  if (!acc || !snapshot) {
    return `
      <main class="stage dotted">
        <div class="atelier-empty">
          <div class="atelier-card">
            <div class="atelier-left">
              <div class="atelier-emblem">${BRAND_LOGO_SVG}</div>
              <div class="atelier-kicker">MULTI MUSE · HARDENED WINDOWS</div>
              <h2>在一个极简窗口里，<br/>安全切换多个 Muse</h2>
              <p>每个 Meta Muse 账号拥有完全独立的 WebView2 本地数据目录，100% 物理隔离；无多余本地监听端口，无非必要的外部网络请求。</p>
              <div class="atelier-actions">
                <button class="btn primary" id="btn-empty-add">${ICO.plus} 添加 Muse 账号</button>
              </div>
              <div class="hint-text" style="margin-top:6px">
                当前版本 v${esc(snapshot?.appVersion || "1.9.9")} · 安全精简版
              </div>
            </div>
            <div class="atelier-right">
              <div class="atelier-steps">
                <div class="atelier-step">
                  <div class="step-num">01</div>
                  <div>
                    <strong>独立 WebView2 物理隔离</strong>
                    <span>每个账号独占独立本地数据目录与会话持久化，左侧切号右侧直接聊天，互不串号。</span>
                  </div>
                </div>
                <div class="atelier-step">
                  <div class="step-num">02</div>
                  <div>
                    <strong>自动状态 / 额度 / 头像同步</strong>
                    <span>自动识别登录态、实时同步订阅与额外额度（含重置时间）及头像展示。</span>
                  </div>
                </div>
                <div class="atelier-step">
                  <div class="step-num">03</div>
                  <div>
                    <strong>自动审批默认关闭</strong>
                    <span>工具权限自动审批保持独立可选开关且默认关闭，开启前需二次确认，高危操作严格拦截。</span>
                  </div>
                </div>
              </div>
              <div class="atelier-shortcuts">
                <span>快捷键：</span>
                <span class="kbd" style="margin-left:0">${modKeyLabel()}1–9 切号</span>
                <span class="kbd" style="margin-left:0">${modKeyLabel()}[ / ] 上下号</span>
                <span class="kbd" style="margin-left:0">${modKeyLabel()}\\ 侧栏</span>
              </div>
            </div>
          </div>
        </div>
      </main>
    `;
  }

  const grad = avatarGradientFor(acc.id || acc.alias);
  const initial = (acc.alias || "M").slice(0, 1).toUpperCase();
  const hasMultipleAccounts = snapshot.accounts.length > 1;
  const planPct = acc.quotaDetail?.planUsedPercent ?? null;
  const isQuotaTight = planPct !== null && planPct >= 90;

  return `
    <main class="stage">
      <div class="subbar">
        <div class="nav-icon-group">
          <button class="icon-op" id="btn-muse-back" title="后退">${ICO.arrowLeft}</button>
          <button class="icon-op" id="btn-muse-forward" title="前进">${ICO.arrowRight}</button>
          <button class="icon-op" id="btn-muse-home" title="新建对话 / 回到 Muse 首页">${ICO.home}</button>
        </div>
        <div class="acc-avatar ${acc.avatarUrl ? "has-photo" : ""}" style="width:22px;height:22px;border-radius:6px;font-size:10.5px;${acc.avatarUrl ? "" : `background:${grad}`}">
          ${acc.avatarUrl ? `<img src="${esc(acc.avatarUrl)}" alt="" draggable="false" />` : esc(initial)}
        </div>
        <span class="subbar-title">${esc(acc.alias)}</span>
        ${
          (snapshot.accountErrors || []).some((e) => e.accountId === acc.id)
            ? `<button class="btn xs danger" id="btn-recover-active-container" title="${esc((snapshot.accountErrors || []).find((e) => e.accountId === acc.id)?.message || "")}">${ICO.refresh} ${bi("刷新恢复", "Reload")}</button>`
            : ""
        }
        <div class="spacer"></div>
        ${
          hasMultipleAccounts
            ? `<button class="btn sm ${isQuotaTight ? "warn-soft" : ""}" id="btn-switch-best-quota" title="切换到剩余额度最充裕的账号">${ICO.zap} ${isQuotaTight ? "额度将满 · 切充裕号" : "最充裕号"}</button>`
            : ""
        }
        <button class="btn sm" id="btn-refresh-cur-quota" title="同步当前账号额度">${ICO.zap} 额度</button>
        <button class="icon-op" id="btn-muse-copy-url" title="复制当前页面链接">${ICO.link}</button>
        <button class="icon-op" id="btn-reload-muse" title="刷新当前页面">${ICO.refresh}</button>
      </div>
      ${(() => {
        if (!isSplitViewActive() || !splitSecondaryAccountId) {
          return `
            <div class="stage-empty-simple" style="opacity:0.42;pointer-events:none">
              <p>正在呈现「${esc(acc.alias)}」的独立 Muse 会话容器…</p>
            </div>
          `;
        }
        const secAcc = snapshot!.accounts.find((a) => a.id === splitSecondaryAccountId);
        if (!secAcc) return "";
        const secGrad = avatarGradientFor(secAcc.alias);
        const secInitial = (secAcc.alias || "M").slice(0, 1).toUpperCase();
        const pct = (Math.max(0.28, Math.min(0.72, splitRatio)) * 100).toFixed(2);
        const otherOptions = snapshot!.accounts
          .filter((a) => a.id !== acc.id)
          .map(
            (a) =>
              `<option value="${esc(a.id)}" ${a.id === secAcc.id ? "selected" : ""}>${esc(a.alias)}</option>`
          )
          .join("");
        return `
          <div class="split-stage-shell" id="split-stage-shell">
            <div class="split-header-bar" style="grid-template-columns:calc(${pct}% - 3px) 6px 1fr">
              <div class="split-pane-head primary">
                <div class="acc-avatar ${acc.avatarUrl ? "has-photo" : ""}" style="width:18px;height:18px;border-radius:5px;font-size:9.5px;${acc.avatarUrl ? "" : `background:${grad}`}">
                  ${acc.avatarUrl ? `<img src="${esc(acc.avatarUrl)}" alt="" draggable="false" />` : esc(initial)}
                </div>
                <span class="split-pane-name">${esc(acc.alias)}</span>
                <span class="split-pane-tag">${bi("左屏", "Left")}</span>
              </div>
              <div class="split-header-cap" data-split-drag="1" title="${bi("拖动调整左右比例 · 双击复位 50/50", "Drag to resize · Double-click to reset")}"></div>
              <div class="split-pane-head secondary">
                <div class="acc-avatar ${secAcc.avatarUrl ? "has-photo" : ""}" style="width:18px;height:18px;border-radius:5px;font-size:9.5px;${secAcc.avatarUrl ? "" : `background:${secGrad}`}">
                  ${secAcc.avatarUrl ? `<img src="${esc(secAcc.avatarUrl)}" alt="" draggable="false" />` : esc(secInitial)}
                </div>
                <select class="split-pane-select" id="split-secondary-select" title="${bi("切换右侧分屏账号", "Switch right pane account")}">
                  ${otherOptions}
                </select>
                <span class="split-pane-tag secondary">${bi("右屏", "Right")}</span>
                <div class="spacer"></div>
                <button class="icon-op" id="btn-split-swap" title="${bi("互换左右账号", "Swap left and right")}">${ICO.swap}</button>
                <button class="icon-op" id="btn-split-close" title="${bi("退出分屏", "Exit Split View")}">${ICO.close}</button>
              </div>
            </div>
            <div class="split-divider-track">
              <div class="split-divider" id="split-divider" data-split-drag="1" style="left:calc(${pct}% - 3px)" title="${bi("拖动调整左右比例 · 双击复位 50/50", "Drag to resize · Double-click to reset")}"></div>
            </div>
          </div>
        `;
      })()}
    </main>
  `;
}

function renderSettingsStage(): string {
  if (!snapshot) return `<main class="stage"></main>`;
  const st = snapshot.settings;
  const preferSingle = st.autoApprovePreferSingle !== false;
  const noticeHtml = renderSubViewNotice();

  return `
    <main class="stage">
      <div class="stage-body">
        <div class="centered-canvas">
          <div class="canvas-header">
            <div>
              <h1>${bi("偏好设置", "Preferences")}</h1>
              <p>Multi Muse 安全精简版 v${esc(snapshot.appVersion)} · Windows Tauri 2 + WebView2</p>
            </div>
          </div>
          ${noticeHtml}

          <div class="panel-card">
            <div class="panel-card-title">${ICO.shield} ${bi("自动审批（独立可选开关）", "Auto-Approve (Optional)")}</div>
            <div class="toggle-row">
              <div>
                <strong>${bi("工具权限自动审批（默认关闭）", "Auto-Approve Tool Permissions (Off by Default)")}</strong>
                <small>${bi("手动开启后自动点击 Muse 工具授权弹窗，始终严格拦截删除、登出、支付、改密及对外共享等高危操作。", "When enabled, clicks Muse tool approval prompts while blocking destructive, logout, payment, and sharing actions.")}</small>
              </div>
              <input type="checkbox" class="switch" id="set-auto-approve" ${normalizeAutoApproveSetting(st.autoApprove) ? "checked" : ""} />
            </div>
            <div class="toggle-row">
              <div>
                <strong>${bi("自动审批策略", "Auto-Approve Strategy")}</strong>
                <small>${bi("默认优先点击「允许一次」；也可切换为优先点击「总是允许」（高危操作仍严格拦截）。", "Defaults to clicking Allow Once; can switch to prefer Always Allow (high-risk actions remain blocked).")}</small>
              </div>
              <select id="set-auto-approve-mode" class="select" style="min-width:205px">
                <option value="single" ${preferSingle ? "selected" : ""}>${bi("优先「允许一次」（推荐）", "Prefer Allow Once (Recommended)")}</option>
                <option value="always" ${!preferSingle ? "selected" : ""}>${bi("优先「总是允许」", "Prefer Always Allow")}</option>
              </select>
            </div>
          </div>

          <div class="panel-card">
            <div class="panel-card-title">${bi("会话与资源管理", "Sessions & Resources")}</div>
            <div class="toggle-row">
              <div>
                <strong>${bi("最大后台预热账号数", "Max Warm Background Accounts")}</strong>
                <small>${bi("保留最近使用的账号容器在后台以便秒切；设为 1 可获得最低内存占用与最稳妥的单活节奏。", "Keeps recently used accounts warm for instant switching; set to 1 for lowest memory usage.")}</small>
              </div>
              <select id="set-warm-account-limit" class="select" style="min-width:205px">
                ${[
                  { v: 1, label: "仅当前 1 个（最稳妥）" },
                  { v: 2, label: "最多 2 个（推荐）" },
                  { v: 3, label: "最多 3 个（更流畅）" },
                  { v: 8, label: "最多 8 个（全预热）" },
                ]
                  .map((opt) => {
                    const cur = st.isolateSameProxyKeepAlive ? 1 : (st.sameProxyWarmLimit ?? 2);
                    const matched = cur === opt.v || (opt.v === 8 && cur > 3);
                    return `<option value="${opt.v}" ${matched ? "selected" : ""}>${opt.label}</option>`;
                  })
                  .join("")}
              </select>
            </div>
            <div class="toggle-row">
              <div>
                <strong>${bi("后台账号静默休眠", "Pause Background Connections")}</strong>
                <small>${bi("切走后自动暂停隐藏账号的后台噪声请求并回收闲置容器，节省内存与电量；切回时自动无感恢复。", "Pauses background noise and reclaims idle containers when switched away.")}</small>
              </div>
              <input type="checkbox" class="switch" id="set-pause-bg-conns" ${st.pauseBackgroundConnections !== false ? "checked" : ""} />
            </div>
            <div class="toggle-row">
              <div>
                <strong>${bi("立即释放后台内存", "Free Background Memory")}</strong>
                <small>${bi("立即卸载非当前展示的后台 WebView2 进程（账号登录态与本地数据完整保留在磁盘）。", "Unloads hidden background WebView2 processes while keeping local sessions intact.")}</small>
              </div>
              <button class="btn sm" id="btn-free-bg-memory">${ICO.zap} ${bi("释放内存", "Free Memory")}</button>
            </div>
            <div class="toggle-row">
              <div>
                <strong>${bi("后台任务完成与授权提醒（系统桌面通知）", "Desktop Notifications")}</strong>
                <small>${bi("当后台或最小化的 Muse 账号完成回复，或等待授权确认时，发送 Windows 系统通知。", "Send Windows desktop notifications when a background Muse account finishes replying or awaits approval.")}</small>
              </div>
              <div style="display:flex;align-items:center;gap:8px">
                <button class="btn xs ghost" id="btn-test-desktop-notify" type="button">${bi("测试通知", "Test")}</button>
                <input type="checkbox" class="switch" id="set-desktop-notify" ${st.desktopNotifications !== false ? "checked" : ""} />
              </div>
            </div>
            <div class="toggle-row">
              <div>
                <strong>${bi("关闭窗口时最小化到系统托盘", "Minimize to System Tray on Close")}</strong>
                <small>${bi("保留系统托盘快捷入口与后台会话状态。", "Keep tray icon for quick restore.")}</small>
              </div>
              <input type="checkbox" class="switch" id="set-tray" ${st.minimizeToTray ? "checked" : ""} />
            </div>
            <div class="toggle-row">
              <div>
                <strong>${bi("下载保存目录", "Download Folder")}</strong>
                <small>${bi("留空则使用系统默认「下载」目录；支持自定义绝对路径（含 Windows UNC 路径）。", "Leave blank to use system Downloads; supports absolute paths and UNC paths.")}</small>
                <div class="field-row" style="margin-top:8px;gap:6px">
                  <input id="set-download-dir" class="input mono" style="flex:1;min-width:220px" value="${esc(st.downloadDir || "")}" placeholder="${esc(bi("默认系统下载目录", "System Downloads folder"))}" />
                  <button class="btn sm" id="btn-pick-download-dir">${bi("选择目录", "Browse")}</button>
                  <button class="btn sm primary" id="btn-save-download-dir">${bi("保存", "Save")}</button>
                  ${st.downloadDir ? `<button class="btn sm ghost" id="btn-reset-download-dir">${bi("恢复默认", "Reset")}</button>` : ""}
                </div>
              </div>
            </div>
          </div>

          <div class="panel-card">
            <div class="panel-card-title">${bi("外观与本地隐私", "Appearance & Local Privacy")}</div>
            <div class="toggle-row">
              <div>
                <strong>${t("settingsLangTitle", languagePref)}</strong>
                <small>${t("settingsLangDesc", languagePref)}</small>
              </div>
              <select id="set-language" class="select" style="width:140px">
                <option value="auto" ${languagePref === "auto" ? "selected" : ""}>${t("settingsLangAuto", languagePref)}</option>
                <option value="zh-CN" ${languagePref === "zh-CN" ? "selected" : ""}>简体中文</option>
                <option value="en-US" ${languagePref === "en-US" ? "selected" : ""}>English</option>
                <option value="ko-KR" ${languagePref === "ko-KR" ? "selected" : ""}>한국어</option>
              </select>
            </div>
            <div class="toggle-row">
              <div>
                <strong>${t("settingsThemeTitle", languagePref)}</strong>
                <small>${t("settingsThemeDesc", languagePref)}</small>
              </div>
              <select id="set-theme" class="select" style="width:140px">
                <option value="system" ${st.theme === "system" ? "selected" : ""}>${t("settingsThemeAuto", languagePref)}</option>
                <option value="light" ${st.theme === "light" ? "selected" : ""}>${t("settingsThemeLight", languagePref)}</option>
                <option value="dark" ${st.theme === "dark" ? "selected" : ""}>${t("settingsThemeDark", languagePref)}</option>
              </select>
            </div>
            <div class="toggle-row">
              <div>
                <strong>${bi("随头像动态强调色（可选）", "Dynamic Avatar Accent (Optional)")}</strong>
                <small>${bi("开启后自动提取当前 Muse 头像主色调微调界面强调色；关闭则保持默认主题色。", "Subtly adapts accent color from active Muse avatar; off keeps default accent.")}</small>
              </div>
              <input type="checkbox" class="switch" id="set-dynamic-accent" ${dynamicAvatarAccent ? "checked" : ""} />
            </div>
            <div class="toggle-row">
              <div>
                <strong>${t("settingsPinTitle", languagePref)}</strong>
                <small>${t("settingsPinDesc", languagePref)}</small>
              </div>
              <div class="field-row" style="gap:6px">
                <button class="btn sm" id="btn-open-pin-setup">${ICO.lock} ${privacyPin ? t("settingsPinChange", languagePref) : t("settingsPinSet", languagePref)}</button>
                ${privacyPin ? `<button class="btn sm" id="btn-settings-lock-now">${t("settingsPinLockNow", languagePref)}</button>` : ""}
                ${privacyPin ? `<button class="btn sm danger" id="btn-clear-pin">${t("settingsPinClear", languagePref)}</button>` : ""}
              </div>
            </div>
          </div>

          <div class="panel-card">
            <div class="panel-card-head">
              <div>
                <div class="panel-card-title">${bi("本地数据与安全声明", "Local Data & Security Profile")}</div>
                <div class="hint-text">数据目录：<code>${esc(snapshot.userDataDir)}</code></div>
                <div class="hint-text" style="margin-top:6px">
                  ${bi(
                    "安全精简模式：仅保留独立账号容器隔离、登录态与额度/头像同步及默认关闭的自动审批开关，无多余本地监听端口与额外外联能力。",
                    "Hardened minimal profile: isolated per-account containers, login/quota/avatar sync, and an opt-in auto-approve toggle (off by default), with zero extra listening ports or external sync services."
                  )}
                </div>
              </div>
              <button class="btn sm" id="btn-open-data-dir">${ICO.folder} ${bi("打开数据目录", "Open Folder")}</button>
            </div>
          </div>
        </div>
      </div>
    </main>
  `;
}

// ------------------------------------------------------------------ Modals

function renderModal(): string {
  if (!modal || !snapshot) return "";
  const modalBackdropCls = modalNeedsAnim ? "modal-backdrop animate-in" : "modal-backdrop";
  const modalBoxCls = modalNeedsAnim ? "modal-box animate-in" : "modal-box";

  if (modal.kind === "downloads") {
    const items = snapshot.downloads || [];
    const hasFinished = items.some((d) => d.status !== "downloading");
    const rowsHtml =
      items.length === 0
        ? `<div class="hint-text" style="padding:20px 0;text-align:center">当前没有下载记录</div>`
        : items
            .map((d) => {
              const isDl = d.status === "downloading";
              const isDone = d.status === "done";
              const isErr = d.status === "error";
              const hasTot = (d.totalBytes || 0) > 0;
              const pct = hasTot ? Math.min(100, Math.round((d.receivedBytes / d.totalBytes) * 100)) : 0;
              const meta = isDl
                ? hasTot
                  ? `${formatDownloadSize(d.receivedBytes)} / ${formatDownloadSize(d.totalBytes)} (${pct}%)`
                  : `${formatDownloadSize(d.receivedBytes)} · 下载中…`
                : isDone
                  ? `已保存 · ${formatDownloadSize(d.totalBytes || d.receivedBytes)}`
                  : isErr
                    ? `下载失败：${d.error || "未知错误"}`
                    : "已取消";
              return `
                <div class="dl-modal-item" data-dl-item-id="${esc(d.id)}">
                  <div class="dl-modal-item-top">
                    <div class="dl-modal-item-info">
                      <div class="dl-modal-item-name" title="${esc(d.filename)}">${esc(d.filename)}</div>
                      <div class="dl-modal-item-meta ${isErr ? "danger" : ""}" data-dl-item-meta="${esc(d.id)}">${esc(meta)}</div>
                    </div>
                    <div class="dl-modal-item-ops">
                      ${
                        isDl
                          ? `<button class="btn xs" data-cancel-download="${esc(d.id)}">取消</button>`
                          : isDone
                            ? `<button class="btn xs primary" data-reveal-download="${esc(d.path)}">${revealInFolderLabel()}</button>`
                            : ""
                      }
                    </div>
                  </div>
                  ${
                    isDl
                      ? `<div class="quota-bar"><div class="quota-fill ${hasTot ? "" : "syncing"}" data-dl-item-bar="${esc(d.id)}" style="width:${hasTot ? pct : 36}%"></div></div>`
                      : ""
                  }
                </div>
              `;
            })
            .join("");

    return `
      <div class="${modalBackdropCls}" id="modal-backdrop">
        <div class="${modalBoxCls}">
          <div class="modal-head">
            <span>下载管理 · 保存至「下载」文件夹</span>
            <button class="icon-op" id="btn-close-modal">${ICO.close}</button>
          </div>
          <div class="modal-body">
            <div class="dl-modal-list">${rowsHtml}</div>
          </div>
          <div class="modal-foot">
            ${hasFinished ? `<button class="btn" id="btn-clear-downloads">清空已完成</button>` : ""}
            <button class="btn" id="btn-open-downloads-dir">打开下载文件夹</button>
            <button class="btn primary" id="btn-cancel-modal">关闭</button>
          </div>
        </div>
      </div>
    `;
  }

  if (modal.kind === "account") {
    const curTz = (modal.timezone || "").trim();
    const inTzPresets = COMMON_TIMEZONE_PRESETS.some((z) => z.value === curTz);
    const selectedTz = inTzPresets ? curTz : "__custom__";
    return `
      <div class="${modalBackdropCls}" id="modal-backdrop">
        <div class="${modalBoxCls}">
          <div class="modal-head">
            <span>${modal.editingId ? "账号设置" : "新增 Muse 账号"}</span>
            <button class="icon-op" id="btn-close-modal">${ICO.close}</button>
          </div>
          <div class="modal-body">
            <div class="field">
              <label>账号名称 / 备注名（留空则登录后自动识别邮箱）</label>
              <input id="m-acc-alias" class="input" placeholder="例如 Muse 主号 / work@gmail.com" value="${esc(modal.alias)}" />
            </div>
            ${
              modal.editingId
                ? `<div class="field">
                    <label>登录关联邮箱（修改后自动锁定，不会被页面内容覆盖）</label>
                    <input id="m-acc-email" class="input" placeholder="留空则从 Meta 账户中心自动识别" value="${esc(modal.email)}" />
                  </div>`
                : ""
            }
            <div class="field">
              <label>备注说明（选填）</label>
              <input id="m-acc-note" class="input" placeholder="如：主力号 / 备用号" value="${esc(modal.note)}" />
            </div>
            <div class="field">
              <label>分组标签（选填，多个标签用逗号分隔）</label>
              <input id="m-acc-tags" class="input" placeholder="例如：主力, 调研, 备用" value="${esc(modal.tags)}" />
            </div>
            <div class="field">
              <label>${bi("锁定时区（选填）", "Lock Time Zone (optional)")}</label>
              <select id="m-acc-tz-select" class="input" style="margin-bottom:${selectedTz === "__custom__" ? "6px" : "0"}">
                ${COMMON_TIMEZONE_PRESETS.map(
                  (z) =>
                    `<option value="${esc(z.value)}" ${selectedTz === z.value ? "selected" : ""}>${esc(pickLocaleField(z.labelZh, z.labelEn))}</option>`
                ).join("")}
                <option value="__custom__" ${selectedTz === "__custom__" ? "selected" : ""}>${bi("自定义 IANA 时区…", "Custom IANA Time Zone…")}</option>
              </select>
              <input id="m-acc-tz" class="input" style="display:${selectedTz === "__custom__" ? "block" : "none"}" placeholder="${bi("输入 IANA 时区，如 America/Los_Angeles", "Enter IANA time zone, e.g. America/Los_Angeles")}" value="${esc(modal.timezone)}" />
            </div>
          </div>
          <div class="modal-foot">
            <button class="btn" id="btn-cancel-modal">取消</button>
            <button class="btn primary" id="btn-submit-account">${modal.editingId ? "保存修改" : "创建并打开"}</button>
          </div>
        </div>
      </div>
    `;
  }

  if (modal.kind === "pin_setup") {
    return `
      <div class="${modalBackdropCls}" id="modal-backdrop">
        <div class="${modalBoxCls}" style="max-width:420px">
          <div class="modal-head">
            <span>${ICO.lock} ${t("settingsPinTitle", languagePref)}</span>
            <button class="icon-op" id="btn-close-modal">${ICO.close}</button>
          </div>
          <div class="modal-body">
            <div class="field">
              <label>${bi("请输入 4–8 位数字 PIN 码", "Enter 4–8 digit PIN")}</label>
              <input id="m-pin-1" class="input mono" type="password" inputmode="numeric" maxlength="8" placeholder="••••" />
            </div>
            <div class="field">
              <label>${bi("再次确认 PIN 码", "Confirm PIN")}</label>
              <input id="m-pin-2" class="input mono" type="password" inputmode="numeric" maxlength="8" placeholder="••••" />
            </div>
            ${modal.error ? `<div class="msg-err">${esc(modal.error)}</div>` : ""}
          </div>
          <div class="modal-foot">
            <button class="btn" id="btn-cancel-modal">取消</button>
            <button class="btn primary" id="btn-submit-pin">${bi("保存 PIN", "Save PIN")}</button>
          </div>
        </div>
      </div>
    `;
  }

  if (modal.kind === "auto_approve_confirm") {
    return `
      <div class="${modalBackdropCls}" id="modal-backdrop">
        <div class="${modalBoxCls}" id="auto-approve-confirm-modal" style="max-width:480px" role="dialog" aria-modal="true">
          <div class="modal-head">
            <span>${ICO.shield} ${esc(t("autoApproveConfirmTitle", languagePref))}</span>
            <button class="icon-op" id="btn-close-modal" title="${esc(t("autoApproveConfirmCancel", languagePref))}">${ICO.close}</button>
          </div>
          <div class="modal-body">
            <p style="margin:0;line-height:1.6">${esc(t("autoApproveConfirmBody", languagePref))}</p>
            <div class="msg-err" style="line-height:1.55">${esc(t("autoApproveConfirmRisk", languagePref))}</div>
          </div>
          <div class="modal-foot">
            <button class="btn" id="btn-cancel-modal">${esc(t("autoApproveConfirmCancel", languagePref))}</button>
            <button class="btn danger" id="btn-confirm-auto-approve">${esc(t("autoApproveConfirmOk", languagePref))}</button>
          </div>
        </div>
      </div>
    `;
  }

  return "";
}

function renderLockScreen(): string {
  return `
    <div class="lock-overlay">
      <div class="lock-card">
        <div class="lock-emblem">${BRAND_LOGO_SVG}</div>
        <h2>${t("lockHeading", languagePref)}</h2>
        <p>${t("lockSub", languagePref)}</p>
        <input id="lock-pin-input" class="input mono" type="password" inputmode="numeric" maxlength="8" placeholder="${t("lockPlaceholder", languagePref)}" style="text-align:center;font-size:18px;letter-spacing:6px" />
        ${lockError ? `<div class="msg-err" style="width:100%;text-align:center">${esc(lockError)}</div>` : ""}
        <button class="btn primary" id="btn-unlock-pin" style="width:100%;justify-content:center">${t("lockUnlock", languagePref)}</button>
      </div>
    </div>
  `;
}

// ------------------------------------------------------------------ Layout & Render

function scheduleStageLayoutReport(): void {
  if (stageLayoutTimer !== null) window.clearTimeout(stageLayoutTimer);
  stageLayoutTimer = window.setTimeout(() => {
    stageLayoutTimer = null;
    reportStageLayout();
  }, 200);
}

function reportStageLayout(): void {
  const sidebar = document.querySelector(".sidebar:not(.collapsed)");
  const topbar = document.querySelector(".topbar");
  const subbar = document.querySelector(".subbar");
  const rect = (el: Element | null) => (el ? el.getBoundingClientRect() : null);
  const sidebarRect = rect(sidebar);
  const topbarRect = rect(topbar);
  const subbarRect = rect(subbar);
  const layout = {
    sidebarWidth: sidebarRect && sidebarRect.width > 40 ? sidebarRect.width : null,
    stageTop: subbarRect && subbarRect.bottom > 40 ? subbarRect.bottom : null,
    topBarHeight: topbarRect && topbarRect.height > 10 ? topbarRect.height : null,
    viewportWidth: window.innerWidth,
    viewportHeight: window.innerHeight,
  };
  if (!layout.viewportWidth || !layout.viewportHeight) return;
  const key = JSON.stringify(layout);
  if (key === lastReportedStageLayout) return;
  lastReportedStageLayout = key;
  void api.reportStageLayout(layout).catch(() => {
    lastReportedStageLayout = "";
  });
}

function render(): void {
  applyTheme();
  applyDynamicAvatarAccent();
  const root = document.getElementById("app");
  if (!root || !snapshot) return;

  const curNotice = snapshot.notice || null;
  if (curNotice !== lastSeenSnapshotNotice) {
    lastSeenSnapshotNotice = curNotice;
    if (snapshotNoticeTimer !== null) {
      window.clearTimeout(snapshotNoticeTimer);
      snapshotNoticeTimer = null;
    }
    if (curNotice) {
      if (dismissedSnapshotNotice === curNotice) {
        dismissedSnapshotNotice = null;
      }
      snapshotNoticeTimer = window.setTimeout(() => {
        snapshotNoticeTimer = null;
        if (snapshot?.notice === curNotice) {
          dismissedSnapshotNotice = curNotice;
          render();
        }
      }, 5000);
    } else {
      dismissedSnapshotNotice = null;
    }
  }

  if (appLocked && privacyPin) {
    const existingPin = document.getElementById("lock-pin-input") as HTMLInputElement | null;
    const savedPinVal = existingPin?.value || "";
    const wasFocused = document.activeElement === existingPin;
    lastRenderedShellHtml = "";
    void api.setModalOpen(true);
    root.innerHTML = renderLockScreen();
    const inp = document.getElementById("lock-pin-input") as HTMLInputElement | null;
    if (inp && savedPinVal) inp.value = savedPinVal;
    const tryUnlock = () => {
      if ((inp?.value || "").trim() === privacyPin) {
        appLocked = false;
        lockError = "";
        void api.setModalOpen(Boolean(modal));
        render();
      } else {
        lockError = t("lockWrong", languagePref);
        if (inp) inp.value = "";
        render();
      }
    };
    document.getElementById("btn-unlock-pin")?.addEventListener("click", tryUnlock);
    inp?.addEventListener("keydown", (e) => {
      if (e.key === "Enter") tryUnlock();
    });
    if (wasFocused || !existingPin) inp?.focus();
    return;
  }

  const prevSidebarScroll = document.querySelector(".sidebar-body")?.scrollTop ?? 0;
  const prevStageScroll = document.querySelector(".stage-body")?.scrollTop ?? 0;
  const prevModalScroll = document.querySelector(".modal-body")?.scrollTop ?? 0;
  const activeEl = document.activeElement as HTMLElement | null;
  const restoreSearchFocus = activeEl?.id === "account-search-input";
  const searchSelStart = restoreSearchFocus ? (activeEl as HTMLInputElement).selectionStart : null;
  const searchSelEnd = restoreSearchFocus ? (activeEl as HTMLInputElement).selectionEnd : null;

  const sec = activeSection();
  const stageHtml = miniMode
    ? `<main class="stage"></main>`
    : sec === "settings"
      ? renderSettingsStage()
      : renderAccountsStage();

  const showFloatingNotice = sec === "accounts" && (sidebarCollapsed || miniMode);
  const floatingNoticeHtml = showFloatingNotice
    ? (() => {
        const inner = renderSubViewNotice();
        return inner ? `<div class="floating-topbar-notice">${inner}</div>` : "";
      })()
    : "";

  const nextHtml = `
    <div class="app-frame">
      ${renderTopBar()}
      ${floatingNoticeHtml}
      <div class="workspace">
        ${miniMode ? "" : renderSidebar()}
        ${stageHtml}
      </div>
    </div>
    ${renderModal()}
  `;
  const resolvedLang = resolveLang(languagePref);
  document.documentElement.lang = resolvedLang;
  if (nextHtml === lastRenderedShellHtml && resolvedLang === lastRenderedShellLang) {
    return;
  }

  root.innerHTML = nextHtml;
  lastRenderedShellHtml = nextHtml;
  lastRenderedShellLang = resolvedLang;
  if (resolvedLang !== "zh-CN") {
    applyLocaleDomPass(root, resolvedLang);
  }

  const sb = root.querySelector(".sidebar-body");
  if (sb && prevSidebarScroll > 0) sb.scrollTop = prevSidebarScroll;
  const stBody = root.querySelector(".stage-body");
  if (stBody && prevStageScroll > 0) stBody.scrollTop = prevStageScroll;
  const mBody = root.querySelector(".modal-body");
  if (mBody && prevModalScroll > 0) mBody.scrollTop = prevModalScroll;

  if (restoreSearchFocus) {
    const inp = document.getElementById("account-search-input") as HTMLInputElement | null;
    if (inp) {
      inp.focus();
      if (searchSelStart !== null && searchSelEnd !== null) {
        inp.setSelectionRange(searchSelStart, searchSelEnd);
      }
    }
  }

  bindEvents();
  requestAnimationFrame(reportStageLayout);
}

// ------------------------------------------------------------------ Events

function openAddAccountModal(): Promise<void> {
  return openModal({
    kind: "account",
    editingId: null,
    alias: "",
    email: "",
    note: "",
    tags: "",
    timezone: "",
  });
}

function bindEvents(): void {
  if (!snapshot) return;

  // Navigation
  document.querySelectorAll<HTMLElement>("[data-nav]").forEach((el) => {
    el.addEventListener("click", async () => {
      const sec: HardenedSection = el.dataset.nav === "settings" ? "settings" : "accounts";
      try {
        snapshot = await api.setSection(sec);
        render();
      } catch (err) {
        showToast(String(err), true);
      }
    });
  });

  document.getElementById("btn-back-workspace")?.addEventListener("click", async () => {
    snapshot = await api.setSection("accounts");
    render();
  });

  document.getElementById("btn-top-primary-cta")?.addEventListener("click", () => {
    void openAddAccountModal();
  });

  document.getElementById("btn-empty-add")?.addEventListener("click", () => {
    void openAddAccountModal();
  });

  document.getElementById("btn-toggle-sidebar")?.addEventListener("click", () => {
    void toggleSidebar();
  });

  document.getElementById("btn-toggle-split-view")?.addEventListener("click", async () => {
    if (isSplitViewActive()) {
      await closeSplitView();
    } else {
      await openSplitView();
    }
  });

  document.getElementById("btn-toggle-mini-mode")?.addEventListener("click", async () => {
    const res = await api.setMiniMode(!miniMode);
    miniMode = Boolean(res.mini);
    render();
    scheduleStageLayoutReport();
  });

  document.querySelectorAll<HTMLElement>("[data-mini-select-acc]").forEach((el) => {
    el.addEventListener("click", async () => {
      const id = el.dataset.miniSelectAcc!;
      snapshot = await api.selectAccount(id);
      render();
    });
  });

  document.getElementById("btn-lock-now")?.addEventListener("click", () => {
    if (privacyPin) {
      appLocked = true;
      lockError = "";
      render();
    }
  });

  document.getElementById("btn-toggle-lang")?.addEventListener("click", () => {
    languagePref = cycleLanguageMode();
    saveLanguagePref(languagePref);
    render();
  });

  document.getElementById("btn-toggle-theme")?.addEventListener("click", async () => {
    const isDark = document.documentElement.dataset.theme === "dark";
    snapshot = await api.updateSettings({ theme: isDark ? "light" : "dark" });
    render();
  });

  document.getElementById("btn-dismiss-notice")?.addEventListener("click", () => {
    localToast = null;
    if (snapshot?.notice) dismissedSnapshotNotice = snapshot.notice;
    render();
  });

  // Search & tag filter
  document.getElementById("account-search-input")?.addEventListener("input", (e) => {
    accountSearch = (e.target as HTMLInputElement).value;
    render();
  });

  document.querySelectorAll<HTMLElement>("[data-filter-tag]").forEach((btn) => {
    btn.addEventListener("click", () => {
      selectedAccountTag = btn.dataset.filterTag || "";
      render();
    });
  });

  document.getElementById("btn-refresh-all")?.addEventListener("click", async () => {
    showToast(bi("正在同步所有已预热账号额度…", "Refreshing quota for warm accounts…"));
    snapshot = await api.refreshAccountQuota();
    render();
  });

  // Account cards & drag-drop reorder
  document.querySelectorAll<HTMLElement>("[data-stop-prop]").forEach((el) => {
    el.addEventListener("click", (e) => e.stopPropagation());
  });

  document.querySelectorAll<HTMLElement>("[data-select-account]").forEach((card) => {
    card.addEventListener("click", async () => {
      const id = card.dataset.selectAccount!;
      try {
        snapshot = await api.selectAccount(id);
        render();
      } catch (err) {
        showToast(String(err), true);
      }
    });

    if (card.getAttribute("draggable") === "true") {
      card.addEventListener("dragstart", (e) => {
        draggedAccountId = card.dataset.selectAccount || null;
        card.classList.add("dragging");
        if (e.dataTransfer && draggedAccountId) {
          e.dataTransfer.effectAllowed = "move";
          e.dataTransfer.setData("text/plain", draggedAccountId);
        }
      });
      card.addEventListener("dragend", () => {
        draggedAccountId = null;
        card.classList.remove("dragging");
        document.querySelectorAll(".acc-card.drag-over").forEach((n) => n.classList.remove("drag-over"));
      });
      card.addEventListener("dragover", (e) => {
        const targetId = card.dataset.selectAccount;
        if (!draggedAccountId || !targetId || draggedAccountId === targetId) return;
        e.preventDefault();
        card.classList.add("drag-over");
      });
      card.addEventListener("dragleave", () => {
        card.classList.remove("drag-over");
      });
      card.addEventListener("drop", async (e) => {
        e.preventDefault();
        card.classList.remove("drag-over");
        const targetId = card.dataset.selectAccount;
        if (!draggedAccountId || !targetId || draggedAccountId === targetId || !snapshot) return;
        const ids = snapshot.accounts.map((a) => a.id);
        const fromIdx = ids.indexOf(draggedAccountId);
        const toIdx = ids.indexOf(targetId);
        if (fromIdx < 0 || toIdx < 0) return;
        ids.splice(fromIdx, 1);
        ids.splice(toIdx, 0, draggedAccountId);
        draggedAccountId = null;
        snapshot = await api.reorderAccounts(ids);
        render();
      });
    }
  });

  document.querySelectorAll<HTMLElement>("[data-edit-account]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const acc = snapshot?.accounts.find((a) => a.id === btn.dataset.editAccount);
      if (!acc) return;
      void openModal({
        kind: "account",
        editingId: acc.id,
        alias: acc.alias,
        email: acc.email || "",
        note: acc.note || "",
        tags: (acc.tags || []).join(", "),
        timezone: acc.timezone || "",
      });
    });
  });

  document.querySelectorAll<HTMLElement>("[data-pin-account]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      snapshot = await api.togglePinAccount(btn.dataset.pinAccount!);
      render();
    });
  });

  document.querySelectorAll<HTMLElement>("[data-meta-center]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      snapshot = await api.openMetaAccountCenter(btn.dataset.metaCenter!);
      render();
    });
  });

  document.querySelectorAll<HTMLElement>("[data-clear-account]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const id = btn.dataset.clearAccount!;
      const acc = snapshot?.accounts.find((a) => a.id === id);
      if (!window.confirm(`确定要清理「${acc?.alias || id}」的本地会话并重新登录吗？`)) return;
      snapshot = await api.clearAccountSession(id);
      render();
    });
  });

  document.querySelectorAll<HTMLElement>("[data-delete-account]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const id = btn.dataset.deleteAccount!;
      const acc = snapshot?.accounts.find((a) => a.id === id);
      if (!window.confirm(`确定要删除账号「${acc?.alias || id}」及其独立数据目录吗？此操作不可恢复。`)) return;
      snapshot = await api.deleteAccount(id);
      render();
    });
  });

  // Active account subbar
  document.getElementById("btn-muse-back")?.addEventListener("click", () => void api.navigateActiveMuse("back"));
  document.getElementById("btn-muse-forward")?.addEventListener("click", () => void api.navigateActiveMuse("forward"));
  document.getElementById("btn-muse-home")?.addEventListener("click", () => void api.navigateActiveMuse("home"));
  document.getElementById("btn-reload-muse")?.addEventListener("click", () => void api.reloadActiveMuse());
  document.getElementById("btn-recover-active-container")?.addEventListener("click", () => void api.reloadActiveMuse());
  document.getElementById("btn-muse-copy-url")?.addEventListener("click", () => void api.copyActiveMuseUrl(true));
  document.getElementById("btn-refresh-cur-quota")?.addEventListener("click", async () => {
    const id = snapshot?.activeAccountId || undefined;
    snapshot = await api.refreshAccountQuota(id);
    render();
  });
  document.getElementById("btn-switch-best-quota")?.addEventListener("click", async () => {
    try {
      snapshot = await api.switchToBestQuotaAccount();
      render();
    } catch (err) {
      showToast(String(err), true);
    }
  });

  // Split View controls
  document.getElementById("split-secondary-select")?.addEventListener("change", async (e) => {
    const nextId = (e.target as HTMLSelectElement).value;
    if (nextId) await openSplitView(nextId);
  });
  document.getElementById("btn-split-swap")?.addEventListener("click", () => void swapSplitAccounts());
  document.getElementById("btn-split-close")?.addEventListener("click", () => void closeSplitView());

  document.querySelectorAll<HTMLElement>("[data-split-drag]").forEach((handle) => {
    handle.addEventListener("dblclick", async () => {
      splitRatio = 0.5;
      if (splitSecondaryAccountId) {
        await api.setSplitView(splitSecondaryAccountId, splitRatio);
        render();
      }
    });
    handle.addEventListener("mousedown", (ev) => {
      ev.preventDefault();
      const shell = document.getElementById("split-stage-shell");
      if (!shell || !splitSecondaryAccountId) return;
      const rect = shell.getBoundingClientRect();
      if (rect.width <= 0) return;
      const onMove = (mEv: MouseEvent) => {
        const next = Math.max(0.28, Math.min(0.72, (mEv.clientX - rect.left) / rect.width));
        splitRatio = next;
        const pct = (next * 100).toFixed(2);
        const bar = shell.querySelector<HTMLElement>(".split-header-bar");
        const div = document.getElementById("split-divider");
        if (bar) bar.style.gridTemplateColumns = `calc(${pct}% - 3px) 6px 1fr`;
        if (div) div.style.left = `calc(${pct}% - 3px)`;
        void api.setSplitView(splitSecondaryAccountId, splitRatio);
      };
      const onUp = () => {
        window.removeEventListener("mousemove", onMove);
        window.removeEventListener("mouseup", onUp);
      };
      window.addEventListener("mousemove", onMove);
      window.addEventListener("mouseup", onUp);
    });
  });

  // Downloads pill & modal
  document.getElementById("btn-open-downloads-modal")?.addEventListener("click", () => {
    void openModal({ kind: "downloads" });
  });
  document.querySelectorAll<HTMLElement>("[data-reveal-download]").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      void api.revealDownload(btn.dataset.revealDownload || "");
    });
  });
  document.querySelectorAll<HTMLElement>("[data-cancel-download]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      snapshot = await api.cancelDownload(btn.dataset.cancelDownload!);
      render();
    });
  });
  document.getElementById("btn-clear-downloads")?.addEventListener("click", async () => {
    snapshot = await api.clearFinishedDownloads();
    render();
  });
  document.getElementById("btn-open-downloads-dir")?.addEventListener("click", () => {
    void api.revealDownload("");
  });

  // Settings controls
  document.getElementById("set-auto-approve")?.addEventListener("change", async (e) => {
    const toggle = e.target as HTMLInputElement;
    const nextChecked = toggle.checked;
    autoApproveController.syncFromSettings(snapshot?.settings.autoApprove);
    try {
      const outcome = await autoApproveController.requestToggle(nextChecked);
      if (outcome.needsConfirm) {
        // Revert UI checkbox immediately; only confirmed action may persist true.
        toggle.checked = false;
        await openModal({ kind: "auto_approve_confirm" });
        return;
      }
      if (outcome.persisted) {
        showToast(bi("已关闭自动审批", "Auto-approve disabled"));
      }
    } catch (err) {
      toggle.checked = normalizeAutoApproveSetting(snapshot?.settings.autoApprove);
      showToast(String(err), true);
    }
  });

  document.getElementById("set-auto-approve-mode")?.addEventListener("change", async (e) => {
    const preferSingle = (e.target as HTMLSelectElement).value !== "always";
    snapshot = await api.updateSettings({ autoApprovePreferSingle: preferSingle });
    render();
  });

  document.getElementById("set-warm-account-limit")?.addEventListener("change", async (e) => {
    const val = Number((e.target as HTMLSelectElement).value) || 2;
    snapshot = await api.updateSettings({
      sameProxyWarmLimit: val,
      isolateSameProxyKeepAlive: val <= 1,
    });
    render();
  });

  document.getElementById("set-pause-bg-conns")?.addEventListener("change", async (e) => {
    snapshot = await api.updateSettings({ pauseBackgroundConnections: (e.target as HTMLInputElement).checked });
    render();
  });

  document.getElementById("btn-free-bg-memory")?.addEventListener("click", async () => {
    const res = await api.freeBackgroundMemory();
    showToast(
      res.freed > 0
        ? bi(`已释放 ${res.freed} 个后台容器内存`, `Freed ${res.freed} background container(s)`)
        : bi("当前无闲置后台容器需要释放", "No idle background containers to free")
    );
  });

  document.getElementById("set-desktop-notify")?.addEventListener("change", async (e) => {
    snapshot = await api.updateSettings({ desktopNotifications: (e.target as HTMLInputElement).checked });
    render();
  });

  document.getElementById("btn-test-desktop-notify")?.addEventListener("click", async () => {
    const res = await api.sendTestNotification();
    if (!res.ok) showToast(res.error || "通知发送失败", true);
    else showToast(bi("已发送系统测试通知", "Test desktop notification sent"));
  });

  document.getElementById("set-tray")?.addEventListener("change", async (e) => {
    snapshot = await api.updateSettings({ minimizeToTray: (e.target as HTMLInputElement).checked });
    render();
  });

  document.getElementById("btn-pick-download-dir")?.addEventListener("click", async () => {
    const picked = await api.pickDownloadDir();
    if (picked) {
      const inp = document.getElementById("set-download-dir") as HTMLInputElement | null;
      if (inp) inp.value = picked;
    }
  });

  document.getElementById("btn-save-download-dir")?.addEventListener("click", async () => {
    const inp = document.getElementById("set-download-dir") as HTMLInputElement | null;
    try {
      snapshot = await api.updateSettings({ downloadDir: (inp?.value || "").trim() });
      showToast(bi("已保存下载目录设置", "Download folder saved"));
    } catch (err) {
      showToast(String(err), true);
    }
  });

  document.getElementById("btn-reset-download-dir")?.addEventListener("click", async () => {
    snapshot = await api.updateSettings({ downloadDir: "" });
    showToast(bi("已恢复系统默认下载目录", "Reset to system Downloads folder"));
  });

  document.getElementById("set-language")?.addEventListener("change", (e) => {
    languagePref = (e.target as HTMLSelectElement).value as LanguageMode;
    saveLanguagePref(languagePref);
    render();
  });

  document.getElementById("set-theme")?.addEventListener("change", async (e) => {
    snapshot = await api.updateSettings({
      theme: (e.target as HTMLSelectElement).value as "system" | "light" | "dark",
    });
    render();
  });

  document.getElementById("set-dynamic-accent")?.addEventListener("change", (e) => {
    dynamicAvatarAccent = (e.target as HTMLInputElement).checked;
    try {
      localStorage.setItem(DYNAMIC_ACCENT_KEY, dynamicAvatarAccent ? "1" : "0");
    } catch {}
    render();
  });

  document.getElementById("btn-open-pin-setup")?.addEventListener("click", () => {
    void openModal({ kind: "pin_setup" });
  });
  document.getElementById("btn-settings-lock-now")?.addEventListener("click", () => {
    if (privacyPin) {
      appLocked = true;
      lockError = "";
      render();
    }
  });
  document.getElementById("btn-clear-pin")?.addEventListener("click", () => {
    privacyPin = "";
    appLocked = false;
    try {
      localStorage.removeItem(PIN_STORAGE_KEY);
    } catch {}
    showToast(bi("已关闭隐私锁屏", "PIN lock disabled"));
  });

  document.getElementById("btn-open-data-dir")?.addEventListener("click", () => {
    void api.openDataDir();
  });

  // Modal controls
  document.getElementById("btn-close-modal")?.addEventListener("click", () => void openModal(null));
  document.getElementById("btn-cancel-modal")?.addEventListener("click", () => void openModal(null));
  document.getElementById("modal-backdrop")?.addEventListener("click", (e) => {
    if (e.target === e.currentTarget) void openModal(null);
  });

  if (modal?.kind === "account") {
    const tzSelect = document.getElementById("m-acc-tz-select") as HTMLSelectElement | null;
    const tzInput = document.getElementById("m-acc-tz") as HTMLInputElement | null;
    tzSelect?.addEventListener("change", () => {
      if (!tzInput) return;
      if (tzSelect.value === "__custom__") {
        tzInput.style.display = "block";
        tzInput.focus();
      } else {
        tzInput.style.display = "none";
        tzInput.value = tzSelect.value;
      }
    });

    document.getElementById("btn-submit-account")?.addEventListener("click", async () => {
      const alias = ((document.getElementById("m-acc-alias") as HTMLInputElement | null)?.value || "").trim();
      const emailEl = document.getElementById("m-acc-email") as HTMLInputElement | null;
      const note = ((document.getElementById("m-acc-note") as HTMLInputElement | null)?.value || "").trim();
      const rawTags = ((document.getElementById("m-acc-tags") as HTMLInputElement | null)?.value || "").trim();
      const tags = rawTags
        .split(/[,，\s]+/)
        .map((s) => s.trim())
        .filter(Boolean);
      const tzVal =
        tzSelect && tzSelect.value !== "__custom__"
          ? tzSelect.value.trim()
          : (tzInput?.value || "").trim();
      try {
        if (modal && modal.kind === "account" && modal.editingId) {
          snapshot = await api.updateAccount({
            accountId: modal.editingId,
            alias,
            email: emailEl ? emailEl.value.trim() : undefined,
            note,
            tags,
            timezone: tzVal || null,
          });
        } else {
          snapshot = await api.createAccount({
            alias: alias || undefined,
            note: note || undefined,
            tags,
            timezone: tzVal || undefined,
          });
        }
        await openModal(null);
      } catch (err) {
        showToast(String(err), true);
      }
    });
  }

  if (modal?.kind === "pin_setup") {
    document.getElementById("btn-submit-pin")?.addEventListener("click", async () => {
      const p1 = ((document.getElementById("m-pin-1") as HTMLInputElement | null)?.value || "").trim();
      const p2 = ((document.getElementById("m-pin-2") as HTMLInputElement | null)?.value || "").trim();
      if (!/^\d{4,8}$/.test(p1)) {
        modal = { kind: "pin_setup", error: bi("PIN 码需为 4–8 位数字", "PIN must be 4–8 digits") };
        render();
        return;
      }
      if (p1 !== p2) {
        modal = { kind: "pin_setup", error: bi("两次输入的 PIN 码不一致", "PINs do not match") };
        render();
        return;
      }
      privacyPin = p1;
      try {
        localStorage.setItem(PIN_STORAGE_KEY, p1);
      } catch {}
      await openModal(null);
      showToast(bi("已启用应用隐私 PIN 锁", "Privacy PIN lock enabled"));
    });
  }

  if (modal?.kind === "auto_approve_confirm") {
    document.getElementById("btn-confirm-auto-approve")?.addEventListener("click", async () => {
      try {
        const res = await autoApproveController.confirmEnable();
        await openModal(null);
        if (res.state.enabled) {
          showToast(
            bi("已开启自动审批（高危操作仍严格拦截）", "Auto-approve enabled (high-risk actions remain blocked)")
          );
        }
      } catch (err) {
        autoApproveController.cancelEnable();
        await openModal(null);
        showToast(String(err), true);
      }
    });
  }
}

function setupNativeWindowInteractions(): void {
  document.addEventListener("mousedown", (e) => {
    const target = e.target as HTMLElement | null;
    if (!target || e.button !== 0) return;
    if (target.closest("[data-no-drag='1'], button, input, select, textarea, a")) return;
    if (target.closest("[data-window-drag='1']")) {
      void api.startWindowDrag();
    }
  });
  document.addEventListener("dblclick", (e) => {
    const target = e.target as HTMLElement | null;
    if (!target) return;
    if (target.closest("[data-no-drag='1'], button, input, select, textarea, a")) return;
    if (target.closest("[data-window-drag='1']")) {
      void api.toggleWindowZoom();
    }
  });

  window.addEventListener("keydown", async (e) => {
    if (appLocked) return;
    if (e.key === "Escape" && modal) {
      e.preventDefault();
      await openModal(null);
      return;
    }
    const mod = isWinPlatform() ? e.ctrlKey : e.metaKey;
    if (!mod || !snapshot) return;
    const k = e.key.toLowerCase();
    if (k === "\\" && e.shiftKey && !modal) {
      e.preventDefault();
      if (isSplitViewActive()) await closeSplitView();
      else await openSplitView();
      return;
    }
    if (k === "\\" && !e.shiftKey && !modal) {
      e.preventDefault();
      await toggleSidebar();
      return;
    }
    if (k === "m" && !e.shiftKey && !modal) {
      e.preventDefault();
      const res = await api.setMiniMode(!miniMode);
      miniMode = Boolean(res.mini);
      render();
      scheduleStageLayoutReport();
      return;
    }
    if ((k === "=" || k === "+") && !modal && activeSection() === "accounts") {
      e.preventDefault();
      const res = await api.setActiveMuseZoom(0.1);
      showToast(`缩放 ${res.zoomPercent}%`);
      return;
    }
    if (k === "-" && !modal && activeSection() === "accounts") {
      e.preventDefault();
      const res = await api.setActiveMuseZoom(-0.1);
      showToast(`缩放 ${res.zoomPercent}%`);
      return;
    }
    if (k === "0" && e.shiftKey && !modal && activeSection() === "accounts") {
      e.preventDefault();
      const res = await api.setActiveMuseZoom(0);
      showToast(`缩放已重置 (${res.zoomPercent}%)`);
      return;
    }
    if ((k === "[" || k === "]") && !modal && snapshot.accounts.length > 1) {
      e.preventDefault();
      const curIdx = snapshot.accounts.findIndex((a) => a.id === snapshot!.activeAccountId);
      const step = k === "]" ? 1 : -1;
      const nextIdx = (curIdx + step + snapshot.accounts.length) % snapshot.accounts.length;
      snapshot = await api.selectAccount(snapshot.accounts[nextIdx].id);
      render();
      return;
    }
    if (/^[0-9]$/.test(e.key) && !e.shiftKey && !modal) {
      const digit = e.key === "0" ? 10 : Number(e.key);
      const targetIdx = e.altKey ? 9 + digit : digit - 1;
      const acc = snapshot.accounts[targetIdx];
      if (acc) {
        e.preventDefault();
        snapshot = await api.selectAccount(acc.id);
        render();
      }
    }
  });
}

function patchDownloadProgressInPlace(next: ManagerSnapshot): boolean {
  if (!snapshot) return false;
  const prevDls = snapshot.downloads || [];
  const nextDls = next.downloads || [];
  if (prevDls.length === 0 || prevDls.length !== nextDls.length) return false;
  if (!nextDls.some((d) => d.status === "downloading")) return false;
  const sameShape =
    snapshot.activeSection === next.activeSection &&
    snapshot.activeAccountId === next.activeAccountId &&
    snapshot.accounts.length === next.accounts.length &&
    snapshot.notice === next.notice &&
    prevDls.every((d, i) => d.id === nextDls[i].id && d.status === nextDls[i].status);
  if (!sameShape) return false;

  const active = nextDls.filter((d) => d.status === "downloading");
  const latest: DownloadItemRecord | undefined = active[0];
  if (latest) {
    const hasTot = (latest.totalBytes || 0) > 0;
    const pct = hasTot ? Math.min(100, Math.round((latest.receivedBytes / latest.totalBytes) * 100)) : 38;
    const subEl = document.getElementById("dl-pill-sub");
    const barEl = document.getElementById("dl-pill-bar-fill");
    if (subEl) {
      subEl.textContent = hasTot
        ? `${formatDownloadSize(latest.receivedBytes)} / ${formatDownloadSize(latest.totalBytes)} (${pct}%)`
        : `${formatDownloadSize(latest.receivedBytes)} · 下载中…`;
    }
    if (barEl) barEl.style.width = `${pct}%`;
  }
  if (modal?.kind === "downloads") {
    for (const d of nextDls) {
      const metaEl = document.querySelector<HTMLElement>(`[data-dl-item-meta="${d.id}"]`);
      const barEl = document.querySelector<HTMLElement>(`[data-dl-item-bar="${d.id}"]`);
      if (d.status === "downloading") {
        const hasTot = (d.totalBytes || 0) > 0;
        const pct = hasTot ? Math.min(100, Math.round((d.receivedBytes / d.totalBytes) * 100)) : 36;
        if (metaEl) {
          metaEl.textContent = hasTot
            ? `${formatDownloadSize(d.receivedBytes)} / ${formatDownloadSize(d.totalBytes)} (${pct}%)`
            : `${formatDownloadSize(d.receivedBytes)} · 下载中…`;
        }
        if (barEl) barEl.style.width = `${pct}%`;
      }
    }
  }
  return true;
}

function playPendingAuthChime(): void {
  try {
    const AudioCtx = window.AudioContext || (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!AudioCtx) return;
    const ctx = new AudioCtx();
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = "sine";
    osc.frequency.setValueAtTime(880, ctx.currentTime);
    osc.frequency.exponentialRampToValueAtTime(1174.66, ctx.currentTime + 0.14);
    gain.gain.setValueAtTime(0.08, ctx.currentTime);
    gain.gain.exponentialRampToValueAtTime(0.001, ctx.currentTime + 0.35);
    osc.connect(gain);
    gain.connect(ctx.destination);
    osc.start();
    osc.stop(ctx.currentTime + 0.36);
    setTimeout(() => {
      void ctx.close().catch(() => {});
    }, 500);
  } catch {
    // Ignore audio autoplay restrictions
  }
}

async function init(): Promise<void> {
  setupNativeWindowInteractions();
  window.addEventListener("resize", () => requestAnimationFrame(reportStageLayout));
  api.onSnapshot((next) => {
    const nextPendingIds = new Set(
      (next.accountBotStates || []).filter((b) => b.status === "needs_auth").map((b) => b.accountId)
    );
    let hasNewlyPending = false;
    for (const id of nextPendingIds) {
      if (!lastPendingAuthIds.has(id)) {
        hasNewlyPending = true;
        break;
      }
    }
    lastPendingAuthIds = nextPendingIds;
    if (hasNewlyPending) playPendingAuthChime();

    const prevActiveId = snapshot?.activeAccountId ?? null;
    if (splitSecondaryAccountId) {
      if (!next.accounts.some((a) => a.id === splitSecondaryAccountId)) {
        splitSecondaryAccountId = null;
      } else if (splitSecondaryAccountId === next.activeAccountId) {
        splitSecondaryAccountId = prevActiveId && prevActiveId !== next.activeAccountId ? prevActiveId : null;
      }
    }
    document.documentElement.dataset.platform = next.platform || "win32";
    if (patchDownloadProgressInPlace(next)) {
      snapshot = next;
      return;
    }
    snapshot = next;
    autoApproveController.syncFromSettings(next.settings.autoApprove);
    if (modal && modal.kind !== "downloads") {
      return;
    }
    render();
  });

  snapshot = await api.getSnapshot();
  autoApproveController.syncFromSettings(snapshot.settings.autoApprove);
  document.documentElement.dataset.platform = snapshot.platform || "win32";
  render();
}

void init();
