import { expect, open, test } from "nsh/test";
import type { OpenOptions } from "nsh/test";
import { books, chosen, firstFrom } from "./src/phone";
import { answerTo } from "./src/test-chronicle";
import { Knowledge, Pdf } from "ultra-reader-native";
import { columnAt, pulledPast } from "./src/phone-page";
import { lead } from "./src/phone-search";
import { fixturePath, headless } from "./src/test-support";

/** The phone's app with the books of `tests/data`, on a screen of that size. */
async function phone(options: OpenOptions = {}) {
  const app = await open("./src/test-phone.tsx", {
    width: 402, height: 874, platform: "ios", locale: "zh-CN", safeArea: { top: 62, bottom: 34, left: 0, right: 0 }, host: {},
    modules: { "ultra-reader-native": { "Pdf.ownFolder": () => fixturePath("").replace(/\/$/, "") } }, ...options,
  });
  await app.waitFor("书架");
  return app;
}
const toSettings = async (app: Awaited<ReturnType<typeof phone>>) => {
  await app.host.send("tab", 2);
  await app.waitFor("id:phone-settings");
};
const number = (app: Awaited<ReturnType<typeof phone>>) => app.texts().find((text) => /^\d+ \/ \d+$/.test(text)) ?? "";

headless("a phone shows its books and turns the pages of a PDF", async () => {
  const app = await phone();
  await app.waitFor("打开 two-pages.pdf");
  await app.press("打开 two-pages.pdf");
  await app.waitFor("id:phone-reader");
  expect(number(app)).toBe("1 / 2");
  // At the right side a tap turns on, at the left side back, and in the middle it shows the bars.
  await app.press("id:phone-page-number", { position: { x: 380, y: 5 } });
  await app.waitFor("2 / 2");
  await app.press("id:phone-page-number", { position: { x: 380, y: 5 } });
  expect(number(app)).toBe("2 / 2");
  await app.press("id:phone-page-number", { position: { x: 20, y: 5 } });
  await app.waitFor("1 / 2");
  // A swipe does the same; a short one lets the page go back to its place.
  await app.drag("id:phone-page-number", { x: -220, y: 0 });
  await app.waitFor("2 / 2");
  // As text it begins at the page that was read, not at the last one with its words.
  await app.press("id:phone-page-number", { position: { x: 200, y: 5 } });
  await app.waitFor("id:phone-text");
  await app.press("id:phone-text");
  await app.waitFor("id:phone-reader");
  await app.press("id:phone-page-number", { position: { x: 200, y: 5 } });
  await app.waitFor("id:phone-back");
  await app.press("id:phone-back");
  // It was read to its last page.
  await app.waitFor("读完");
});

headless("a phone sets a book for its screen and finds the place again", async () => {
  const app = await phone();
  await app.waitFor("打开 The Lantern Keeper & 守灯人");
  await app.press("打开 The Lantern Keeper & 守灯人");
  await app.waitFor("id:phone-reader");
  const pages = Number(number(app).split(" / ")[1]);
  for (let time = 0; time < 4; time += 1)
    await app.press("id:phone-page-number", { position: { x: 380, y: 5 } });
  await app.press("id:phone-page-number", { position: { x: 200, y: 5 } });
  await app.press("id:phone-type");
  for (let step = 0; step < 4; step += 1)
    await app.press("增大字号");
  expect(Number(number(app).split(" / ")[1])).toBeGreaterThan(pages);
  const place = number(app);
  expect(Number(place.split(" / ")[0])).toBeGreaterThan(1);
  // However often the layout changes and changes back, the page that was read is the one it comes back to.
  for (let time = 0; time < 3; time += 1) {
    await app.press("减小字号");
    await app.press("减小字号");
    await app.press("增大字号");
    await app.press("增大字号");
  }
  expect(number(app)).toBe(place);
});

