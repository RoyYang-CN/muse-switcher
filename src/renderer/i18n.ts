import type { LanguageMode, ResolvedLang } from "../shared/types";

export type { ResolvedLang };

const LANG_STORAGE_KEY = "muse_switcher_language_v1";

export function loadLanguagePref(): LanguageMode {
  try {
    const raw = localStorage.getItem(LANG_STORAGE_KEY);
    if (raw === "zh-CN" || raw === "en-US" || raw === "ko-KR" || raw === "auto") return raw;
  } catch {
    // ignore
  }
  return "auto";
}

export function saveLanguagePref(mode: LanguageMode): void {
  try {
    localStorage.setItem(LANG_STORAGE_KEY, mode);
  } catch {
    // ignore
  }
}

export function resolveLang(pref?: LanguageMode): ResolvedLang {
  const mode = pref ?? loadLanguagePref();
  if (mode === "zh-CN" || mode === "en-US" || mode === "ko-KR") return mode;
  const nav = (typeof navigator !== "undefined" ? navigator.language : "zh-CN") || "zh-CN";
  const lower = nav.toLowerCase();
  if (lower.startsWith("zh")) return "zh-CN";
  if (lower.startsWith("ko")) return "ko-KR";
  return "en-US";
}

export function isNonZhLang(pref?: LanguageMode): boolean {
  return resolveLang(pref) !== "zh-CN";
}

