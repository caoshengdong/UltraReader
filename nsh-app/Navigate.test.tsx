import { besideSize } from "./src/beside";
import { expect } from "nsh/test";
import { headless, openFixture } from "./src/test-support";
import { chaptersOf } from "./src/chapters";
import { rank } from "./src/palette";
import { lastDays, streak } from "./src/stats";
import { hintNames, previewPlace } from "./src/links";
import { shownHeadings } from "./src/outline";
import { keeps } from "./src/search";
import { formatTime } from "./src/status";
import { languageChoice } from "./src/i18n";

headless("the palette finds commands, headings, pages and percentages", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("mod+k");
  await app.waitFor("id:palette");
  // A page by its number.
  await app.type("命令面板", "4");
  await app.waitFor("text:跳到第 4 页");
  await app.submit("命令面板");
  await app.waitFor("第 4 页，共 6 页");
  expect(app.count("id:palette")).toBe(0);
  // A share of the document.
  await app.keyboard.press("mod+k");
  await app.type("命令面板", "50%");
  await app.waitFor("text:跳到 50%");
  await app.submit("命令面板");
  await app.waitFor("第 3 页，共 6 页");
  // A command by a part of its name, and the arrows.
  await app.keyboard.press("mod+k");
  await app.type("命令面板", "双页");
  await app.waitFor("text:双页，封面单独一页");
  await app.keyboard.press("down");
  await app.keyboard.press("up");
  await app.submit("命令面板");
  await app.waitUntil(() => app.count("第 3 页") === 1 && app.count("第 4 页") === 1);
  // Escape leaves everything as it is.
  await app.keyboard.press("mod+k");
  await app.keyboard.press("escape");
  expect(app.count("id:palette")).toBe(0);
  // What is typed can be searched for in the document.
  await app.keyboard.press("mod+k");
  await app.type("命令面板", "golden");
  await app.press("在文档中搜索“golden”");
  await app.waitFor("text:2 / 3");
});

headless("chapters are walked through, and the status line tells what is left", async () => {
  const app = await openFixture("books/sample.epub", { width: 1200, height: 800 });
  await app.waitFor("id:status-line");
  const page = () => Number(/第 (\d+) 页，共/.exec(app.accessibility("id:progress")?.label ?? "")?.[1]);
  const first = page();
  await app.keyboard.press("mod+pagedown");
  await app.waitUntil(() => page() > first);
  const second = page();
  await app.keyboard.press("mod+pagedown");
  await app.waitUntil(() => page() > second);
  await app.keyboard.press("mod+pageup");
  await app.waitUntil(() => page() === second);
  expect(app.texts().some((text) => /^\d+ \/ 6 · \d+%$/.test(text))).toBe(true);
  // The line can be put away, and the choice is kept.
  await app.keyboard.press("mod+k");
  await app.type("命令面板", "状态栏");
  await app.submit("命令面板");
  await app.waitUntil(() => app.count("id:status-line") === 0);
  await app.waitUntil(() => JSON.parse(app.storage().reading ?? "{}").showStatus === false);
});

headless("a press on the progress line goes there", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.press("id:progress-hit", { position: { x: 1190, y: 8 } });
  await app.waitFor("第 6 页，共 6 页");
  await app.hover("id:progress-hit");
  await app.waitFor("text:第 3 页 · 50%");
  // The way back is kept.
  await app.keyboard.press("mod+[");
  await app.waitFor("第 1 页，共 6 页");
});

headless("reading is counted by day and document, and tells the time left", async () => {
  const app = await openFixture("book.pdf", { clock: {} });
  await app.waitFor("第 1 页，共 6 页");
  for (let page = 2; page <= 6; ++page) {
    await app.clock?.runFor(30_000);
    await app.keyboard.press("right");
    await app.waitFor(`第 ${page} 页，共 6 页`);
  }
  // Leafing back quickly counts neither time nor pages.
  await app.keyboard.press("home");
  await app.waitFor("第 1 页，共 6 页");
  await app.clock?.runFor(30_000);
  await app.waitUntil(() => app.storage().stats !== undefined);
  const kept = JSON.parse(app.storage().stats) as { days: Record<string, { seconds: number; pages: number }> };
  const day = Object.values(kept.days)[0];
  expect(day.pages).toBe(5);
  expect(Math.abs(day.seconds - 180)).toBeLessThanOrEqual(25);
  // Half a minute a page: two and a half minutes for the five pages after this one.
  await app.waitUntil(() => app.texts().some((text) => text.includes("读完还需 3 分钟")));
  await app.press("id:status-line");
  await app.waitFor("id:stats");
  expect(app.count("id:goal")).toBe(0);
  await app.press("每日目标");
  await app.press("每天读 10 分钟");
  await app.waitFor("id:goal");
  await app.waitUntil(() => JSON.parse(app.storage().reading ?? "{}").dailyGoal === 10);
  await app.waitFor("text:1 天");
  await app.press("清除统计");
  await app.waitUntil(() => app.count("text:0 天") === 1);
});

