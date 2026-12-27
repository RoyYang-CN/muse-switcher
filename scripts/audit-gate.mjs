#!/usr/bin/env node
/**
 * Automated Pre-Commit / Pre-Release Security, Parity & UI Integrity Gate
 * Run via: npm run audit:gate
 */
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { execFileSync } from "node:child_process";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const errors = [];
const checks = [];

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function assert(cond, msg) {
  if (cond) {
    checks.push(`OK: ${msg}`);
  } else {
    errors.push(`FAIL: ${msg}`);
  }
}

// 1. Version parity across all 4 manifests (+ optional CI tag)
const pkg = JSON.parse(read("package.json"));
const pkgVer = String(pkg.version || "").trim();
const plist = read("macos/Info.plist");
const plistVer = (plist.match(/<key>CFBundleShortVersionString<\/key>\s*<string>([^<]+)<\/string>/) || [])[1]?.trim();
const cargoToml = read("windows/src-tauri/Cargo.toml");
const cargoVer = (cargoToml.match(/^version\s*=\s*"([^"]+)"/m) || [])[1]?.trim();
const tauriConf = JSON.parse(read("windows/src-tauri/tauri.conf.json"));
const tauriVer = String(tauriConf.version || "").trim();

assert(Boolean(pkgVer), `package.json version present (${pkgVer})`);
assert(plistVer === pkgVer, `macos/Info.plist version (${plistVer}) matches package.json (${pkgVer})`);
assert(cargoVer === pkgVer, `windows/src-tauri/Cargo.toml version (${cargoVer}) matches package.json (${pkgVer})`);
assert(tauriVer === pkgVer, `windows/src-tauri/tauri.conf.json version (${tauriVer}) matches package.json (${pkgVer})`);

if (process.env.GITHUB_REF_TYPE === "tag" && process.env.GITHUB_REF_NAME) {
  const tagVer = process.env.GITHUB_REF_NAME.replace(/^v/, "");
  assert(tagVer === pkgVer, `git tag (${tagVer}) matches package.json (${pkgVer})`);
}

// 2. CSS custom properties integrity (every var(--x) used in styles.css must be defined)
function checkCssVars(cssPath) {
  const css = read(cssPath);
  const defined = new Set();
  for (const m of css.matchAll(/(--[a-zA-Z0-9_-]+)\s*:/g)) {
    defined.add(m[1]);
  }
  const missing = new Set();
  for (const m of css.matchAll(/var\(\s*(--[a-zA-Z0-9_-]+)\s*[,)]/g)) {
    if (!defined.has(m[1])) missing.add(m[1]);
  }
  assert(
    missing.size === 0,
    `${cssPath}: zero undefined CSS variables${missing.size ? ` (missing: ${[...missing].join(", ")})` : ""}`
  );
}
checkCssVars("src/renderer/styles.css");
checkCssVars("src/mobile/styles.css");

// 3. Static CSS class coverage check for critical renderer & mobile classes
function checkCssClassesPresent(cssPath, requiredClasses) {
  const css = read(cssPath);
  const missing = requiredClasses.filter((cls) => !new RegExp(`\\.${cls}(?![a-zA-Z0-9_-])`).test(css));
  assert(
    missing.length === 0,
    `${cssPath}: critical classes present${missing.length ? ` (missing: ${missing.join(", ")})` : ""}`
  );
}
checkCssClassesPresent("src/renderer/styles.css", [
  "mc-intro-box",
  "mc-guide",
  "mc-status-grid",
  "mc-status-card",
  "mc-preset-grid",
  "usage-toolbar",
  "usage-range-seg",
  "floating-topbar-notice",
  "pulse-badge",
  "warm-ready",
  "pinned",
  "grp-tpl-grid",
  "grp-tpl-card",
  "gm-mermaid-card",
  "gm-code-wrap",
  "msg-quote-ref",
  "msg-att-thumb",
  "composer-quote-chip",
  "composer-att-strip",
  "rounds-picker",
  "share-preview-frame",
  "lightbox-img",
  "danger-btn",
]);
checkCssClassesPresent("src/mobile/styles.css", [
  "space-full-wrap",
  "space-mirror-busy",
  "space-mirror-busy-pill",
  "space-mirror-progress",
]);

// 4. Mobile PWA XSS & iframe bridge invariants
const mobileMain = read("src/mobile/main.ts");
assert(!mobileMain.includes('${transportStatus.hostOnline ? "电脑端在线" : transportStatus.error'), "src/mobile/main.ts: transportStatus.error escaped");
assert(mobileMain.includes("function safeImageDataUrl("), "src/mobile/main.ts: safeImageDataUrl validator present");
assert(mobileMain.includes("function sanitizeSpaceHtml("), "src/mobile/main.ts: sanitizeSpaceHtml sanitizer present");
assert(mobileMain.includes("ev.source !== liveFrame.contentWindow"), "src/mobile/main.ts: postMessage ev.source verified");
assert(mobileMain.includes("data.nonce !== spaceBridgeNonce"), "src/mobile/main.ts: postMessage per-render nonce verified");

