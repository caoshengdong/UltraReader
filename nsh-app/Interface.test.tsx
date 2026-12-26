import { expect, open } from "nsh/test";
import { headless } from "./src/test-support";
import { languageChoice, languageFor, LANGUAGES, t, tn } from "./src/i18n";
import { TABLES } from "./src/locales";
import { THEMES } from "./src/themes";

const placeholders = (text: string) => (text.match(/\{\d+\}/g) ?? []).sort().join();

headless("every language has every text, with the same places to fill in", async () => {
  const texts = Object.keys(TABLES.en);
  expect(texts.length).toBeGreaterThan(250);
  expect(LANGUAGES.length).toBeGreaterThanOrEqual(15);
  for (const { code } of LANGUAGES) {
    if (code === "zh-Hans")
      continue;
    const table = TABLES[code];
    expect(Object.keys(table).length).toBe(texts.length);
    for (const text of texts) {
      if (!table[text] || placeholders(table[text]) !== placeholders(text))
        throw new Error(`${code}: ${text} -> ${table[text]}`);
    }
  }
});

headless("the system's language is matched to one the interface speaks", async () => {
  expect(languageFor("zh-CN")).toBe("zh-Hans");
  expect(languageFor("zh-Hant-HK")).toBe("zh-Hant");
  expect(languageFor("zh-TW")).toBe("zh-Hant");
  expect(languageFor("pt-PT")).toBe("pt-BR");
  expect(languageFor("de-AT")).toBe("de");
  expect(languageFor("sv-SE")).toBe(undefined);
});

headless("text and native messages are told in the chosen language", async () => {
  languageChoice.set("en");
  expect(t("第 {0} 页，共 {1} 页", 2, 6)).toBe("Page 2 of 6");
  // A message of the native side, whole, and one with the cause of a failure after it.
  expect(tn("需要密码才能打开这个 PDF")).toBe("A password is needed to open this PDF");
  expect(tn("手部模型加载失败：no such file")).toBe("Could not load the hand model: no such file");
  expect(tn("something else")).toBe("something else");
  languageChoice.set("zh-Hans");
  expect(t("第 {0} 页，共 {1} 页", 2, 6)).toBe("第 2 页，共 6 页");
  expect(tn("手部模型加载失败：no such file")).toBe("手部模型加载失败：no such file");
  languageChoice.set("auto");
});

headless("the interface follows the system's language until another is chosen, and keeps the choice", async () => {
  const app = await open("./App.tsx", { width: 1200, height: 800, platform: "linux", locale: "en-US" });
  await app.waitFor("Choose a book or a document to start reading");
  expect(app.count("选择一本书或一份文档开始阅读")).toBe(0);
  await app.keyboard.press("mod+.");
  await app.press("Language");
  await app.press("text:日本語");
  await app.waitUntil(() => app.count("Choose a book or a document to start reading") === 0);
  expect(app.storage().language).toBe("ja");
  // The app under test is its own instance: the label is read from the table of the language just chosen.
  await app.press(TABLES.ja["语言"]);
  await app.press("text:简体中文");
  await app.waitFor("选择一本书或一份文档开始阅读");
  expect(app.storage().language).toBe("zh-Hans");

  const again = await open("./App.tsx", { width: 1200, height: 800, platform: "linux", locale: "en-US", storage: app.storage() });
  await again.waitFor("选择一本书或一份文档开始阅读");

  // The first of the system's languages that the interface speaks.
  const third = await open("./App.tsx", {
    width: 1200, height: 800, platform: "linux", localeSettings: { languages: ["sv-SE", "zh-Hant-TW", "en-US"] },
  });
  await third.waitUntil(() => third.count("Choose a book or a document to start reading") === 0 && third.count("选择一本书或一份文档开始阅读") === 0);
  languageChoice.set("auto");
});

headless("a theme is chosen and kept", async () => {
  expect(THEMES.filter((theme) => theme.mode === "light").length).toBeGreaterThanOrEqual(2);
  for (const theme of THEMES) {
    for (const color of [theme.background, theme.foreground, theme.accent, theme.border])
      expect(/^#[0-9a-f]{6}$/.test(color)).toBe(true);
  }
  const app = await open("./App.tsx", { width: 1200, height: 800, platform: "linux", locale: "zh-CN" });
  await app.waitFor("选择一本书或一份文档开始阅读");
  await app.keyboard.press("mod+.");
  await app.press("主题");
  await app.press("text:浅色");
  await app.waitUntil(() => app.storage().theme === "light");
  await app.press("主题");
  await app.press("text:Nord");
  await app.waitUntil(() => app.storage().theme === "nord");

  const again = await open("./App.tsx", { width: 1200, height: 800, platform: "linux", locale: "zh-CN", storage: app.storage() });
  await again.waitFor("选择一本书或一份文档开始阅读");
  await again.keyboard.press("mod+.");
  await again.waitFor("text:Nord");
});
