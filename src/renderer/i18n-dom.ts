/**
 * Non-Chinese UI localization pass for hardened Muse Switcher desktop shell.
 * English and Korean passes translate retained UI copy while leaving
 * user-authored names, emails, and chat contents untouched.
 */

import type { ResolvedLang } from "../shared/types";
import {
  EXACT_PHRASES_KO,
  REGEX_RULES_KO,
  localizeEmbeddedUnitsKo,
} from "./i18n-dom-ko";

const EXACT_PHRASES: Record<string, string> = {
  // Topbar & navigation
  "偏好设置": "Preferences",
  "切换深浅色主题": "Toggle Light / Dark Theme",
  "后退": "Back",
  "前进": "Forward",
  "新建对话 / 回到 Muse 首页": "New Chat / Muse Home",
  "复制当前页面链接": "Copy Current URL",
  "刷新当前页面": "Reload Current Page",
  "同步当前账号额度": "Sync Account Quota",
  "切换到剩余额度最充裕的账号": "Switch to Account with Most Quota",
  "最充裕号": "Best Quota",
  "额度将满 · 切充裕号": "Quota Low · Switch",
  "额度": "Quota",
  "刷新恢复": "Reload",

  // Split View
  "双号分屏对照": "Split View",
  "至少需要 2 个账号才能开启分屏对照": "Need at least 2 accounts for Split View",
  "左屏": "Left",
  "右屏": "Right",
  "拖动调整左右比例 · 双击复位 50/50": "Drag to resize · Double-click to reset",
  "切换右侧分屏账号": "Switch right pane account",
  "互换左右账号": "Swap left and right",
  "退出分屏": "Exit Split View",

  // Sidebar & account cards
  "筛选账号 / 邮箱 / 标签…": "Filter accounts / email / tags…",
  "全部": "All",
  "可用": "Ready",
  "物理隔离": "Isolated",
  "配置": "Config",
  "账号备注 / 标签 / 时区": "Account notes / tags / timezone",
  "置顶账号": "Pin Account",
  "取消置顶": "Unpin Account",
  "已置顶": "Pinned",
  "打开 Meta 账户中心识别邮箱": "Open Meta Account Center",
  "清理容器并重新登录": "Clear Session & Re-login",
  "删除账号": "Delete Account",
  "工作中": "Working",
  "待授权": "Needs Approval",
  "在线": "Warm",
  "同步中": "Syncing",
  "待确认": "Pending",
  "秒切": "Instant",
  "已后台预热，点击即可秒切": "Warm in background — click for instant switch",
  "等待确认 / 批准 · 点击前往处理": "Awaiting approval · Click to open",
  "点击立即切换到该账号处理确认": "Click to open this account and review approval",
  "前往 →": "Open →",
  "关闭提示": "Dismiss",
  "刷新所有账号额度": "Refresh all account quotas",
  "免费版": "Free",
  "专业版": "Pro",
  "基础额度": "Plan",
  "额外的使用额度": "Extra Usage",
  "基础已满": "Base Full",
  "已登录": "Signed in",
  "未登录": "Signed out",
  "待登录": "Pending",
  "状态异常": "Error",
  "正在同步额度…": "Syncing quota…",
  "正在同步额度与状态…": "Syncing quota & status…",
  "同步额度中…": "Syncing quota…",
  "已登录 · 正在同步邮箱与额度…": "Signed in · Syncing email & quota…",
  "已登录（点邮箱图标识别）": "Signed in (click mail icon to detect email)",
  "点击切换": "Click to switch",
  "Muse Bot 工作中": "Muse Bot working",
  "等待授权确认": "Awaiting approval",
  "暂无 Muse 账号。": "No Muse accounts yet.",
  "点击右上角「添加账号」开始使用。": 'Click "Add Account" in the top-right to get started.',
  "未找到匹配的账号。": "No matching accounts found.",

  // Empty stage onboarding
  "在一个极简窗口里，": "In one minimal window,",
  "安全切换多个 Muse": "Safely Switch Multiple Muse Accounts",
  "每个 Meta Muse 账号拥有完全独立的 WebView2 本地数据目录，100% 物理隔离；无多余本地监听端口，无非必要的外部网络请求。":
    "Each Meta Muse account uses a fully isolated local WebView2 profile directory with zero extra local listening ports or unnecessary external network requests.",
  "添加 Muse 账号": "Add Muse Account",
  "独立 WebView2 物理隔离": "Isolated WebView2 Profiles",
  "每个账号独占独立本地数据目录与会话持久化，左侧切号右侧直接聊天，互不串号。":
    "Each account has its own isolated local data directory and persistent session so accounts never mix.",
  "自动状态 / 额度 / 头像同步": "Automatic Login, Quota & Avatar Sync",
  "自动识别登录态、实时同步订阅与额外额度（含重置时间）及头像展示。":
    "Automatically detects login status, syncs plan and extra quotas (with reset times), and shows account avatars.",
  "自动审批默认关闭": "Auto-Approve Off by Default",
  "工具权限自动审批保持独立可选开关且默认关闭，开启前需二次确认，高危操作严格拦截。":
    "Tool permission auto-approve stays an independent opt-in toggle that defaults to off, requires confirmation before enabling, and blocks high-risk actions.",
  "快捷键：": "Shortcuts:",
  "⌘1–9 切号": "⌘1–9 Switch",
  "⌘[ / ] 上下号": "⌘[ / ] Prev/Next",
  "⌘\\ 侧栏": "⌘\\ Sidebar",
  "Ctrl+1–9 切号": "Ctrl+1–9 Switch",
  "Ctrl+[ / ] 上下号": "Ctrl+[ / ] Prev/Next",
  "Ctrl+\\ 侧栏": "Ctrl+\\ Sidebar",

  // Settings (including retained Auto-Approve)
  "自动审批（独立可选开关）": "Auto-Approve (Optional)",
  "工具权限自动审批（默认关闭）": "Auto-Approve Tool Permissions (Off by Default)",
  "自动审批策略": "Auto-Approve Strategy",
  "优先「允许一次」（推荐）": "Prefer Allow Once (Recommended)",
  "优先「总是允许」": "Prefer Always Allow",
  "已开启自动审批（高危操作仍严格拦截）": "Auto-approve enabled (high-risk actions remain blocked)",
  "已关闭自动审批": "Auto-approve disabled",
  "会话与资源管理": "Sessions & Resources",
  "最大后台预热账号数": "Max Warm Background Accounts",
  "仅当前 1 个（最稳妥）": "Active only (1 · Lowest RAM)",
  "最多 2 个（推荐）": "Up to 2 (Recommended)",
  "最多 3 个（更流畅）": "Up to 3 (Faster Switch)",
  "最多 8 个（全预热）": "Up to 8 (Keep All Warm)",
  "后台账号静默休眠": "Pause Background Connections",
  "立即释放后台内存": "Free Background Memory",
  "释放内存": "Free Memory",
  "后台任务完成与授权提醒（系统桌面通知）": "Desktop Notifications",
  "测试通知": "Test",
  "关闭窗口时最小化到系统托盘": "Minimize to System Tray on Close",
  "下载保存目录": "Download Folder",
  "默认系统下载目录": "System Downloads folder",
  "选择目录": "Browse",
  "保存": "Save",
  "恢复默认": "Reset",
  "外观与本地隐私": "Appearance & Local Privacy",
  "随头像动态强调色（可选）": "Dynamic Avatar Accent (Optional)",
  "本地数据与安全声明": "Local Data & Security Profile",
  "数据目录：": "Data Dir:",
  "打开数据目录": "Open Folder",

  // Downloads modal & file actions
  "当前没有下载记录": "No downloads yet",
  "下载管理 · 保存至「下载」文件夹": "Downloads · Saved to Downloads folder",
  "清空已完成": "Clear Finished",
  "打开下载文件夹": "Open Downloads Folder",
  "点击管理下载文件": "Click to manage downloads",
  "点击查看下载列表": "Click to view downloads",
  "下载未完成": "Download incomplete",
  "下载出错": "Download error",
  "已取消": "Cancelled",
  "未知错误": "Unknown error",
  "在资源管理器中显示": "Reveal in Explorer",
  "在访达中显示": "Reveal in Finder",

  // Account & PIN modals
  "账号设置": "Account Settings",
  "新增 Muse 账号": "Add Muse Account",
  "账号名称 / 备注名（留空则登录后自动识别邮箱）": "Account Alias (leave blank to auto-detect email after sign-in)",
  "登录关联邮箱（修改后自动锁定，不会被页面内容覆盖）": "Login Email (locked once edited; won't be overwritten by page content)",
  "备注说明（选填）": "Notes (optional)",
  "分组标签（选填，多个标签用逗号分隔）": "Tags (optional, comma-separated)",
  "锁定时区（选填）": "Lock Time Zone (optional)",
  "自定义 IANA 时区…": "Custom IANA Time Zone…",
  "输入 IANA 时区，如 America/Los_Angeles": "Enter IANA time zone, e.g. America/Los_Angeles",
  "例如 Muse 主号 / work@gmail.com": "e.g. Primary Muse / work@gmail.com",
  "留空则从 Meta 账户中心自动识别": "Leave blank to auto-detect from Meta Account Center",
  "如：主力号 / 备用号": "e.g. Primary / backup",
  "例如：主力, 调研, 备用": "e.g. primary, research, backup",
  "保存修改": "Save Changes",
  "创建并打开": "Create & Open",
  "请输入 4–8 位数字 PIN 码": "Enter 4–8 digit PIN",
  "再次确认 PIN 码": "Confirm PIN",
  "保存 PIN": "Save PIN",
  "取消": "Cancel",
  "关闭": "Close",
  "确定": "Confirm",

  // Notices & toasts
  "已创建独立隔离 Muse 账号容器": "Created isolated Muse account container",
  "已保存账号配置": "Account settings saved",
  "已删除账号及其隔离数据目录": "Deleted account and its isolated data directory",
  "已清理该账号会话，请重新登录": "Cleared account session — please sign in again",
  "已复制当前 Muse 页面链接": "Copied current Muse page URL",
  "已切换到额度最充裕的账号": "Switched to the account with the most quota",
  "已打开 Meta 账户中心（将自动同步真实登录邮箱）": "Opened Meta Account Center (email will sync automatically)",
  "已同步当前账号额度、头像与状态": "Synced current account quota, avatar & status",
  "通知发送失败": "Failed to send notification",
  "已发送系统测试通知": "Test desktop notification sent",
  "已保存下载目录设置": "Download folder saved",
  "已恢复系统默认下载目录": "Reset to system Downloads folder",
  "已关闭隐私锁屏": "PIN lock disabled",
  "已启用应用隐私 PIN 锁": "Privacy PIN lock enabled",
  "PIN 码需为 4–8 位数字": "PIN must be 4–8 digits",
  "两次输入的 PIN 码不一致": "PINs do not match",
};