headless("a phone marks text that a finger is held on, and keeps the note with it", async () => {
  const app = await phone();
  await app.waitFor("打开 The Lantern Keeper & 守灯人");
  await app.press("打开 The Lantern Keeper & 守灯人");
  await app.waitFor("id:phone-reader");
  // A finger rests on the text, then goes on from the word it is on. A page may have none at its middle.
  for (let pages = 0; pages < 7 && app.count("id:phone-mark-menu") === 0; pages += 1) {
    await app.press("id:phone-page-number", { position: { x: 380, y: 5 } });
    await app.drag("id:phone-pages", { x: 90, y: 30 }, { hold: 700 });
    await app.wait(100);
  }
  await app.waitFor("id:phone-mark-menu");
  expect(app.count("id:phone-chosen-start")).toBe(1);
  expect(app.count("id:phone-chosen-end")).toBe(1);
  await app.press("批注");
  await app.waitFor("id:phone-note-panel");
  await app.type("id:phone-note-panel", "A lamp");
  await app.press("完成 >> nth=0");
  await app.waitFor("id:phone-reader");
  expect(app.count("id:phone-chosen-start")).toBe(0);
  // The list of notes of the book has it.
  await app.press("id:phone-page-number", { position: { x: 200, y: 5 } });
  await app.press("目录");
  await app.press("笔记");
  await app.waitFor("A lamp");
  // Behind the sheet and on it there is a way to close it.
  await app.press("完成 >> nth=1");
  await app.waitFor("id:phone-back");
  await app.press("id:phone-back");
  await app.waitFor("id:phone-library");
});

headless("a phone finds words in a book and goes from one to the next", async () => {
  const app = await phone();
  await app.waitFor("打开 The Lantern Keeper & 守灯人");
  await app.press("打开 The Lantern Keeper & 守灯人");
  await app.waitFor("id:phone-reader");
  await app.press("id:phone-page-number", { position: { x: 200, y: 5 } });
  await app.press("id:phone-search");
  await app.type("id:phone-search-panel", "the");
  await app.waitUntil(() => /: [1-9]/.test(app.value("id:phone-search-count") ?? app.texts().find((text) => text.startsWith("结果")) ?? ""));
  const first = app.texts().find((text) => /^第 \d+ 页$/.test(text)) ?? "";
  await app.press(`${first} >> nth=0`);
  await app.waitFor("id:phone-search-bar");
  expect(app.texts().some((text) => /^1 \/ \d+$/.test(text))).toBe(true);
  await app.press("下一个结果");
  expect(app.texts().some((text) => /^2 \/ \d+$/.test(text))).toBe(true);
  await app.press("关闭搜索");
  expect(app.count("id:phone-search-bar")).toBe(0);
});

headless("a phone's shelf finds a book by its title", async () => {
  const app = await phone();
  await app.waitFor("打开 two-pages.pdf");
  await app.type("搜索书名、作者", "two-p");
  await app.waitUntil(() => app.count("打开 The Lantern Keeper & 守灯人") === 0);
  expect(app.count("打开 two-pages.pdf")).toBe(1);
  await app.type("搜索书名、作者", "zzz");
  await app.waitFor("没有结果");
  await app.press("关闭搜索");
  await app.waitFor("打开 The Lantern Keeper & 守灯人");
});

headless("a book put into the folder while the app is away is there when it comes back", async () => {
  let files = [{ path: fixturePath("two-pages.pdf"), name: "two-pages", changed: 1 }];
  const app = await phone({ modules: { "ultra-reader-native": { "Pdf.ownFolder": () => fixturePath("").replace(/\/$/, ""), "Pdf.scan": () => JSON.stringify(files) } } });
  await app.waitFor("打开 two-pages.pdf");
  files = [...files, { path: fixturePath("columns.pdf"), name: "columns", changed: 2 }];
  await app.setLifecycle("background");
  await app.setLifecycle("active");
  await app.waitFor("打开 columns.pdf");
});

/** A stand-in for the voices of the phone. After `left` sentences it stops, and the reading rests. */
function voice() {
  const state = { said: [] as { text: string; voice: string }[], shown: [] as string[], asked: [] as string[], left: 1 };
  return {
    state, last: () => state.said[state.said.length - 1]?.text ?? "", shown: () => state.shown[state.shown.length - 1] ?? "",
    modules: {
      "Pdf.ownFolder": () => fixturePath("").replace(/\/$/, ""),
      "Speech.voices": () => JSON.stringify([{ name: "Samantha", language: "en-US" }, { name: "Ava", language: "en-US" }, { name: "Tingting", language: "zh-CN" }]),
      "Speech.speak": (text: string, name: string) => {
        state.said.push({ text, voice: name });
        return --state.left > 0;
      },
      "Speech.stop": () => undefined,
      "Speech.keptSize": () => 0,
      "Speech.show": (what: string) => { state.shown.push(what); },
      "Speech.asked": () => state.asked.shift() ?? "",
    },
  };
}

