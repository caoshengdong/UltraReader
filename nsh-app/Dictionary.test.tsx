import { expect, open } from "nsh/test";
import { webAddress } from "./src/dictionary";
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

  // The dictionaries are there again the next time, and the selected text is what is looked up.
  const again = await open("./App.tsx", { width: 1200, height: 800, platform: "linux", locale: "zh-CN", storage: app.storage(), modules });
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
});