const REGEX_RULES: Array<[RegExp, string]> = [
  [/^当前\s*v([\d.]+)$/, "Current v$1"],
  [/^当前版本\s*v([\d.]+)(.*)$/, "Current v$1$2"],
  [/^(\d+)\s*个账号等待确认[：:]\s*(.+)$/, "$1 account(s) awaiting approval: $2"],
  [/^(\d+)\s*个账号等待确认\/批准$/, "$1 account(s) awaiting approval"],
  [/^「(.+)」等待确认\s*\/\s*批准$/, '"$1" awaiting approval'],
  [/^剩余\s*(\d+)\s*天$/, "$1d left"],
  [/^剩余\s*(\d+)\s*小时$/, "$1h left"],
  [/^(\d+)\s*天$/, "$1d"],
  [/^(\d+)\s*小时$/, "$1h"],
  [/^免费版\s*[·•]?\s*(\d+)%$/, "Free $1%"],
  [/^专业版\s*[·•]?\s*(\d+)%$/, "Pro $1%"],
  [/^基础版\s*[·•]?\s*(\d+)%$/, "Basic $1%"],
  [/^团队版\s*[·•]?\s*(\d+)%$/, "Team $1%"],
  [/^额外\s*(\d+)%$/, "Extra $1%"],
  [/^已使用\s*(\d+)%$/, "$1% used"],
  [/^已使用\s*(\d+)%\s*（剩余\s*([^）]+)）$/, "$1% used ($2 left)"],
  [/^周限额重置时间[：:]\s*(.+)$/, "Weekly reset: $1"],
  [/^基础已满\s*·\s*额外\s*(\d+)%$/, "Base full · Extra $1%"],
  [/^(\d+)\s*账号\s*·\s*(\d+)\s*已预热$/, "$1 accounts · $2 warm"],
  [/^(\d+)\s*账号$/, "$1 accounts"],
  [/^正在呈现「(.+)」的独立 Muse 会话容器…$/, 'Loading isolated Muse workspace for "$1"…'],
  [/^已释放\s*(\d+)\s*个后台容器内存$/, "Freed $1 background container(s)"],
  [/^已删除账号「(.+)」$/, 'Deleted account "$1"'],
  [/^已清理「(.+)」会话数据，请重新登录$/, 'Cleared session for "$1" — please sign in again'],
  [/^已切换至额度最充裕的「(.+)」$/, 'Switched to best-quota account "$1"'],
  [/^自动审批\s*(\d+)\s*次$/, "Auto-approved $1 time(s)"],
  [/^正在下载\s*(\d+)\s*个文件…$/, "Downloading $1 file(s)…"],
  [/^已下载\s*·\s*(.+)$/, "Downloaded · $1"],
  [/^下载失败\s*·\s*(.+)$/, "Download failed · $1"],
  [/^已取消\s*·\s*(.+)$/, "Cancelled · $1"],
  [/^已保存\s*·\s*(.+)$/, "Saved · $1"],
  [/^下载失败[：:]\s*(.+)$/, "Download failed: $1"],
  [/^缩放\s*(\d+)%$/, "Zoom $1%"],
  [/^缩放已重置\s*\((\d+)%\)$/, "Zoom reset ($1%)"],
];