headless("chapters, ranks and times", async () => {
  const item = (title: string, page: number, depth: number) => ({ title, page, depth });
  const outline = [item("A", 0, 0), item("A.1", 1, 1), item("A.2", 1, 1), item("nowhere", -1, 0), item("B", 5, 0)];
  expect(chaptersOf(outline).map(({ title }) => title)).toEqual(["A", "A.1", "B"]);
  // Too many below the first level: the first level alone.
  const many = [...outline, ...Array.from({ length: 90 }, (_, index) => item(`${index}`, 6 + index, 1))];
  expect(chaptersOf(many).map(({ title }) => title)).toEqual(["A", "B"]);
  expect(chaptersOf([])).toEqual([]);
  expect(rank("Next page", ["next"])).toBeGreaterThan(rank("The next page", ["next"]));
  expect(rank("Next page", ["np"])).toBeGreaterThan(0);
  expect(rank("Next page", ["page", "zoom"])).toBe(0);
  expect(rank("第二章 潮信", ["潮信"])).toBeGreaterThan(0);
  const now = new Date(2026, 11, 31, 1);
  const days = { "2026-12-30": { seconds: 600, pages: 3 }, "2026-12-29": { seconds: 90, pages: 1 }, "2026-12-27": { seconds: 90, pages: 1 } };
  expect(streak(days, now)).toBe(2);
  expect(lastDays(days, 3, now).map(({ seconds }) => seconds)).toEqual([90, 600, 0]);
  languageChoice.set("zh-Hans");
  expect([20, 90, 3600, 5400].map(formatTime)).toEqual(["不到 1 分钟", "2 分钟", "1 小时", "1 小时 30 分钟"]);
  languageChoice.set("auto");
});

headless("search can mind capital letters and whole words", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("mod+f");
  await app.type("搜索文档", "GOLDEN");
  await app.waitFor("text:1 / 3");
  await app.press("区分大小写");
  await app.waitFor("text:没有结果");
  await app.press("区分大小写");
  await app.waitFor("text:1 / 3");
  await app.clear("搜索文档");
  await app.type("搜索文档", "olden");
  await app.waitFor("text:1 / 3");
  await app.press("全字匹配");
  await app.waitFor("text:没有结果");
  await app.press("全字匹配");
  await app.waitFor("text:1 / 3");

  const match = (before: string, text: string, after: string) => ({ before, text, after });
  expect(keeps(match("the ", "Gold", " ratio"), "gold", true, false)).toBe(false);
  expect(keeps(match("the ", "Gold", " ratio"), "Gold", true, true)).toBe(true);
  expect(keeps(match("mari", "gold", "s"), "gold", false, true)).toBe(false);
  expect(keeps(match("(", "gold", ")"), "gold", false, true)).toBe(true);
  // Chinese is written without spaces: every match is a word there.
  expect(keeps(match("守", "灯人", "的"), "灯人", false, true)).toBe(true);
});

headless("the outline folds, unfolds and is filtered", async () => {
  const app = await openFixture("books/sample.epub");
  await app.waitFor("id:progress");
  await app.press("目录");
  await app.waitFor("目录：The Harbour · 港口");
  await app.press("折叠 Chapter Three");
  await app.waitUntil(() => app.count("目录：The Harbour · 港口") === 0);
  await app.press("全部展开");
  await app.waitFor("目录：The Harbour · 港口");

  const item = (title: string, depth: number) => ({ title, depth, page: 0 });
  const outline = [item("A", 0), item("A one", 1), item("deep", 2), item("A two", 1), item("B", 0)];
  expect(shownHeadings(outline, new Set(), "")).toEqual([0, 1, 2, 3, 4]);
  expect(shownHeadings(outline, new Set([1]), "")).toEqual([0, 1, 3, 4]);
  expect(shownHeadings(outline, new Set([0, 1]), "")).toEqual([0, 4]);
  expect(shownHeadings(outline, new Set([0]), "a TWO")).toEqual([3]);
});