// 5. Shared crypto PBKDF2 upper bound
const sharedCrypto = read("src/shared/crypto-sync.ts");
assert(sharedCrypto.includes("1_000_000") && sharedCrypto.includes("Number.isInteger"), "src/shared/crypto-sync.ts: PBKDF2 iterations bounded");

// 6. Relay worker syntax & protocol invariants
const workerJs = read("relay-worker/src/worker.js");
assert(workerJs.includes("version: 2") && workerJs.includes("authHeader: true"), "relay-worker: advertises v2 authHeader capability on /health");
assert(workerJs.includes('"Sec-WebSocket-Protocol": selectedProto'), "relay-worker: echoes Sec-WebSocket-Protocol on 101");
assert(workerJs.includes("MAX_CLIENTS_PER_ROOM"), "relay-worker: enforces client connection cap");
assert(workerJs.includes("message.byteLength"), "relay-worker: checks binary size before TextDecoder");
try {
  execFileSync(process.execPath, ["--check", path.join(ROOT, "relay-worker/src/worker.js")], { stdio: "pipe" });
  checks.push("OK: relay-worker/src/worker.js passes node --check");
} catch (err) {
  errors.push(`FAIL: relay-worker/src/worker.js syntax error: ${err.message}`);
}

// 7. macOS Swift security & reliability invariants
const macApp = read("macos/Sources/AppController.swift");
assert(macApp.includes("func isBundledUiUrl("), "macOS AppController: bundled ui/ origin check present");
assert(macApp.includes("decidePolicyFor navigationAction"), "macOS AppController: uiWebView navigation guard present");
assert(macApp.includes("isSafeExternalHttpUrl("), "macOS AppController: http/https scheme check on NSWorkspace.open");
assert(
  (macApp.match(/relayService\?\.stop\(\)/g) || []).length === 1,
  "macOS AppController: relayService?.stop() only called in applicationWillTerminate (not download handlers)"
);
assert(
  (macApp.match(/UUID\(uuidString:/g) || []).length === 1,
  "macOS AppController: all DataStore lookups go through deterministicDataStoreUUID"
);
const macExt = read("macos/Sources/ExternalTransport.swift");
assert(macExt.includes("getaddrinfo(") && macExt.includes("isForbiddenSockaddr("), "macOS ExternalTransport: webhook DNS + IP SSRF guard present");
const macProxy = read("macos/Sources/MuseCodeProxy.swift");
assert(macProxy.includes("addingReportingOverflow") && macProxy.includes("isAllowedLoopbackHost"), "macOS MuseCodeProxy: chunked overflow & DNS rebinding guards present");
const macRelay = read("macos/Sources/RelayService.swift");
assert(macRelay.includes("Bearer \\(hostToken)") && macRelay.includes("probeRelayWorkerSupportsHeaderAuth"), "macOS RelayService: prefers Bearer header auth with explicit v1 Worker version probe");
assert(macRelay.includes("seenE2eeReplayKeys") && macRelay.includes("maxRelayBodyBytes"), "macOS RelayService: E2EE replay guard & body cap present");
const macUpdater = read("macos/Sources/Updater.swift");
assert(macUpdater.includes("/lucaisgrowing/muse-switcher/releases/download/") && macUpdater.includes("--proto-redir"), "macOS Updater: repo path & curl https-only redirect guard present");

// 8. Hardened Windows Tauri 2 security & minimal-surface invariants
const removedWinModules = [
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
for (const modFile of removedWinModules) {
  assert(
    !fs.existsSync(path.join(ROOT, "windows/src-tauri/src", modFile)),
    `Windows src-tauri/src/${modFile} removed`
  );
}
assert(
  !cargoToml.includes("reqwest") &&
    !cargoToml.includes("tokio-tungstenite") &&
    !cargoToml.includes("local-ip-address") &&
    !cargoToml.includes('"net"'),
  "Windows Cargo.toml: zero outbound HTTP/WebSocket/TCP-listener crates"
);
assert(
  !JSON.stringify(tauriConf).includes("dist-mobile"),
  "Windows tauri.conf.json: zero mobile relay bundle resources"
);
const winLib = read("windows/src-tauri/src/lib.rs");
assert(!winLib.includes("block_on("), "Windows lib.rs: no main-thread block_on deadlock");
assert(!winLib.includes("tray_update"), "Windows lib.rs: no tray update check entry");
const winMgr = read("windows/src-tauri/src/manager.rs");
assert(
  winMgr.includes("fn is_safe_account_id(") && winMgr.includes("fn safe_profile_dir("),
  "Windows manager.rs: account profile path traversal guard present"
);
assert(
  winMgr.includes("fn is_safe_external_http_url("),
  "Windows manager.rs: openExternalUrl http/https scheme guard present"
);
assert(
  !winMgr.includes("export_cookies") &&
    !winMgr.includes("continueConversationOnBestAccount") &&
    !winMgr.includes("ProxyRelay") &&
    !winMgr.includes("TcpListener"),
  "Windows manager.rs: zero cookie export, cross-account continuation, or local listener ports"
);
const winModels = read("windows/src-tauri/src/models.rs");
assert(
  winModels.includes("auto_approve: false") && winModels.includes("auto_check_updates: false"),
  "Windows models.rs: auto_approve and auto_check_updates default strictly to false"
);
const winUpdater = read("windows/src-tauri/src/updater.rs");
assert(
  winUpdater.includes("pub const UPDATER_DISABLED: bool = true") &&
    !winUpdater.includes("lucaisgrowing") &&
    !winUpdater.includes("api.github.com"),
  "Windows updater.rs: hard-disabled with zero upstream GitHub API references"
);
const winScripts = read("windows/src-tauri/src/muse_scripts.rs");
assert(
  winScripts.includes("window.__museAutoApprove = false"),
  "Windows muse_scripts.rs: auto-approve defaults to false"
);

// 9. Hardened renderer frontend invariants (zero removed UI/IPC surfaces & dead files)
assert(
  !fs.existsSync(path.join(ROOT, "src/renderer/capability-sync.ts")),
  "Renderer frontend: dead file src/renderer/capability-sync.ts removed"
);
const rendererMain = read("src/renderer/main.ts");
const rendererBridge = read("src/renderer/bridge.ts");
const rendererI18n = read("src/renderer/i18n.ts");
const rendererI18nDom = read("src/renderer/i18n-dom.ts");
const rendererI18nDomKo = read("src/renderer/i18n-dom-ko.ts");
const rendererIcons = read("src/renderer/icons.ts");
const rendererAutoApproveGuard = read("src/renderer/auto-approve-guard.ts");

for (const forbidden of [
  "copyAccountCookies",
  "exportEncryptedBackup",
  "updateRelayConfig",
  "getMcpGatewayStatus",
  "continueConversationOnBestAccount",
  "sendGroupMessage",
  "checkForUpdates",
  "lucaisgrowing",
]) {
  assert(
    !rendererMain.includes(forbidden) && !rendererBridge.includes(forbidden),
    `Renderer frontend: zero references to removed surface '${forbidden}'`
  );
}

// 9b. Zero-residual high-risk keywords & removed feature copy across hardened Windows surface
// Legitimate retained Auto-Approve ("自动审批" / auto_approve / autoApprove) is explicitly exempted
// and positively verified to default to false with second confirmation on enable.
const AUTO_APPROVE_EXEMPT_TERMS = [
  "auto_approve",
  "autoApprove",
  "autoApprovePreferSingle",
  "自动审批",
  "Auto-Approve",
  "auto_approve_confirm",
];
assert(
  AUTO_APPROVE_EXEMPT_TERMS.every((term) =>
    `${winModels}\n${rendererMain}\n${rendererI18n}\n${rendererAutoApproveGuard}`.includes(term)
  ),
  "Hardened surface: explicitly exempts and retains legitimate auto-approve (自动审批) logic & copy"
);
assert(
  rendererAutoApproveGuard.includes("DEFAULT_AUTO_APPROVE = false") &&
    rendererMain.includes('kind: "auto_approve_confirm"') &&
    rendererMain.includes("btn-confirm-auto-approve") &&
    rendererI18n.includes("开启后会代替本人自动点击批准（工具权限）"),
  "Hardened frontend: auto-approve defaults to false and requires explicit enable confirmation modal"
);

const hardenedFrontendFiles = [
  "src/renderer/main.ts",
  "src/renderer/bridge.ts",
  "src/renderer/i18n.ts",
  "src/renderer/i18n-dom.ts",
  "src/renderer/i18n-dom-ko.ts",
  "src/renderer/icons.ts",
  "src/renderer/auto-approve-guard.ts",
  "src/renderer/index.html",
];
const hardenedFrontendZeroResidualRules = [
  { label: "relay", re: /\brelay\b|relay_vault|Muse Relay|手机互联|公网加密中继|中继地址/i },
  { label: "mcp_gateway / MCP", re: /mcp_gateway|\bmcp\b|McpGateway|本地\s*MCP|MuseLink|跨号能力同步/i },
  { label: "proxy_relay / proxy UI", re: /proxy_relay|ProxyRelay|\bproxyUrl\b|独立代理|自定义代理|系统代理|SOCKS5/i },
  { label: "crypto_backup", re: /crypto_backup|encryptedBackup|加密备份|\.musebackup/i },
  { label: "webdav", re: /\bwebdav\b|jianguoyun|坚果云/i },
  { label: "local_bridge", re: /local_bridge|localBridge|本机电脑桥接/i },
  { label: "muse_code", re: /muse_code|muse_code_proxy|Muse Code/i },
  { label: "group_chat", re: /group_engine|group_thread|sendGroupMessage|群聊室|新建群聊|多号群聊|多号协同群聊|指挥官派活/i },
  { label: "mobile_sync", re: /mobile_relay|mobileBaseUrl|手机端远程连接|扫码配对/i },
  { label: "updater_ui", re: /checkForUpdates|installUpdate|软件更新与自动升级|检查更新|立即自动更新|GitHub Releases/i },
  { label: "capability_sync", re: /capability-sync|capability_sync|capHubTitle|buildAuditCapabilitiesPrompt/i },
  { label: "cookie_export_import", re: /copyAccountCookies|复制\s*Cookie|导入\s*Cookie/i },
  { label: "pipeline_and_spaces", re: /多号生产线|Shared Spaces|空间接力/i },
];
for (const rel of hardenedFrontendFiles) {
  const content = read(rel);
  const hits = hardenedFrontendZeroResidualRules.filter((r) => r.re.test(content)).map((r) => r.label);
  assert(
    hits.length === 0,
    `Zero-residual high-risk scan (${rel}): clean${hits.length ? ` (matched: ${hits.join(", ")})` : ""}`
  );
}

const hardenedRustFiles = [
  "windows/src-tauri/src/lib.rs",
  "windows/src-tauri/src/main.rs",
  "windows/src-tauri/src/manager.rs",
  "windows/src-tauri/src/models.rs",
  "windows/src-tauri/src/muse_scripts.rs",
  "windows/src-tauri/src/updater.rs",
];
const hardenedRustZeroResidualRules = [
  { label: "relay", re: /\brelay\b|relay_vault|RelayService/i },
  { label: "mcp_gateway", re: /mcp_gateway|McpGateway/i },
  { label: "proxy_relay", re: /proxy_relay|ProxyRelay/i },
  { label: "crypto_backup", re: /crypto_backup|export_encrypted_backup|import_encrypted_backup/i },
  { label: "webdav", re: /\bwebdav\b/i },
  { label: "local_bridge", re: /local_bridge|LocalBridge/i },
  { label: "muse_code", re: /muse_code|MuseCode/i },
  { label: "group_engine", re: /group_engine|group_thread|GroupEngine/i },
];
for (const rel of hardenedRustFiles) {
  // Strip #[cfg(test)] blocks so legacy-store compatibility fixtures in unit tests are allowed
  const prodSource = read(rel).split("#[cfg(test)]")[0];
  const hits = hardenedRustZeroResidualRules.filter((r) => r.re.test(prodSource)).map((r) => r.label);
  assert(
    hits.length === 0,
    `Zero-residual high-risk scan (${rel}): clean${hits.length ? ` (matched: ${hits.join(", ")})` : ""}`
  );
}

const mermaidLite = read("src/renderer/mermaid-lite.ts").replace(/\/\*[\s\S]*?\*\//g, "").replace(/\/\/.*$/gm, "");
assert(!mermaidLite.includes("foreignObject"), "mermaid-lite.ts: zero <foreignObject> in code (Canvas PNG safe)");

// 10. Anti-false-logout invariants (never auto-hit /api/logout or invalidate on transient 403 / arbitrary /api/* 401)
assert(
  !macApp.includes("https://muse.ai/api/logout"),
  "macOS AppController: must never auto-navigate to /api/logout on heuristic staleSession"
);
const macScripts = read("macos/Sources/MuseScripts.swift");
assert(
  !macScripts.includes("markAuthInvalid('muse_sub_auth')") &&
    !macScripts.includes("markAuthInvalid('http_401')") &&
    macScripts.includes("authCheck.failCount >= 2") &&
    !winScripts.includes("markAuthInvalid('muse_sub_auth')") &&
    !winScripts.includes("markAuthInvalid('http_401')") &&
    winScripts.includes("authCheck.failCount >= 2"),
  "Both platforms: require >=2 core-auth 401 failures and never invalidate on quota action or arbitrary /api/* errors"
);

console.log(`[audit:gate] ${checks.length} passed, ${errors.length} failed.`);
if (errors.length > 0) {
  for (const e of errors) console.error("  " + e);
  process.exit(1);
}
