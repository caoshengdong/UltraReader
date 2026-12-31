import { t } from "./src/i18n";
import { expect, open } from "nsh/test";
import { webAddress, webMenu } from "./src/dictionary";
import { answered, dueWords, wordsAsTable } from "./src/words";
import { fixturePath, headless, picking } from "./src/test-support";

headless("a word is looked up in a dictionary on this computer", async () => {
  const modules = picking("two-pages.pdf", { "ultra-reader-native": { "Pdf.pickFolder": () => fixturePath("dictionary") } });
  const app = await open("./App.tsx", { width: 1200, height: 800, platform: "linux", locale: "zh-CN", modules });
  await app.press("选择文件");
  await app.waitFor("第 1 页，共 2 页");
  await app.keyboard.press("d");
  await app.waitFor("id:dictionary");
  await app.press("添加词典文件夹…");
  await app.type("要查的词", "Lanterns");
  await app.waitFor("text:Small Test Dictionary");
  await app.waitFor("text:lantern");
  expect(app.texts().some((text) => text.includes("a light in a case that can be carried"))).toBe(true);
  await app.submit("要查的词");
  await app.waitUntil(() => JSON.parse(app.storage().dictionaries ?? "{}").words?.[0]?.word === "Lanterns");
  await app.clear("要查的词");
  await app.press("再查 Lanterns");
  await app.waitFor("text:lantern");
  await app.clear("要查的词");
  await app.type("要查的词", "zebra");
  await app.waitFor("text:词典里没有这个词");
  await app.press("关闭词典");
  await app.waitUntil(() => app.count("id:dictionary") === 0);

  await app.waitUntil(() => (app.storage().library ?? "").includes("two-pages"));
  // The dictionaries are there again the next time, and the selected text is what is looked up.
  const again = await open("./App.tsx", { width: 1200, height: 800, platform: "linux", locale: "zh-CN", storage: app.storage(), modules });
  await again.waitFor("打开 two-pages.pdf");
  await again.press("打开 two-pages.pdf");
  await again.waitFor("第 1 页，共 2 页");
  await again.keyboard.press("mod+a");
  await again.press("查词");
  await again.waitFor("id:dictionary");
  await again.press("词典设置");
  expect(again.menu()?.length).toBe(2);
});

headless("a word is looked up in the web in its own language", async () => {
  expect(webAddress(0, "守灯人")).toBe(`https://zh.wikipedia.org/w/index.php?search=${encodeURIComponent("守灯人")}`);
  expect(webAddress(1, "a & b")).toBe("https://en.wiktionary.org/w/index.php?search=a%20%26%20b");
  // A passage is for translating; a letter is never cut in two.
  const labels = (text: string) => webMenu(text).map(({ label }) => label);
  expect(labels("lantern").length).toBe(6);
  expect(labels("word ".repeat(100))).toEqual([t("Google 翻译"), t("DeepL 翻译")]);
  expect(webAddress(0, "𝔸".repeat(250)).endsWith(encodeURIComponent("𝔸"))).toBe(true);
});

headless("a word comes back later the better it is known", async () => {
  const day = 24 * 60 * 60 * 1000;
  const word = { word: "lantern", book: "A Book", at: 0, sentence: "A\tlantern\nstood there." };
  expect(dueWords([word], day - 1)).toEqual([]);
  expect(dueWords([word], day)).toEqual([word]);
  const once = answered(word, true, day);
  const twice = answered(once, true, 2 * day);
  expect([once.due, twice.due]).toEqual([2 * day, 5 * day]);
  const forgotten = answered(twice, false, 5 * day);
  expect([forgotten.known, (forgotten.due ?? 0) < 5 * day + 3600_000]).toEqual([0, true]);
  expect(wordsAsTable([word])).toBe("lantern\tA lantern stood there.\tA Book\n");
});

headless("the words looked up are learned", async () => {
  const words = [{ word: "lantern", book: "A Book", at: 1, sentence: "The lantern was lit." }, { word: "zebra", book: "Another", at: 2 }];
  const app = await open("./App.tsx", {
    width: 1200, height: 800, platform: "linux", locale: "zh-CN",
    storage: { dictionaries: JSON.stringify({ folders: [fixturePath("dictionary")], words }) },
  });
  await app.keyboard.press("mod+k");
  await app.type("命令面板", "生词本");
  await app.keyboard.press("enter");
  await app.waitFor("text:The lantern was lit.");
  await app.press("学习 2 个");
  await app.waitFor("id:word-card");
  await app.press("看释义");
  await app.waitUntil(() => app.texts().some((text) => text.includes("a light in a case that can be carried")));
  await app.press("记得");
  await app.press("看释义");
  await app.waitFor("text:词典里没有这个词");
  // What is forgotten is asked for again before the end.
  await app.press("忘了");
  await app.press("看释义");
  await app.press("记得");
  await app.waitFor("text:这一轮学完了");
  await app.waitUntil(() => (JSON.parse(app.storage().dictionaries ?? "{}") as { words: { known?: number }[] }).words.every(({ known }) => known === 1));
  await app.press("移除 zebra");
  await app.waitUntil(() => app.count("再查 zebra") === 0);
});