headless("a link shows what it leads to while the pointer rests on it", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  // Every link has a name for the keyboard, and the pointer finds it there.
  await app.hover("id:page-text-1");
  await app.keyboard.press("l");
  await app.waitFor("id:hint-a");
  await app.waitFor("id:hint-s");
  await app.hover("id:hint-a");
  await app.waitFor("id:link-preview-page");
  await app.hover("id:hint-s");
  await app.waitFor("text:https://example.com/book");
  await app.hover("id:progress");
  await app.waitUntil(() => app.count("id:link-preview") === 0);
  await app.keyboard.press("a");
  await app.waitFor("第 6 页，共 6 页");
  expect(app.count("id:hint-a")).toBe(0);
  await app.keyboard.press("mod+[");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("l");
  await app.waitFor("id:hint-a");
  await app.keyboard.press("escape");
  await app.waitUntil(() => app.count("id:hint-a") === 0);

  expect(hintNames(3)).toEqual(["a", "s", "d"]);
  const many = hintNames(150);
  expect(new Set(many).size).toBe(150);
  expect(many.every((name) => name.length === 2)).toBe(true);

  const page = { left: 0, top: 0, width: 600, height: 800 };
  const card = { width: 520, height: 230 };
  expect(previewPlace({ x: 300, y: 100 }, page, card)).toEqual({ left: 72, top: 118, width: 520, height: 230 });
  expect(previewPlace({ x: 300, y: 700 }, page, card).top).toBe(700 - 18 - 230);
  // On a small page the card is smaller.
  expect(previewPlace({ x: 10, y: 100 }, { left: 0, top: 0, width: 200, height: 220 }, card)).toEqual({ left: 8, top: 118, width: 184, height: 94 });
});

headless("all pages are seen at a glance", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("o");
  await app.waitFor("id:overview");
  await app.press("id:overview >> 跳到第 5 页");
  await app.waitFor("第 5 页，共 6 页");
  expect(app.count("id:overview")).toBe(0);
  await app.keyboard.press("o");
  await app.waitFor("id:overview");
  await app.keyboard.press("escape");
  await app.waitUntil(() => app.count("id:overview") === 0);
});

headless("what a text names without a link is shown and followed", async () => {
  const app = await openFixture("references.pdf", { width: 1100, height: 900 });
  await app.waitFor("第 1 页，共 2 页");
  await app.hover("id:page-text-1");
  await app.keyboard.press("l");
  await app.waitFor("id:hint-a");
  // "Figure 1" and "[2]", in the order they are written.
  await app.hover("id:hint-a");
  await app.waitFor("id:link-preview-page");
  expect(app.count("id:hint-s")).toBe(1);
  expect(app.count("id:hint-d")).toBe(0);
  await app.keyboard.press("s");
  await app.waitFor("第 2 页，共 2 页");
});

headless("another place of the document stays in sight beside it", async () => {
  const app = await openFixture("book.pdf", { width: 1400, height: 900 });
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("b");
  await app.waitFor("id:beside");
  await app.waitFor("id:beside-page-1");
  // The document goes on, and the second view stays.
  await app.keyboard.press("right");
  await app.waitFor("第 2 页，共 6 页");
  expect(app.count("id:beside-page-1")).toBe(1);
  await app.press("对调");
  await app.waitFor("第 1 页，共 6 页");
  await app.waitFor("id:beside-page-2");
  await app.press("关闭对照");
  await app.waitUntil(() => app.count("id:beside") === 0);
  // Another document does not keep it.
  await app.keyboard.press("b");
  await app.waitFor("id:beside");
  await app.keyboard.press("escape");
  await app.waitUntil(() => app.count("id:beside") === 0);
});

headless("the second view fits its pages to its width", async () => {
  expect(besideSize({ width: 300, height: 600 }, 324, 0)).toEqual({ width: 300, height: 600 });
  expect(besideSize({ width: 300, height: 600 }, 324, 90)).toEqual({ width: 300, height: 150 });
});

headless("the way back is kept from the first and the last page", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("mod+shift+m");
  await app.keyboard.press("right");
  await app.waitFor("第 2 页，共 6 页");
  await app.keyboard.press("end");
  await app.waitFor("第 6 页，共 6 页");
  await app.waitUntil(() => app.count("id:page-text-6") === 1);
  await app.keyboard.press("mod+[");
  await app.waitFor("第 2 页，共 6 页");
});
