import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import {
  createAutoApproveController,
  DEFAULT_AUTO_APPROVE,
  normalizeAutoApproveSetting,
} from "../renderer/auto-approve-guard";
import { t } from "../renderer/i18n";

const ROOT = path.resolve(__dirname, "..", "..");

function readRel(rel: string): string {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

test("hardened Windows backend removes all high-risk modules and listener/HTTP crates", () => {
  const removed = [
    "crypto_backup.rs",
    "group_engine.rs",
    "group_thread.rs",
    "local_bridge.rs",
    "mcp_gateway.rs",
    "muse_code.rs",
    "muse_code_proxy.rs",
    "proxy_relay.rs",
    "relay.rs",
    "relay_vault.rs",
  ];
  for (const file of removed) {
    assert.equal(
      fs.existsSync(path.join(ROOT, "windows/src-tauri/src", file)),
      false,
      `expected ${file} to be removed`
    );
  }

  const cargo = readRel("windows/src-tauri/Cargo.toml");
  for (const bannedCrate of ["reqwest", "tokio-tungstenite", "local-ip-address", '"net"']) {
    assert.equal(cargo.includes(bannedCrate), false, `Cargo.toml must not include ${bannedCrate}`);
  }
});

test("hardened Windows backend enforces auto_approve=false default and offline updater", () => {
  const models = readRel("windows/src-tauri/src/models.rs");
  assert.match(models, /auto_approve:\s*false/);
  assert.match(models, /auto_check_updates:\s*false/);

  const updater = readRel("windows/src-tauri/src/updater.rs");
  assert.equal(updater.includes("UPDATER_DISABLED: bool = true"), true);
  assert.equal(updater.includes("lucaisgrowing"), false);
  assert.equal(updater.includes("api.github.com"), false);

  const scripts = readRel("windows/src-tauri/src/muse_scripts.rs");
  assert.equal(scripts.includes("window.__museAutoApprove = false"), true);
});

test("hardened renderer frontend removes dead files and exposes zero removed UI/i18n surfaces", () => {
  assert.equal(
    fs.existsSync(path.join(ROOT, "src/renderer/capability-sync.ts")),
    false,
    "expected dead capability-sync.ts to be removed"
  );

  const combined = [
    readRel("src/renderer/main.ts"),
    readRel("src/renderer/bridge.ts"),
    readRel("src/renderer/i18n.ts"),
    readRel("src/renderer/i18n-dom.ts"),
    readRel("src/renderer/i18n-dom-ko.ts"),
    readRel("src/renderer/icons.ts"),
  ].join("\n");

  for (const forbidden of [
    "copyAccountCookies",
    "exportEncryptedBackup",
    "importEncryptedBackup",
    "pushWebDav",
    "updateRelayConfig",
    "saveRelayVaultConfig",
    "getMcpGatewayStatus",
    "executeLocalBridgeTool",
    "continueConversationOnBestAccount",
    "sendGroupMessage",
    "checkForUpdates",
    "installUpdate",
    "lucaisgrowing",
    "museswitcher.org",
    "Muse Relay",
    "Muse Code",
    "WebDAV",
    "mcp_gateway",
    "proxy_relay",
    "crypto_backup",
    "群聊室",
    "手机互联",
    "加密备份",
    "检查更新",
  ]) {
    assert.equal(combined.includes(forbidden), false, `frontend must not reference ${forbidden}`);
  }
});

test("auto-approve guard defaults strictly to false", () => {
  assert.equal(DEFAULT_AUTO_APPROVE, false);
  assert.equal(normalizeAutoApproveSetting(undefined), false);
  assert.equal(normalizeAutoApproveSetting(false), false);
  assert.equal(normalizeAutoApproveSetting(true), true);

  const persistedCalls: boolean[] = [];
  const ctrl = createAutoApproveController({
    persist: async (val) => {
      persistedCalls.push(val);
      return val;
    },
  });
  assert.deepEqual(ctrl.getState(), { enabled: false, confirmModalOpen: false });
  assert.deepEqual(persistedCalls, []);
});

test("auto-approve enable opens second confirmation and cancelling keeps it OFF without persisting true", async () => {
  const persistedCalls: boolean[] = [];
  const ctrl = createAutoApproveController({
    persist: async (val) => {
      persistedCalls.push(val);
      return val;
    },
  });

  // User flips switch from OFF -> ON
  const req = await ctrl.requestToggle(true);
  assert.equal(req.needsConfirm, true);
  assert.equal(req.persisted, false);
  assert.deepEqual(req.state, { enabled: false, confirmModalOpen: true });
  assert.deepEqual(persistedCalls, []);

  // User clicks Cancel or closes modal
  const afterCancel = ctrl.cancelEnable();
  assert.deepEqual(afterCancel, { enabled: false, confirmModalOpen: false });
  assert.deepEqual(persistedCalls, []);

  // Even calling confirmEnable after cancel must be a no-op
  const staleConfirm = await ctrl.confirmEnable();
  assert.equal(staleConfirm.persisted, false);
  assert.deepEqual(staleConfirm.state, { enabled: false, confirmModalOpen: false });
  assert.deepEqual(persistedCalls, []);
});

test("auto-approve enable persists true ONLY after explicit confirmation, and disabling works immediately", async () => {
  const persistedCalls: boolean[] = [];
  const ctrl = createAutoApproveController({
    persist: async (val) => {
      persistedCalls.push(val);
      return val;
    },
  });

  const req = await ctrl.requestToggle(true);
  assert.equal(req.needsConfirm, true);
  assert.deepEqual(persistedCalls, []);

  const confirmed = await ctrl.confirmEnable();
  assert.equal(confirmed.persisted, true);
  assert.deepEqual(confirmed.state, { enabled: true, confirmModalOpen: false });
  assert.deepEqual(persistedCalls, [true]);

  // Turning OFF from ON persists false immediately without needing confirmation
  const disableReq = await ctrl.requestToggle(false);
  assert.equal(disableReq.needsConfirm, false);
  assert.equal(disableReq.persisted, true);
  assert.deepEqual(disableReq.state, { enabled: false, confirmModalOpen: false });
  assert.deepEqual(persistedCalls, [true, false]);
});

test("auto-approve confirmation failure keeps switch OFF", async () => {
  const ctrl = createAutoApproveController({
    persist: async () => {
      throw new Error("disk error");
    },
  });

  await ctrl.requestToggle(true);
  await assert.rejects(() => ctrl.confirmEnable(), /disk error/);
  assert.deepEqual(ctrl.getState(), { enabled: false, confirmModalOpen: false });
});

test("auto-approve confirmation dialog copy clearly states auto-click behavior and risk warning", () => {
  const zhBody = t("autoApproveConfirmBody", "zh-CN");
  const zhRisk = t("autoApproveConfirmRisk", "zh-CN");
  assert.equal(zhBody.includes("开启后会代替本人自动点击批准（工具权限）"), true);
  assert.equal(zhRisk.includes("风险提示"), true);

  const enBody = t("autoApproveConfirmBody", "en-US");
  const enRisk = t("autoApproveConfirmRisk", "en-US");
  assert.match(enBody, /automatically click Approve \(tool permissions\)/i);
  assert.match(enRisk, /Risk Warning/i);
});