headless("a phone reads a book aloud, and the lock screen has its say", async () => {
  const { state, last, shown, modules } = voice();
  const app = await phone({ modules: { "ultra-reader-native": modules } });
  await app.waitFor("打开 two-pages.pdf");
  await app.press("打开 two-pages.pdf");
  await app.waitFor("id:phone-reader");
  await app.press("id:phone-page-number", { position: { x: 200, y: 5 } });
  await app.waitFor("id:phone-listen");
  await app.press("id:phone-listen");
  await app.waitFor("继续朗读");
  await app.waitUntil(() => app.count("id:phone-said") > 0);
  // With its book closed there is nothing to go on with.
  await app.press("id:phone-pages", { position: { x: 200, y: 640 } });
  await app.waitFor("id:phone-back");
  await app.press("id:phone-back");
  await app.waitFor("id:phone-library");
  expect(shown()).toBe("");
  state.left = 1;
  await app.waitFor("打开 The Lantern Keeper & 守灯人");
  await app.press("打开 The Lantern Keeper & 守灯人");
  await app.waitFor("id:phone-reader");
  const start = number(app);
  await app.press("id:phone-pages", { position: { x: 200, y: 640 } });
  await app.press("id:phone-listen");
  await app.waitFor("继续朗读");
  expect(JSON.parse(shown())).toMatchObject({ title: "The Lantern Keeper & 守灯人", playing: false });
  expect(state.shown.some((what) => what.includes('"playing":true'))).toBe(true);
  // One sentence follows the other, and the pages follow them.
  for (let time = 0; time < 60 && number(app) === start; time += 1) {
    state.left = 2;
    await app.press("继续朗读");
    await app.waitUntil(() => state.left === 0 && app.count("继续朗读") === 1);
  }
  expect(number(app)).not.toBe(start);
  // What the lock screen and headphones ask for is done: `ask` is heard as soon as the reading goes on.
  const ask = async (what: string[], left: number) => {
    state.asked.push(...what);
    state.left = left;
    await app.press("继续朗读");
    await app.waitUntil(() => state.asked.length === 0 && app.count("继续朗读") === 1);
  };
  const saying = () => app.texts().slice(-1)[0];
  const here = saying();
  await ask(["next"], 1);
  await app.waitUntil(() => saying() !== here);
  await ask(["previous"], 1);
  await app.waitUntil(() => saying() === here);
  await ask(["pause"], 1);
  // The reader may look at another page meanwhile, and comes back when they want to.
  await app.press("id:phone-pages", { position: { x: 380, y: 640 } });
  await app.press("id:phone-pages", { position: { x: 380, y: 640 } });
  const away = number(app);
  await app.press("继续朗读");
  await app.waitFor("继续朗读");
  expect(number(app)).toBe(away);
  await app.press("id:phone-listen-return");
  expect(app.count("id:phone-listen-return")).toBe(0);
  expect(number(app)).not.toBe(away);
  // Set in another size, it goes on with the same sentence.
  const sentence = last();
  await app.press("id:phone-pages", { position: { x: 200, y: 640 } });
  await app.press("id:phone-type");
  await app.press("增大字号");
  await app.wait(300);
  await app.press("完成 >> nth=1");
  await app.press("id:phone-listen");
  await app.waitFor("id:phone-listen-panel");
  expect(app.texts().includes(sentence)).toBe(true);
  state.left = 1;
  await app.press("id:phone-listen-play");
  await app.waitUntil(() => state.left === 0);
  expect(last()).toBe(sentence);
  // Another voice is taken, and the player comes back.
  await app.press("id:phone-listen-voice");
  await app.waitFor("id:phone-voices");
  await app.press("Ava");
  await app.waitFor("id:phone-listen-panel");
  state.left = 1;
  await app.press("id:phone-listen-play");
  await app.waitUntil(() => state.said[state.said.length - 1].voice === "Ava");
  await app.press("完成 >> nth=1");
  await app.press("停止朗读");
  await app.waitUntil(() => app.count("id:phone-listen-bar") === 0 && app.count("id:phone-said") === 0);
  expect(shown()).toBe("");
});

