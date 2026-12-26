import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";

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

test("hardened renderer frontend exposes zero removed UI or IPC entrypoints", () => {
  const mainTs = readRel("src/renderer/main.ts");
  const bridgeTs = readRel("src/renderer/bridge.ts");
  const combined = `${mainTs}\n${bridgeTs}`;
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
  ]) {
    assert.equal(combined.includes(forbidden), false, `frontend must not reference ${forbidden}`);
  }
});
