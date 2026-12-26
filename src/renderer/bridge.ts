import type { AppSettings, ManagerSnapshot } from "../shared/types";

export type HardenedSection = "accounts" | "settings";

export interface MuseDesktopApi {
  getSnapshot: () => Promise<ManagerSnapshot>;
  onSnapshot: (cb: (snap: ManagerSnapshot) => void) => () => void;
  setSection: (section: HardenedSection) => Promise<ManagerSnapshot>;
  setModalOpen: (open: boolean) => Promise<void>;
  setSidebarCollapsed: (collapsed: boolean) => Promise<void>;
  reportStageLayout: (layout: {
    sidebarWidth: number | null;
    stageTop: number | null;
    topBarHeight: number | null;
    viewportWidth: number;
    viewportHeight: number;
  }) => Promise<void>;
  startWindowDrag: () => Promise<void>;
  toggleWindowZoom: () => Promise<void>;
  setMiniMode: (enabled: boolean) => Promise<{ mini: boolean }>;
  setSplitView: (
    secondaryAccountId: string | null,
    ratio?: number
  ) => Promise<{ secondaryAccountId: string | null; ratio: number }>;
  setActiveMuseZoom: (deltaOrZero: number) => Promise<{ zoomPercent: number }>;
  freeBackgroundMemory: () => Promise<{ freed: number; warmCount: number }>;
  sendTestNotification: () => Promise<{ ok: boolean; error?: string }>;

  createAccount: (payload: {
    alias?: string;
    note?: string;
    timezone?: string;
    tags?: string[];
    pinned?: boolean;
  }) => Promise<ManagerSnapshot>;
  selectAccount: (accountId: string) => Promise<ManagerSnapshot>;
  updateAccount: (payload: {
    accountId: string;
    alias?: string;
    email?: string | null;
    note?: string;
    timezone?: string | null;
    tags?: string[];
    pinned?: boolean;
  }) => Promise<ManagerSnapshot>;
  togglePinAccount: (accountId: string) => Promise<ManagerSnapshot>;
  deleteAccount: (accountId: string) => Promise<ManagerSnapshot>;
  reorderAccounts: (orderedIds: string[]) => Promise<ManagerSnapshot>;
  clearAccountSession: (accountId: string) => Promise<ManagerSnapshot>;
  refreshAccountQuota: (accountId?: string) => Promise<ManagerSnapshot>;
  reloadActiveMuse: () => Promise<void>;
  navigateActiveMuse: (action: "back" | "forward" | "home") => Promise<void>;
  copyActiveMuseUrl: (writeClipboard?: boolean) => Promise<{ url: string }>;
  switchToBestQuotaAccount: () => Promise<ManagerSnapshot>;
  openMetaAccountCenter: (accountId: string) => Promise<ManagerSnapshot>;
  revealDownload: (path?: string) => Promise<boolean>;
  cancelDownload: (id: string) => Promise<ManagerSnapshot>;
  clearFinishedDownloads: () => Promise<ManagerSnapshot>;
  updateSettings: (patch: Partial<AppSettings>) => Promise<ManagerSnapshot>;
  pickDownloadDir: () => Promise<string | null>;
  openDataDir: () => Promise<boolean>;
}

declare global {
  interface Window {
    webkit?: {
      messageHandlers?: {
        museBridge?: {
          postMessage: (msg: { method: string; args: unknown[] }) => Promise<unknown>;
        };
      };
    };
    __TAURI_INTERNALS__?: {
      invoke: <T = unknown>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
    };
    __museOnSnapshot?: (snap: ManagerSnapshot) => void;
  }
}

const listeners = new Set<(snap: ManagerSnapshot) => void>();
window.__museOnSnapshot = (snap: ManagerSnapshot) => {
  for (const cb of listeners) cb(snap);
};

async function invoke<T>(method: string, ...args: unknown[]): Promise<T> {
  const macHandler = window.webkit?.messageHandlers?.museBridge;
  if (macHandler) {
    return (await macHandler.postMessage({ method, args })) as T;
  }
  const tauriInvoke = window.__TAURI_INTERNALS__?.invoke;
  if (tauriInvoke) {
    return await tauriInvoke<T>("muse_dispatch", { method, args });
  }
  throw new Error("请在 Muse Switcher 桌面客户端中运行");
}

export function createNativeMuseApi(): MuseDesktopApi {
  return {
    getSnapshot: () => invoke("getSnapshot"),
    onSnapshot: (cb) => {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
    setSection: (section) => invoke("setSection", section),
    setModalOpen: (open) => invoke("setModalOpen", open),
    setSidebarCollapsed: (collapsed) => invoke("setSidebarCollapsed", collapsed),
    reportStageLayout: (layout) => invoke("reportStageLayout", layout),
    startWindowDrag: () => invoke("startWindowDrag"),
    toggleWindowZoom: () => invoke("toggleWindowZoom"),
    setMiniMode: (enabled) => invoke("setMiniMode", Boolean(enabled)),
    setSplitView: (secondaryAccountId, ratio) =>
      invoke("setSplitView", secondaryAccountId ?? "", typeof ratio === "number" ? ratio : -1),
    setActiveMuseZoom: (deltaOrZero) => invoke("setActiveMuseZoom", Number(deltaOrZero)),
    freeBackgroundMemory: () => invoke("freeBackgroundMemory"),
    sendTestNotification: () => invoke("sendTestNotification"),

    createAccount: (payload) => invoke("createAccount", payload),
    selectAccount: (accountId) => invoke("selectAccount", accountId),
    updateAccount: (payload) => invoke("updateAccount", payload),
    togglePinAccount: (accountId) => invoke("togglePinAccount", accountId),
    deleteAccount: (accountId) => invoke("deleteAccount", accountId),
    reorderAccounts: (orderedIds) => invoke("reorderAccounts", orderedIds),
    clearAccountSession: (accountId) => invoke("clearAccountSession", accountId),
    refreshAccountQuota: (accountId) => invoke("refreshAccountQuota", accountId ?? ""),
    reloadActiveMuse: () => invoke("reloadActiveMuse"),
    navigateActiveMuse: (action) => invoke("navigateActiveMuse", action),
    copyActiveMuseUrl: (writeClipboard) =>
      writeClipboard === undefined
        ? invoke("copyActiveMuseUrl")
        : invoke("copyActiveMuseUrl", writeClipboard),
    switchToBestQuotaAccount: () => invoke("switchToBestQuotaAccount"),
    openMetaAccountCenter: (accountId) => invoke("openMetaAccountCenter", accountId),
    revealDownload: (path) => invoke("revealDownload", path ?? ""),
    cancelDownload: (id) => invoke("cancelDownload", id),
    clearFinishedDownloads: () => invoke("clearFinishedDownloads"),
    updateSettings: (patch) => invoke("updateSettings", patch),
    pickDownloadDir: () => invoke("pickDownloadDir"),
    openDataDir: () => invoke("openDataDir"),
  };
}