headless("a phone keeps its place and notes in step with a computer", async () => {
  const files: Record<string, string> = {};
  let other = "[]";
  const app = await phone({ modules: { "ultra-reader-native": {
    "Pdf.ownFolder": () => fixturePath("").replace(/\/$/, ""),
    "Pdf.pickFolder": () => "bookmark:AAAA:My: Books",
    "Records.others": () => other,
    "Records.write": (folder: string, name: string, text: string) => { files[`${folder}|${name}`] = text; },
  } } });
  await app.waitFor("打开 two-pages.pdf");
  await toSettings(app);
  await app.press("id:phone-set-sync");
  await app.press("选择同步文件夹…");
  await app.waitFor("My: Books");
  await app.waitUntil(() => Object.keys(files).length === 1);
  await app.press("完成 >> nth=1");
  await app.host.send("tab", 0);
  await app.press("打开 two-pages.pdf");
  await app.waitFor("1 / 2");
  // The message about the start lies over the page for a moment.
  await app.waitUntil(() => app.count("已开始同步") === 0, { timeout: 5000 });
  await app.press("id:phone-page-number", { position: { x: 200, y: 5 } });
  await app.waitFor("id:phone-back");
  await app.press("id:phone-back");
  await app.waitFor("id:phone-library");
  const own = () => JSON.parse(Object.values(files)[0]) as { library: { id: string; title: string; page: number; path: string }[] };
  await app.waitUntil(() => own().library.some(({ title }) => title.includes("two-pages")));
  const [book] = own().library;
  expect(book.path).toBe("");
  // On the computer the reader went on to the last page and marked something.
  const later = Date.now() + 5000;
  const note = { id: "n1", document: book.id, page: 0, text: "marked there", note: "", color: "yellow", style: "mark", rects: [{ x: 0.1, y: 0.1, width: 0.3, height: 0.02 }], createdAt: later };
  other = JSON.stringify([JSON.stringify({
    format: "ultrareader-sync", version: 1, device: "0123456789abcdef", made: later, items: { [`h:${book.id}:n1`]: note, "w:lamp": { word: "lamp", book: "", at: later } },
    times: { [`h:${book.id}:n1`]: later, "w:lamp": later }, gone: {}, library: [{ ...book, page: 2, readAt: later, placeAt: later }], stats: {},
  })]);
  await toSettings(app);
  await app.press("id:phone-set-sync");
  await app.press("立即同步");
  await app.waitUntil(() => Object.values(files)[0].includes("marked there"));
  // The words are the computer's own business.
  expect(Object.values(files)[0].includes("w:lamp")).toBe(false);
  await app.press("完成 >> nth=1");
  await app.host.send("tab", 0);
  await app.press("打开 two-pages.pdf");
  await app.waitFor("2 / 2");
  await app.press("id:phone-page-number", { position: { x: 20, y: 5 } });
  await app.waitUntil(() => app.count("id:phone-mark-1") > 0);
});

test("the shelf sorts as it is told", () => {
  const book = (title: string, author: string, changed: number) => ({ path: `/${title}`, name: title, changed, id: "", title, author, cover: "" });
  books.set([book("Emma", "Jane Austen", 2), book("Alice 10", "Carroll", 3), book("Alice 9", "", 1)]);
  const titles = (order: Parameters<typeof chosen>[1], words = "") => chosen(words, order).map(({ title }) => title);
  expect(titles("title")).toEqual(["Alice 9", "Alice 10", "Emma"]);
  expect(titles("added")).toEqual(["Alice 10", "Emma", "Alice 9"]);
  // Books nobody signed come last.
  expect(titles("author")).toEqual(["Alice 10", "Emma", "Alice 9"]);
  expect(titles("title", "austen")).toEqual(["Emma"]);
  books.set([]);
});

test("a zoomed page turns only when it is pulled past its edge", () => {
  // At twice its size a page 360 wide can be moved by 360.
  expect(pulledPast(360, 380, 360, 2)).toBe(0);
  expect(pulledPast(360, 410, 360, 2)).toBe(1);
  expect(pulledPast(0, -50, 360, 2)).toBe(-1);
  // From the middle a long drag only goes to the edge.
  expect(pulledPast(180, 410, 360, 2)).toBe(0);
  expect(pulledPast(180, -50, 360, 2)).toBe(0);
});