const DICT = {
  "zh-CN": {
    navAccounts: "工作台",
    addAccount: "添加账号",
    backWorkspace: "返回工作台",
    pendingApprovalCount: "待确认",
    miniModeTitle: "迷你伴侣小窗 (⌘M)",
    miniExpand: "恢复完整窗口",
    settingsLangTitle: "界面语言",
    settingsLangDesc: "默认跟随系统语言，支持中文、英文和韩文实时切换。",
    settingsLangAuto: "跟随系统",
    settingsThemeTitle: "界面主题",
    settingsThemeDesc: "跟随系统外观或手动固定浅色 / 深色主题。",
    settingsThemeAuto: "跟随系统",
    settingsThemeLight: "浅色模式",
    settingsThemeDark: "深色模式",
    settingsPinTitle: "应用隐私锁 (PIN)",
    settingsPinDesc: "设置 4–8 位数字密码，离开电脑时可一键锁屏保护多账号工作台。",
    settingsPinSet: "设置 PIN",
    settingsPinChange: "修改 PIN",
    settingsPinClear: "关闭锁屏",
    settingsPinLockNow: "立即锁屏",
    lockHeading: "Muse Switcher 已锁定",
    lockSub: "请输入隐私 PIN 码继续使用",
    lockPlaceholder: "输入 PIN 码…",
    lockUnlock: "解锁",
    lockWrong: "PIN 码不正确，请重试",
    autoApproveConfirmTitle: "确认开启工具权限自动审批",
    autoApproveConfirmBody:
      "开启后会代替本人自动点击批准（工具权限），Muse 在前台与后台预热容器中发起的工具授权请求将自动通过，无需逐次手动确认。",
    autoApproveConfirmRisk:
      "风险提示：内置规则仍会拦截明显的删除、登出、支付、改密及对外共享等高危操作，但页面文案变更或非预期工具调用仍存在误批准风险。请仅在充分信任当前任务时开启，用完可随时关闭。",
    autoApproveConfirmCancel: "取消（保持关闭）",
    autoApproveConfirmOk: "知晓风险，确认开启",
  },
  "en-US": {
    navAccounts: "Workspace",
    addAccount: "Add Account",
    backWorkspace: "Back to Workspace",
    pendingApprovalCount: "Pending",
    miniModeTitle: "Mini Companion Window (⌘M)",
    miniExpand: "Restore Full Window",
    settingsLangTitle: "Interface Language",
    settingsLangDesc: "Follows the system language by default; switch between Chinese, English, and Korean instantly.",
    settingsLangAuto: "Auto (System)",
    settingsThemeTitle: "Appearance Theme",
    settingsThemeDesc: "Follow system appearance or pin Light / Dark mode.",
    settingsThemeAuto: "Auto (System)",
    settingsThemeLight: "Light",
    settingsThemeDark: "Dark",
    settingsPinTitle: "Privacy PIN Lock",
    settingsPinDesc: "Set a 4–8 digit PIN to lock your multi-account workspace with one click.",
    settingsPinSet: "Set PIN",
    settingsPinChange: "Change PIN",
    settingsPinClear: "Disable Lock",
    settingsPinLockNow: "Lock Now",
    lockHeading: "Muse Switcher Locked",
    lockSub: "Enter your privacy PIN to continue",
    lockPlaceholder: "Enter PIN…",
    lockUnlock: "Unlock",
    lockWrong: "Incorrect PIN, please try again",
    autoApproveConfirmTitle: "Confirm Enabling Auto-Approve",
    autoApproveConfirmBody:
      "Once enabled, this will automatically click Approve (tool permissions) on your behalf for Muse tool authorization prompts across active and warm containers without manual confirmation.",
    autoApproveConfirmRisk:
      "Risk Warning: Built-in guards still block obvious destructive, sign-out, payment, password-change, and sharing keywords, but UI wording changes or unexpected tool calls may still risk unintended approval. Enable only when you trust the active task, and turn it off anytime.",
    autoApproveConfirmCancel: "Cancel (Keep Off)",
    autoApproveConfirmOk: "I Understand the Risk, Enable",
  },
  "ko-KR": {
    navAccounts: "워크스페이스",
    addAccount: "계정 추가",
    backWorkspace: "워크스페이스로 돌아가기",
    pendingApprovalCount: "대기",
    miniModeTitle: "미니 창 (⌘M)",
    miniExpand: "전체 창 복원",
    settingsLangTitle: "화면 언어",
    settingsLangDesc: "기본적으로 시스템 언어를 따르며 중국어, 영어, 한국어 간 즉시 전환할 수 있습니다.",
    settingsLangAuto: "시스템 따름",
    settingsThemeTitle: "테마",
    settingsThemeDesc: "시스템 설정을 따르거나 라이트 또는 다크 모드를 직접 지정합니다.",
    settingsThemeAuto: "시스템 따름",
    settingsThemeLight: "라이트",
    settingsThemeDark: "다크",
    settingsPinTitle: "개인정보 PIN 잠금",
    settingsPinDesc: "4~8자리 숫자 PIN을 설정하면 컴퓨터를 비울 때 워크스페이스를 한 번에 잠글 수 있습니다.",
    settingsPinSet: "PIN 설정",
    settingsPinChange: "PIN 변경",
    settingsPinClear: "PIN 잠금 끄기",
    settingsPinLockNow: "지금 잠금",
    lockHeading: "Muse Switcher가 잠겼습니다",
    lockSub: "개인정보 PIN을 입력하세요",
    lockPlaceholder: "PIN 입력…",
    lockUnlock: "잠금 해제",
    lockWrong: "PIN이 올바르지 않습니다. 다시 시도하세요.",
    autoApproveConfirmTitle: "도구 권한 자동 승인 활성화 확인",
    autoApproveConfirmBody:
      "활성화하면 사용자를 대신해 도구 권한 승인을 자동으로 클릭하며, 활성 및 백그라운드 Muse 컨테이너의 도구 권한 요청이 매번 수동 확인 없이 자동 승인됩니다.",
    autoApproveConfirmRisk:
      "위험 안내: 내장 규칙이 삭제, 로그아웃, 결제, 비밀번호 변경 및 외부 공유 등 명백한 고위험 작업을 차단하지만, 화면 문구 변경이나 예기치 않은 도구 호출로 의도치 않은 승인이 발생할 수 있습니다. 신뢰할 수 있는 작업에서만 켜고 필요 없을 때 꺼 두세요.",
    autoApproveConfirmCancel: "취소 (꺼짐 유지)",
    autoApproveConfirmOk: "위험을 이해했으며 활성화",
  },
} as const;

export type I18nKey = keyof (typeof DICT)["zh-CN"];

export function t(key: I18nKey, pref?: LanguageMode): string {
  const lang = resolveLang(pref);
  return DICT[lang][key] ?? DICT["en-US"][key] ?? DICT["zh-CN"][key];
}
