import { expect, open } from "nsh/test";
import { headless, openFixture } from "./src/test-support";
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

headless("a word follows the number before it", async () => {
  const told = (code: string, text: string, ...values: (string | number)[]) => {
    languageChoice.set(code);
    return t(text, ...values);
  };
  expect([0, 1, 2, 21].map((days) => told("en", "{0} 天", days))).toEqual(["0 days", "1 day", "2 days", "21 days"]);
  expect([1, 3].map((books) => told("en", "{0} 本", books))).toEqual(["1 book", "3 books"]);
  expect([1, 3].map((books) => told("de", "{0} 本书里有“{1}”", books, "Zeit"))).toEqual(["„Zeit“ kommt in 1 Buch vor", "„Zeit“ kommt in 3 Büchern vor"]);
  // French counts nothing in the singular.
  expect([0, 1, 2].map((pages) => told("fr", "{0} 页", pages))).toEqual(["0 page", "1 page", "2 pages"]);
  expect(told("zh-Hans", "{0} 天", 1)).toBe("1 天");
  // No language shows how its forms are written.
  for (const { code } of LANGUAGES)
    for (const text of Object.keys(TABLES.en).filter((text) => text.includes("{0}")))
      for (const count of [0, 1, 2])
        if (/[{}|]/.test(told(code, text, count, "a", "b", "c")))
          throw new Error(`${code}: ${text} -> ${t(text, count, "a", "b", "c")}`);
  languageChoice.set("auto");
});

headless("the interface follows the system's language until another is chosen, and keeps the choice", async () => {
  const app = await open("./App.tsx", { width: 1200, height: 800, platform: "linux", locale: "en-US" });
  await app.waitFor("Choose a book or a document to start reading");
  expect(app.count("选择一本书或一份文档开始阅读")).toBe(0);
  await app.keyboard.press("mod+,");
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
  await app.keyboard.press("mod+,");
  await app.press("主题");
  await app.press("text:浅色");
  await app.waitUntil(() => app.storage().theme === "light");
  await app.press("主题");
  await app.press("text:Nord");
  await app.waitUntil(() => app.storage().theme === "nord");

  const again = await open("./App.tsx", { width: 1200, height: 800, platform: "linux", locale: "zh-CN", storage: app.storage() });
  await again.waitFor("选择一本书或一份文档开始阅读");
  await again.keyboard.press("mod+,");
  await again.waitFor("text:Nord");
});

headless("a command gets the key the reader presses for it, and keeps it", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  const change = async (command: string, key: string) => {
    await app.press(`更改快捷键：${command}`);
    await app.waitFor("按下新的键，退格为不设");
    await app.keyboard.press(key);
    await app.waitUntil(() => app.count("按下新的键，退格为不设") === 0);
  };
  await app.keyboard.press("f1");
  await app.waitFor("点一个快捷键，再按下想用的键。");
  await change("下一页（或 PageDown）", "j");
  // Its new key was another command's: they change places.
  await change("用键盘打开链接", "h");
  await app.waitFor("两个快捷键已对换");
  await change("书架", "backspace");
  // Escape changes nothing and leaves the list open.
  await app.press("更改快捷键：查词");
  await app.keyboard.press("escape");
  await app.waitUntil(() => app.count("按下新的键，退格为不设") === 0);
  expect(app.count("点一个快捷键，再按下想用的键。")).toBe(1);
  // A key that has no line of its own here stays what it is.
  await change("查词", "pagedown");
  await app.waitFor("这个键已经有固定的用处");
  expect(JSON.parse(app.storage().keys)).toEqual({ right: "j", l: "h", h: "l", "mod+b": "" });
  await app.press("关闭设置");
  await app.keyboard.press("j");
  await app.waitFor("第 2 页，共 6 页");
  await app.keyboard.press("right");
  await app.wait(200);
  expect(app.count("第 2 页，共 6 页")).toBe(1);
  await app.keyboard.press("pagedown");
  await app.waitFor("第 3 页，共 6 页");
  await app.keyboard.press("f1");
  await app.press("全部复原");
  await app.press("关闭设置");
  await app.keyboard.press("right");
  await app.waitFor("第 4 页，共 6 页");
  expect(app.storage().keys).toBe("{}");
});

headless("keys are kept from one start to the next, but none that would leave a command without one", async () => {
  const start = (keys: object) => openFixture("book.pdf", { storage: { keys: JSON.stringify(keys) } });
  const app = await start({ right: "j", nonsense: "k" });
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("j");
  await app.waitFor("第 2 页，共 6 页");
  const other = await start({ right: "l" });
  await other.waitFor("第 1 页，共 6 页");
  await other.keyboard.press("right");
  await other.waitFor("第 2 页，共 6 页");
});