test("a double tap finds the column it is in", () => {
  const line = (x: number, y: number, width: number) => ({ x, y, width, height: 0.02 });
  const near = (value: number) => Math.round(value * 100) / 100;
  const two = [line(0.1, 0.1, 0.8), line(0.1, 0.2, 0.38), line(0.1, 0.23, 0.36), line(0.52, 0.2, 0.38), line(0.52, 0.23, 0.2), line(0.725, 0.23, 0.17)];
  expect(near(columnAt(two, { x: 0.2, y: 0.21 })!.from)).toBe(0.1);
  expect(near(columnAt(two, { x: 0.2, y: 0.21 })!.to)).toBe(0.48);
  expect(near(columnAt(two, { x: 0.6, y: 0.24 })!.from)).toBe(0.52);
  expect(near(columnAt(two, { x: 0.6, y: 0.24 })!.to)).toBe(0.9);
  expect(columnAt(two, { x: 0.5, y: 0.6 })).toBe(null);
});

test("what leads to a match is cut between words", () => {
  expect(lead("short before ")).toBe("short before ");
  expect(lead("one two three four five six seven ")).toBe("…three four five six seven ".replace("three ", ""));
  expect(lead("灯塔".repeat(20))).toBe(`…${"灯塔".repeat(12)}`);
});

test("text set anew begins where the page of the document does", () => {
  // Pages 1, 2 and 4 of the document have text, on two, three and one pages of the phone.
  const origins = [0, 0, 1, 1, 1, 3];
  expect([0, 1, 2, 3, 9].map((page) => firstFrom(origins, page))).toEqual([0, 2, 4, 5, 5]);
  expect(firstFrom([2, 2, 3], 0)).toBe(0);
});

headless("a phone reads a book with a model and leads to the places of its people", async () => {
  const { id } = JSON.parse(await Pdf.open(fixturePath("chronicle.epub"), "", "")) as { id: string };
  await Knowledge.forget(id);
  const service = "https://api.openai.com/v1";
  const app = await phone({
    storage: { models: JSON.stringify({ chosen: "openai", services: { openai: { address: service, model: "a-model" } } }) },
    modules: { "ultra-reader-native": { "Pdf.ownFolder": () => fixturePath("").replace(/\/$/, ""), "Speech.key": () => "secret" } },
    network: {
      [`POST ${service}/chat/completions`]: ({ body }) => ({
        body: JSON.stringify({ choices: [{ finish_reason: "stop", message: { content: JSON.stringify(answerTo(JSON.parse(`${body}`).messages.at(-1).content)) } }] }),
      }),
    },
  });
  await app.waitFor("打开 楚汉纪事");
  await app.press("打开 楚汉纪事");
  await app.waitFor("id:phone-reader");
  await app.press("id:phone-page-number", { position: { x: 200, y: 5 } });
  await app.press("id:phone-knowledge-open");
  await app.press("开始读…");
  await app.waitFor("id:phone-start");
  await app.press("开始读");
  await app.waitUntil(() => app.count("id:entities") > 0 && app.count("id:phone-reading") === 0);
  // On the first page: without a screen the pages beside it are not where they are seen.
  await app.type("查找人物、事件、地点…", "项燕");
  await app.press("人物 项燕");
  await app.waitFor("id:entity");
  await app.press("跳到：第一章 项羽本纪");
  await app.waitUntil(() => app.count("id:phone-knowledge") === 0 && app.count("id:phone-spotted") > 0);

  // It is given, and someone without a model gets it.
  const server = "https://commons.test";
  const sent: string[] = [];
  const gift = await Knowledge.gift(id);
  const key = await Knowledge.key("楚汉纪事", "司马迁");
  const own = { "Pdf.ownFolder": () => fixturePath("").replace(/\/$/, "") };
  const network = {
    [`POST ${server}/v1/contributions`]: ({ body }: { body?: string | null }) => {
      sent.push(body ?? "");
      return { status: 201, body: JSON.stringify({ id: "one", state: "pending" }) };
    },
    [`POST ${server}/v1/contributions/one/withdraw`]: ({ body }: { body?: string | null }) => {
      sent.push(body ?? "");
      return { body: JSON.stringify({ state: "withdrawn" }) };
    },
    [`${server}/v1/books/${key}?file=${encodeURIComponent(id)}`]: { body: gift },
  };
  const begin = async () => {
    const other = await phone({ storage: { commons: JSON.stringify({ address: server }) }, modules: { "ultra-reader-native": own }, network });
    await other.waitFor("打开 楚汉纪事");
    await other.press("打开 楚汉纪事");
    await other.waitFor("id:phone-reader");
    await other.press("id:phone-page-number", { position: { x: 200, y: 5 } });
    await other.press("id:phone-knowledge-open");
    return other;
  };
  const giver = await begin();
  await giver.press("贡献和获取…");
  await giver.press("按 CC0 公开贡献");
  await giver.waitFor("谢谢你的贡献");
  // The thanks lie over what is below them.
  await giver.waitUntil(() => giver.count("谢谢你的贡献") === 0);
  await giver.press("撤回");
  await giver.waitUntil(() => sent.length === 2 && giver.count("撤回") === 0);
  expect(sent[0]).toBe(gift);
  expect(JSON.parse(sent[1]).secret.length).toBe(48);
  await Knowledge.forget(id);
  const taker = await begin();
  await taker.press("获取别人贡献的…");
  await taker.press("查一查");
  await taker.press("合并到这本书");
  await taker.waitFor("去掉别人贡献的");
  await taker.press("完成 >> nth=1");
  await taker.waitFor("id:entities");
  await Knowledge.forget(id);
});

