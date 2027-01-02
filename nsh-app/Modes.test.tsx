import { contrast, readColor } from "./src/papers";
import { expect } from "nsh/test";
import { headless, openFixture } from "./src/test-support";

headless("pages scroll and turn by themselves, at the reader's pace", async () => {
  const app = await openFixture("book.pdf", { clock: {} });
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("a");
  await app.waitFor("id:autoread-bar");
  await app.waitFor("每屏 40 秒");
  await app.clock?.runFor(30_000);
  expect(app.count("第 1 页，共 6 页")).toBe(1);
  await app.clock?.runFor(30_000);
  await app.waitFor("第 2 页，共 6 页");
  // Resting turns nothing.
  await app.keyboard.press("space");
  await app.waitFor("继续自动阅读");
  await app.clock?.runFor(120_000);
  expect(app.count("第 2 页，共 6 页")).toBe(1);
  for (let step = 0; step < 5; ++step)
    await app.press("快一点");
  await app.waitFor("每屏 10 秒");
  await app.press("继续自动阅读");
  await app.clock?.runFor(100_000);
  await app.waitFor("第 6 页，共 6 页");
  // It ends with the document.
  await app.waitUntil(() => app.count("id:autoread-bar") === 0);
  expect(JSON.parse(app.storage().autoread ?? "{}").pace).toBe(10);
});

headless("a page that is higher than the window scrolls by itself", async () => {
  const app = await openFixture("book.pdf", { clock: {} });
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("f");
  await app.keyboard.press("a");
  // First it scrolls, then the end of the page is read as long as any window.
  await app.clock?.runFor(44_000);
  expect(app.count("第 1 页，共 6 页")).toBe(1);
  await app.clock?.runFor(60_000);
  expect(app.count("第 2 页，共 6 页")).toBe(1);
  await app.keyboard.press("escape");
  await app.waitUntil(() => app.count("id:autoread-bar") === 0);
});

headless("the ruler moves down the page and turns it", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("u");
  await app.waitFor("id:ruler");
  for (let step = 0; step < 14; ++step)
    await app.keyboard.press("down");
  await app.waitFor("第 2 页，共 6 页");
  await app.keyboard.press("escape");
  await app.waitUntil(() => app.count("id:ruler") === 0);
});

headless("a presentation shows nothing but the page, and gives back the reader's view", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("mod+shift+m");
  await app.keyboard.press("mod+k");
  await app.type("命令面板", "演示");
  await app.keyboard.press("enter");
  await app.waitUntil(() => app.count("搜索") === 0 && app.count("id:status-line") === 0 && app.count("侧栏内容") === 0);
  await app.waitFor("id:single-page-viewport");
  await app.keyboard.press("right");
  await app.keyboard.press("escape");
  await app.waitFor("搜索");
  await app.waitFor("第 2 页，共 6 页");
  await app.waitUntil(() => JSON.parse(app.storage().reading ?? "{}").viewMode === "continuous");
});

headless("pages are shown on the paper the reader likes", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("mod+.");
  await app.press("页面颜色：淡绿");
  const saved = () => JSON.parse(app.storage().reading ?? "{}") as { pageColors?: string; ownColors?: { paper: string; ink: string } };
  await app.waitUntil(() => saved().pageColors === "green");
  // The key goes through the night, the page as printed, and the paper liked last.
  for (const colors of ["dark", "original", "green"]) {
    await app.keyboard.press("n");
    await app.waitUntil(() => saved().pageColors === colors);
  }
  await app.press("页面颜色：自选");
  await app.clear("自选颜色：纸的颜色");
  await app.type("自选颜色：纸的颜色", "123");
  await app.waitUntil(() => saved().ownColors?.paper === "#112233");
  await app.waitFor("text:两种颜色太接近，字会看不清。");
  await app.waitFor("id:page-image-1");
});

headless("a color is read as it is usually written", async () => {
  expect([readColor("F6ECD9"), readColor(" #fff "), readColor("red"), readColor("#12345")]).toEqual(["#f6ecd9", "#ffffff", "", ""]);
  expect(Math.round(contrast({ paper: "#ffffff", ink: "#000000" }))).toBe(21);
});

headless("the settings make way for a presentation", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("id:page-text-1");
  for (const [keys, what] of [["mod+.", "text:阅读设置"], ["mod+,", "id:settings"]]) {
    await app.keyboard.press(keys);
    await app.waitFor(what);
  }
  await app.keyboard.press("f5");
  await app.waitUntil(() => app.count("text:阅读设置") === 0 && app.count("id:settings") === 0);
  await app.keyboard.press("escape");
  await app.waitFor("text:/ 6");
});
