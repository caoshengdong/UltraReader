import { expect, open, test } from "nsh/test";
import type { OpenOptions } from "nsh/test";
import { books, chosen, firstFrom } from "./src/phone";
import { columnAt, pulledPast } from "./src/phone-page";
import { lead } from "./src/phone-search";
import { fixturePath, headless } from "./src/test-support";

/** The phone's app with the books of `tests/data`, on a screen of that size. */
async function phone(options: OpenOptions = {}) {
  const app = await open("./Phone.tsx", {
    width: 402, height: 874, platform: "ios", locale: "zh-CN", safeArea: { top: 62, bottom: 34, left: 0, right: 0 },
    modules: { "ultra-reader-native": { "Pdf.ownFolder": () => fixturePath("").replace(/\/$/, "") } }, ...options,
  });
  await app.waitFor("书架");
  return app;
}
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