headless("a phone has all its settings in one place", async () => {
  const keys: Record<string, string> = {};
  const service = "https://api.deepseek.com/v1";
  const app = await phone({
    // A test can only open the menus of a computer. They hold the same.
    platform: "macos",
    modules: { "ultra-reader-native": {
      ...voice().modules, "Speech.key": (name: string) => keys[name] ?? "",
      "Speech.setKey": (name: string, key: string) => {
        if (key === "")
          delete keys[name];
        else
          keys[name] = key;
      },
    } },
    network: { [`${service}/models`]: { body: JSON.stringify({ data: [{ id: "deepseek-flash" }] }) } },
  });
  await toSettings(app);
  // A model is connected here, with no book open, and the list tells of it.
  await app.waitFor("模型: 未设置");
  await app.press("id:phone-set-model");
  await app.waitFor("id:phone-model");
  await app.press("模型服务: Claude (Anthropic)");
  await app.chooseMenuItem("DeepSeek");
  await app.type("密钥（API Key）", "secret");
  await app.type("模型", "deepseek-flash");
  await app.press("使用这个模型");
  await app.waitFor("模型: deepseek-flash");
  expect(Object.values(keys)).toContain("secret");
  // The key can be taken back.
  await app.press("id:phone-set-model");
  await app.press("删除密钥");
  await app.waitUntil(() => Object.keys(keys).length === 0 && app.count("删除密钥") === 0);
  await app.press("完成 >> nth=1");
  await app.waitFor("id:phone-settings");
  // With no book there are voices of the interface's language, and those of any other.
  await app.press("id:phone-set-voice");
  await app.waitFor("Tingting");
  expect(app.count("Samantha")).toBe(0);
  await app.press("语言: 中文");
  await app.chooseMenuItem("English");
  await app.press("Ava");
  await app.waitUntil(() => app.count("id:phone-voices") === 0);
  // The type is set for all books.
  await app.waitFor("主题与版式: 字号 19");
  await app.press("id:phone-set-type");
  await app.press("增大字号");
  await app.press("完成 >> nth=1");
  await app.waitFor("主题与版式: 字号 20");
  await app.press("id:phone-set-language");
  await app.chooseMenuItem("English");
  await app.waitFor("Theme: Follow the system");
});

headless("the settings are also there over an open book", async () => {
  const app = await phone();
  await app.waitFor("打开 The Lantern Keeper & 守灯人");
  await app.press("打开 The Lantern Keeper & 守灯人");
  await app.waitFor("id:phone-reader");
  await app.press("id:phone-page-number", { position: { x: 200, y: 5 } });
  await app.press("id:phone-type");
  await app.press("id:phone-settings-open");
  await app.waitFor("id:phone-settings-sheet");
  await app.press("id:phone-set-server");
  await app.type("服务器地址", "https://commons.test");
  // What the list leads to goes back to it, and that to the book.
  await app.press("完成 >> nth=1");
  await app.waitFor("服务器地址: commons.test");
  await app.press("完成 >> nth=1");
  expect(app.count("id:phone-settings-sheet")).toBe(0);
  expect(app.count("id:phone-reader")).toBe(1);
});