const EN_MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

function localizeEmbeddedUnits(text: string): string {
  if (!/[\u4e00-\u9fff]/.test(text)) return text;
  let out = text;
  out = out.replace(/(\d{1,2})\s*月\s*(\d{1,2})\s*日/g, (_m, mo, day) => {
    const idx = Number(mo) - 1;
    const mon = idx >= 0 && idx < 12 ? EN_MONTHS[idx] : `${mo}/`;
    return mon.endsWith("/") ? `${mon}${day}` : `${mon} ${day}`;
  });
  out = out.replace(/([\d.]+)\s*亿\s*个?\s*词元/g, (_m, num) => {
    const b = Number(num) / 10;
    const fmt = Number.isFinite(b) ? (Number.isInteger(b) ? String(b) : b.toFixed(1).replace(/\.0$/, "")) : num;
    return `${fmt}B tokens`;
  });
  out = out.replace(/([\d.]+)\s*万\s*个?\s*词元/g, (_m, num) => {
    const n = Number(num);
    if (!Number.isFinite(n)) return `${num}0K tokens`;
    if (n >= 100) return `${(n / 100).toFixed(1).replace(/\.0$/, "")}M tokens`;
    return `${(n * 10).toFixed(0)}K tokens`;
  });
  out = out.replace(/([\d.,]+)\s*个?\s*词元/g, "$1 tokens");
  out = out.replace(/明天/g, "Tomorrow").replace(/今天/g, "Today");
  return out;
}

