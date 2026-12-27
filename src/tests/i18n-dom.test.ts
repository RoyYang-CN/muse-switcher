import assert from "node:assert/strict";
import test from "node:test";
import { translateZhToEn, translateZhToKo } from "../renderer/i18n-dom";

test("translateZhToEn translates retained Settings, Sidebar, and dynamic quota strings", () => {
  assert.equal(translateZhToEn("偏好设置"), "Preferences");
  assert.equal(translateZhToEn("自动审批（独立可选开关）"), "Auto-Approve (Optional)");
  assert.equal(translateZhToEn("会话与资源管理"), "Sessions & Resources");
  assert.equal(translateZhToEn("释放内存"), "Free Memory");
  assert.equal(translateZhToEn("剩余 77 天"), "77d left");
  assert.equal(translateZhToEn("已使用 100%"), "100% used");
  assert.equal(translateZhToEn("3 账号 · 2 已预热"), "3 accounts · 2 warm");
  assert.equal(translateZhToEn("已释放 2 个后台容器内存"), "Freed 2 background container(s)");
  assert.equal(translateZhToEn("Jenny"), "Jenny");
  assert.equal(translateZhToEn("Muse Switcher"), "Muse Switcher");
});

test("translateZhToKo translates retained Settings, Sidebar, and dynamic quota strings", () => {
  assert.equal(translateZhToKo("偏好设置"), "환경설정");
  assert.equal(translateZhToKo("自动审批（独立可选开关）"), "자동 승인 (선택 옵션)");
  assert.equal(translateZhToKo("剩余 77 天"), "77일 남음");
  assert.equal(translateZhToKo("3 账号 · 2 已预热"), "3개 계정 · 2개 준비됨");
  assert.equal(translateZhToKo("前往 →"), "열기 →");
});

test("Korean preserves user values and translates dynamic desktop labels", () => {
  assert.equal(translateZhToKo("已删除账号「今天$&」"), "계정 「今天$&」 삭제됨");
  assert.equal(translateZhToKo("自动审批 3 次"), "자동 승인 3회");
  assert.equal(translateZhToKo("周限额重置时间：12月16日"), "주간 한도 초기화: 12월 16일");
  assert.equal(translateZhToKo("未登录"), "미로그인");
  assert.equal(translateZhToKo("正文不变"), "正文不变");
});

test("language selection honors explicit Korean and system locale, preserves other locales", async () => {
  const { loadLanguagePref, resolveLang, saveLanguagePref, t } = await import("../renderer/i18n");
  const originalNavigator = Object.getOwnPropertyDescriptor(globalThis, "navigator");
  const originalStorage = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
  let saved: string | null = null;
  try {
    Object.defineProperty(globalThis, "localStorage", {
      configurable: true,
      value: {
        getItem: () => saved,
        setItem: (_key: string, value: string) => {
          saved = value;
        },
      },
    });
    for (const [locale, expected] of [
      ["ko", "ko-KR"],
      ["ko-KR", "ko-KR"],
      ["zh-CN", "zh-CN"],
      ["en-US", "en-US"],
      ["fr-FR", "en-US"],
    ]) {
      Object.defineProperty(globalThis, "navigator", {
        configurable: true,
        value: { language: locale },
      });
      assert.equal(resolveLang("auto"), expected);
    }
    saveLanguagePref("ko-KR");
    assert.equal(loadLanguagePref(), "ko-KR");
    assert.equal(resolveLang(), "ko-KR");
    assert.equal(t("addAccount"), "계정 추가");
    saveLanguagePref("zh-CN");
    assert.equal(t("addAccount"), "添加账号");
    assert.match(t("autoApproveConfirmBody"), /开启后会代替本人自动点击批准（工具权限）/);
    saveLanguagePref("en-US");
    assert.equal(t("addAccount"), "Add Account");
  } finally {
    if (originalNavigator) Object.defineProperty(globalThis, "navigator", originalNavigator);
    else Reflect.deleteProperty(globalThis, "navigator");
    if (originalStorage) Object.defineProperty(globalThis, "localStorage", originalStorage);
    else Reflect.deleteProperty(globalThis, "localStorage");
  }
});

test("Korean quota and token units retain numeric precision and date semantics", () => {
  assert.equal(translateZhToKo("0.001 亿个词元"), "0.001억 토큰");
  assert.equal(translateZhToKo("120 万个词元"), "120만 토큰");
  assert.equal(translateZhToKo("3小时20分钟后重置"), "3시간 20분 후 초기화");
  assert.equal(translateZhToKo("已释放 4 个后台容器内存"), "백그라운드 컨테이너 4개 메모리 해제됨");
});

test("Korean exact phrase catalog contains localized values and returns them unchanged", async () => {
  const { EXACT_PHRASES_KO } = await import("../renderer/i18n-dom-ko");
  for (const [source, translation] of Object.entries(EXACT_PHRASES_KO)) {
    assert.ok(translation.length > 0, source);
    assert.doesNotMatch(translation, /[\u4e00-\u9fff]/, source);
    assert.equal(translateZhToKo(source), translation, source);
  }
});
