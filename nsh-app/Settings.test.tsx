import { expect, open } from "nsh/test";
import { LANGUAGES } from "./src/i18n";
import { headless, openFixture } from "./src/test-support";

const PAGES: [string, string][] = [
  ["通用", "启动时继续上次打开的文档"], ["阅读", "页面适配"], ["知识", "id:models"], ["语音", "id:voices"], ["书架", "添加词典文件夹…"],
  ["数据", "选择同步文件夹…"], ["手势", "手势设置…"], ["快捷键", "更改快捷键：打印"], ["高级", "使用 pdfium-rs（实验性）"],
];

/** A key store that tells which keys were asked for. */
function keyStore(keys: Record<string, string> = {}) {
  const asked: string[] = [];
  const modules = { "ultra-reader-native": {
    "Speech.key": (name: string) => {
      asked.push(name);
      return keys[name] ?? "";
    },
    "Speech.setKey": (name: string, key: string) => { keys[name] = key; },
    "Speech.voices": () => "[]", "Speech.keptSize": () => 0,
  } };
  return { keys, asked, modules };
}

headless("everything there is to set is in one window, with and without a document", async () => {
  for (const size of [{ width: 1200, height: 800 }, { width: 640, height: 480 }]) {
    const { modules } = keyStore();
    const empty = await open("./App.tsx", { ...size, platform: "linux", locale: "zh-CN", modules });
    await empty.waitFor("选择文件");
    const read = await openFixture("book.pdf", { ...size, modules });
    await read.waitFor("第 1 页，共 6 页");
    for (const app of [empty, read]) {
      await app.keyboard.press("mod+,");
      for (const [page, what] of PAGES) {
        await app.press(`id:settings >> ${page}`);
        await app.waitFor(what);
        const [card, whole] = [app.layout("id:settings"), app.layout("id:settings-page")];
        if (!card || !whole)
          throw new Error(`设置里没有“${page}”`);
        expect(card.x >= 0 && card.y >= 0 && card.x + card.width <= size.width && card.y + card.height <= size.height).toBe(true);
        expect(whole.height).toBeGreaterThan(200);
      }
      await app.keyboard.press("escape");
      expect(app.count("id:settings")).toBe(0);
    }
  }
});

headless("the keys of the model and of the voice are set in one place, and taken out again", async () => {
  const store = keyStore();
  const app = await openFixture("book.pdf", {
    modules: store.modules, network: { "https://api.anthropic.com/v1/models?limit=100": { body: JSON.stringify({ data: [{ id: "claude-opus-5-6" }] }) } },
  });
  await app.waitFor("第 1 页，共 6 页");
  await app.press("设置");
  // The system may ask its user before it gives a key: none is asked for where none is needed.
  expect(store.asked).toEqual([]);

  await app.press("id:settings-model");
  await app.waitFor("text:还没有连接模型。知识图谱要靠它来读书。");
  await app.type("密钥（API Key）", "sk-model");
  // What is typed is still there after a look at another page.
  await app.press("id:settings-voice");
  await app.press("id:settings-model");
  await app.press("使用这个模型");
  await app.waitFor("text:正在使用：Claude (Anthropic) · claude-opus-5-6");

  await app.press("id:settings-voice");
  await app.press("id:voices >> 声音来源");
  await app.press("text:MiniMax");
  await app.type("密钥（API Key）", "sk-voice");
  await app.press("使用这个声音");
  await app.waitFor("text:正在使用：MiniMax");
  expect(store.keys).toEqual({ "model-anthropic": "sk-model", minimax: "sk-voice" });
  // They stay in the key store.
  expect(JSON.stringify(app.storage())).not.toContain("sk-");

  await app.press("id:settings-model");
  await app.press("删除密钥");
  await app.waitFor("text:还没有连接模型。知识图谱要靠它来读书。");
  await app.press("id:settings-voice");
  await app.press("删除密钥");
  await app.waitUntil(() => app.count("text:正在使用：MiniMax") === 0);
  expect(store.keys).toEqual({ "model-anthropic": "", minimax: "" });
});

headless("the server for what is given is set there too, and is known where it is used", async () => {
  const app = await openFixture("book.pdf", { modules: keyStore().modules });
  await app.waitFor("第 1 页，共 6 页");
  await app.press("设置");
  await app.press("id:settings-model");
  await app.type("服务器地址", "https://commons.test/");
  await app.waitUntil(() => JSON.parse(app.storage().commons ?? "{}").address === "https://commons.test");
  expect(app.value("服务器地址")).toBe("https://commons.test/");
});

headless("the pages of the settings are listed in even lines in every language", async () => {
  for (const { code } of LANGUAGES) {
    const app = await open("./App.tsx", { width: 1200, height: 800, platform: "linux", storage: { language: code } });
    await app.waitFor("id:app");
    await app.keyboard.press("mod+,");
    const lines = ["general", "reading", "model", "voice", "library", "records", "gestures", "shortcuts", "advanced"].map((id) => {
      const box = app.layout(`id:settings-${id}`);
      if (!box)
        throw new Error(`${code}：设置里没有 ${id}`);
      return box;
    });
    expect(new Set(lines.map(({ height }) => height)).size).toBe(1);
    expect(new Set(lines.slice(1).map(({ y }, index) => y - lines[index].y)).size).toBe(1);
  }
});