function translateZhWithTables(
  raw: string,
  exactTable: Record<string, string>,
  regexRules: Array<[RegExp, string, boolean?]>,
  localizeUnits: (text: string) => string,
  localizeRegexCaptures = true
): string {
  if (!raw || !/[\u4e00-\u9fff]/.test(raw)) return raw;
  const trimmed = raw.trim();
  if (!trimmed) return raw;

  const exact = exactTable[trimmed];
  if (exact) {
    return raw.replace(trimmed, () => exact);
  }
  for (const [pattern, replacement, translateUnits = localizeRegexCaptures] of regexRules) {
    if (pattern.test(trimmed)) {
      const translated = trimmed.replace(pattern, replacement);
      const replaced = translateUnits ? localizeUnits(translated) : translated;
      return raw.replace(trimmed, () => replaced);
    }
  }
  const unitPass = localizeUnits(trimmed);
  if (unitPass !== trimmed) {
    return raw.replace(trimmed, () => unitPass);
  }
  return raw;
}

export function translateZhToEn(raw: string): string {
  return translateZhWithTables(raw, EXACT_PHRASES, REGEX_RULES, localizeEmbeddedUnits);
}

export function translateZhToKo(raw: string): string {
  return translateZhWithTables(raw, EXACT_PHRASES_KO, REGEX_RULES_KO, localizeEmbeddedUnitsKo, false);
}

export function translateZhForLang(raw: string, lang: ResolvedLang): string {
  if (lang === "en-US") return translateZhToEn(raw);
  if (lang === "ko-KR") return translateZhToKo(raw);
  return raw;
}

const SKIP_TAGS = new Set(["SCRIPT", "STYLE", "TEXTAREA", "CODE", "PRE"]);

export function applyLocaleDomPass(root: HTMLElement, lang: ResolvedLang): void {
  if (lang === "zh-CN") return;
  const translate = lang === "ko-KR" ? translateZhToKo : translateZhToEn;

  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  let node: Node | null = walker.nextNode();
  while (node) {
    const parent = node.parentElement;
    if (parent && !SKIP_TAGS.has(parent.tagName) && !parent.closest('[data-no-i18n="1"]')) {
      const val = node.nodeValue;
      if (val && /[\u4e00-\u9fff]/.test(val)) {
        const next = translate(val);
        if (next !== val) node.nodeValue = next;
      }
    }
    node = walker.nextNode();
  }

  root.querySelectorAll<HTMLElement>("[placeholder], [title], [aria-label]").forEach((el) => {
    if (el.closest('[data-no-i18n="1"]')) return;
    for (const attr of ["placeholder", "title", "aria-label"]) {
      const value = el.getAttribute(attr);
      if (!value || !/[\u4e00-\u9fff]/.test(value)) continue;
      const next = translate(value);
      if (next !== value) el.setAttribute(attr, next);
    }
  });
}
