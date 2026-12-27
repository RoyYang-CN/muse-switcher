/**
 * Hardened Auto-Approve Toggle & Second-Confirmation Guard.
 *
 * Security invariants:
 * 1. Default state is strictly disabled (DEFAULT_AUTO_APPROVE === false).
 * 2. Enabling auto-approve (false -> true) MUST open a second-confirmation
 *    modal and MUST NOT persist `true` until the user explicitly confirms.
 * 3. Cancelling or dismissing the confirmation modal keeps auto-approve OFF
 *    both in UI state and persisted backend settings.
 * 4. Disabling auto-approve (true -> false) takes effect immediately.
 */

export const DEFAULT_AUTO_APPROVE = false;

export interface AutoApproveGuardState {
  readonly enabled: boolean;
  readonly confirmModalOpen: boolean;
}

export interface AutoApproveController {
  getState: () => AutoApproveGuardState;
  syncFromSettings: (persistedValue?: boolean) => AutoApproveGuardState;
  requestToggle: (nextChecked: boolean) => Promise<{
    state: AutoApproveGuardState;
    needsConfirm: boolean;
    persisted: boolean;
  }>;
  confirmEnable: () => Promise<{
    state: AutoApproveGuardState;
    persisted: boolean;
  }>;
  cancelEnable: () => AutoApproveGuardState;
}

export function normalizeAutoApproveSetting(value?: boolean): boolean {
  return value === true;
}

export function createAutoApproveController(options: {
  initialEnabled?: boolean;
  persist: (enabled: boolean) => Promise<boolean | void>;
}): AutoApproveController {
  let enabled = normalizeAutoApproveSetting(options.initialEnabled ?? DEFAULT_AUTO_APPROVE);
  let confirmModalOpen = false;

  const getState = (): AutoApproveGuardState => ({
    enabled,
    confirmModalOpen,
  });

  const syncFromSettings = (persistedValue?: boolean): AutoApproveGuardState => {
    enabled = normalizeAutoApproveSetting(persistedValue);
    if (enabled) {
      confirmModalOpen = false;
    }
    return getState();
  };

  const requestToggle = async (
    nextChecked: boolean
  ): Promise<{ state: AutoApproveGuardState; needsConfirm: boolean; persisted: boolean }> => {
    if (nextChecked) {
      if (enabled) {
        confirmModalOpen = false;
        return { state: getState(), needsConfirm: false, persisted: false };
      }
      // Transition false -> true MUST require explicit confirmation first.
      confirmModalOpen = true;
      return { state: getState(), needsConfirm: true, persisted: false };
    }

    // Turning OFF or keeping OFF cancels any pending confirmation modal.
    confirmModalOpen = false;
    if (!enabled) {
      return { state: getState(), needsConfirm: false, persisted: false };
    }
    const result = await options.persist(false);
    enabled = typeof result === "boolean" ? result : false;
    return { state: getState(), needsConfirm: false, persisted: true };
  };

  const confirmEnable = async (): Promise<{ state: AutoApproveGuardState; persisted: boolean }> => {
    if (!confirmModalOpen) {
      return { state: getState(), persisted: false };
    }
    confirmModalOpen = false;
    try {
      const result = await options.persist(true);
      enabled = typeof result === "boolean" ? result : true;
      return { state: getState(), persisted: true };
    } catch (err) {
      enabled = false;
      throw err;
    }
  };

  const cancelEnable = (): AutoApproveGuardState => {
    confirmModalOpen = false;
    // Keep current enabled state unchanged (always false when cancelling false -> true).
    return getState();
  };

  return {
    getState,
    syncFromSettings,
    requestToggle,
    confirmEnable,
    cancelEnable,
  };
}
