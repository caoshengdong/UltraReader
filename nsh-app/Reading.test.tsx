import { expect, open, test } from "nsh/test";
import type { LayoutTreeNode } from "nsh/test";
import { fixturePath, fixtureUri, headless, openFixture, picking } from "./src/test-support";

headless("two pages lie side by side, with or without a cover", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.press("双页");
  await app.waitFor("第 2 页");
  const left = app.layout("第 1 页");
  const right = app.layout("第 2 页");
  if (!left || !right)
    throw new Error("双页未显示");
  expect(Math.abs(left.y - right.y)).toBeLessThanOrEqual(1);
  expect(Math.abs(right.x - left.x - left.width - 4)).toBeLessThanOrEqual(1);
  await app.press("下一页");
  await app.waitFor("第 3 页，共 6 页");
  expect(app.count("第 4 页")).toBe(1);

  await app.press("双页（封面单独一页）");
  await app.waitFor("第 2 页");
  expect(app.count("第 3 页")).toBe(1);
  expect(app.count("第 4 页")).toBe(0);
  await app.press("上一页");
  await app.waitFor("第 1 页，共 6 页");
  expect(app.count("第 2 页")).toBe(0);
  const cover = app.layout("第 1 页");
  expect(Math.abs((cover?.x ?? 0) - right.x)).toBeLessThanOrEqual(1);
  await app.keyboard.press("end");
  await app.waitFor("第 6 页，共 6 页");
  expect(app.enabled("下一页")).toBe(false);
  await app.keyboard.press("mod+1");
  await app.waitUntil(() => app.count("第 6 页") === 1 && app.count("第 5 页") === 0);
});

headless("a page shows once it is drawn, at every zoom and after a turn", async () => {
  const app = await openFixture("book.pdf");
  const drawn = (page: number) => app.count(`id:page-image-${page}`) === 1 && app.viewStyle(`id:page-image-${page}`)?.opacity === 1;
  await app.waitUntil(() => drawn(1));
  const before = app.layout("第 1 页");
  for (let step = 0; step < 2; ++step)
    await app.press("放大");
  await app.waitUntil(() => (app.layout("第 1 页")?.width ?? 0) > (before?.width ?? 0) * 1.3);
  // The page before stays in place while the larger one is drawn.
  expect(drawn(1)).toBe(true);
  await app.press("下一页");
  await app.waitUntil(() => drawn(2));
  await app.keyboard.press("n");
  await app.wait(50);
  await app.waitUntil(() => drawn(2));
});

headless("a page that is not drawn has no picture", async () => {
  const app = await open("./src/test-page.tsx", { width: 400, height: 400, platform: "linux" });
  // No document has this page, so it stays as every page is before it is drawn.
  await app.waitFor("text:failed");
  const types = (nodes: LayoutTreeNode[]): string[] => nodes.flatMap((node) => [node.type, ...types(node.children)]);
  expect(app.count("id:page")).toBe(1);
  // A picture without a source counts as one that failed to load.
  expect(types(app.layoutTree())).not.toContain("image");
});

headless("switching to continuous scrolling keeps the page", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  for (let page = 2; page <= 4; ++page)
    await app.press("下一页");
  await app.waitFor("第 4 页，共 6 页");
  await app.keyboard.press("mod+shift+m");
  await app.waitUntil(() => app.count("id:single-page-viewport") === 0);
  await app.wait(300);
  expect(app.count("第 4 页，共 6 页")).toBe(1);
  expect(app.shows("第 4 页")).toBe(true);
  await app.keyboard.press("mod+2");
  await app.wait(300);
  expect(app.shows("第 4 页")).toBe(true);
  expect(app.shows("第 3 页")).toBe(true);
  // A jump leads to the page in the list, and back in the single view it is the one shown.
  await app.keyboard.press("mod+shift+m");
  await app.waitFor("id:single-page-viewport");
  await app.waitFor("id:page-text-4");
  expect(app.count("id:page-text-5")).toBe(0);
});

headless("search finds, counts and walks through the matches", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("mod+f");
  await app.type("搜索文档", "golden");
  await app.waitFor("text:1 / 3");
  await app.waitFor("第 2 页，共 6 页");
  await app.waitFor("id:active-match");
  await app.submit("搜索文档");
  await app.waitFor("第 3 页，共 6 页");
  await app.keyboard.press("mod+g");
  await app.waitFor("第 6 页，共 6 页");
  await app.keyboard.press("mod+g");
  await app.waitFor("第 2 页，共 6 页");
  await app.press("列出全部结果");
  await app.press("第 6 页：End Golden ending");
  await app.waitFor("text:3 / 3");
  await app.clear("搜索文档");
  await app.type("搜索文档", "五边形");
  await app.waitFor("第 4 页，共 6 页");
  await app.waitFor("text:1 / 1");
  await app.clear("搜索文档");
  await app.type("搜索文档", "nowhere");
  await app.waitFor("text:没有结果");
  await app.keyboard.press("escape");
  expect(app.count("id:search-bar")).toBe(0);
});

headless("the outline and links lead somewhere, and there is a way back", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.press("目录");
  await app.press("目录：几何");
  await app.waitFor("第 4 页，共 6 页");
  await app.keyboard.press("mod+[");
  await app.waitFor("第 1 页，共 6 页");
  await app.waitFor("id:page-text-1");
  const page = app.layout("id:page-text-1");
  if (!page)
    throw new Error("页面未显示");
  const at = (x: number, y: number) => ({ position: { x: page.width * x, y: page.height * y } });
  await app.press("id:page-text-1", at(0.2, 0.575));
  await app.waitFor("text:https://example.com/book");
  expect(app.openedUrls()).toEqual([]);
  await app.press("在浏览器中打开");
  await app.waitUntil(() => app.openedUrls().length === 1);
  await app.press("id:page-text-1", at(0.25, 0.49));
  await app.waitFor("第 6 页，共 6 页");
});

headless("text is selected with the mouse and copied", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.press("下一页");
  await app.waitFor("id:page-text-2");
  const page = app.layout("id:page-text-2");
  if (!page)
    throw new Error("页面未显示");
  // The drag starts in the middle of the page, below "app" of "appears", and goes up to the line's start.
  await app.drag("id:page-text-2", { x: -page.width * 0.45, y: -page.height * 0.26 });
  await app.waitFor("id:selected-text");
  await app.keyboard.press("mod+c");
  await app.waitUntil(() => app.clipboard() === "The golden ratio app");
  // Escape closes the notice first, while it shows.
  await app.waitUntil(() => app.count("text:已复制") === 0);
  await app.keyboard.press("escape");
  await app.waitUntil(() => app.count("id:selected-text") === 0);
});

headless("a protected document asks for its password", async () => {
  const app = await openFixture("locked.pdf");
  await app.waitFor("text:这个 PDF 有密码保护");
  await app.type("PDF 密码", "wrong");
  await app.submit("PDF 密码");
  await app.waitFor("text:密码不正确，请重新输入");
  await app.type("PDF 密码", "open sesame");
  await app.submit("PDF 密码");
  await app.waitFor("第 1 页，共 6 页");
  await app.waitUntil(() => app.count("text:这个 PDF 有密码保护") === 0);
  expect(JSON.stringify(app.storage())).not.toContain("sesame");
});

headless("the reader comes back to the last page and settings", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.press("双页（封面单独一页）");
  await app.press("下一页");
  await app.press("放大");
  await app.keyboard.press("n");
  await app.waitUntil(() => {
    const saved = app.storage();
    return JSON.parse(saved.library ?? "[]")[0]?.zoom === 1.25 && JSON.parse(saved.reading ?? "{}").pageColors === "sepia";
  });
  const again = await open("./App.tsx", { width: 1200, height: 800, platform: "linux", locale: "zh-CN", storage: app.storage() });
  await again.press("打开 Geometry 几何");
  await again.waitFor("第 2 页，共 6 页");
  expect(again.texts()).toContain("125%");
  expect(again.count("第 3 页")).toBe(1);
  expect(again.count("text:已回到上次读到的第 2 页")).toBe(1);
});

headless("a broken file leaves the open document alone", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.dropFiles("id:app", [fixtureUri("missing.pdf")]);
  await app.waitFor("text:无法打开文件");
  expect(app.count("第 1 页，共 6 页")).toBe(1);
  await app.press("下一页");
  await app.waitFor("第 2 页，共 6 页");
  await app.waitFor("id:page-text-2");
});

headless("the space bar reads on before it turns the page", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("mod+.");
  await app.press("页宽");
  await app.press("关闭阅读设置");
  await app.waitFor("id:page-text-1");
  const before = app.layout("第 1 页")?.y ?? 0;
  await app.keyboard.press("space");
  await app.waitUntil(() => (app.layout("第 1 页")?.y ?? 0) < before - 100);
  expect(app.count("第 1 页，共 6 页")).toBe(1);
  for (let press = 0; press < 3; ++press)
    await app.keyboard.press("space");
  await app.waitFor("第 2 页，共 6 页");
});

test("marks turn with the page", async () => {
  await open("./App.tsx", { width: 800, height: 600, platform: "linux", locale: "zh-CN" });
  const { toPage, toShown } = await import("./src/reader");
  const rect = { x: 0.1, y: 0.2, width: 0.3, height: 0.05 };
  for (const angle of [0, 90, 180, 270]) {
    const shown = toShown(rect, angle);
    const middle = toPage(shown.x + shown.width / 2, shown.y + shown.height / 2, angle);
    expect(Math.abs(middle.x - 0.25) + Math.abs(middle.y - 0.225)).toBeLessThan(0.0001);
  }
});

const documents = (app: { storage(): Record<string, string> }) => JSON.parse(app.storage().library ?? "[]");

headless("a chosen file is listed, and can be removed or brought back", async () => {
  const app = await open("./App.tsx", { width: 1200, height: 800, platform: "linux", locale: "zh-CN", modules: picking("book.pdf") });
  await app.press("选择文件");
  await app.waitFor("第 1 页，共 6 页");
  await app.waitUntil(() => documents(app)[0]?.path.endsWith("tests/data/book.pdf") === true);
  const storage = app.storage();
  const again = await open("./App.tsx", { width: 1200, height: 800, platform: "linux", locale: "zh-CN", storage });
  await again.waitFor("打开 Geometry 几何");
  expect(again.texts().some((text) => /^今天 \d+:\d\d$/.test(text)) && again.texts().includes("17%")).toBe(true);
  await again.press("全部");
  await again.press("更多书架操作");
  await again.chooseMenuItem("清除阅读记录");
  await again.waitUntil(() => again.count("打开 Geometry 几何") === 0 && documents(again).length === 0);
  await again.press("撤销");
  await again.waitFor("打开 Geometry 几何");
  await again.press("更多：Geometry 几何");
  await again.chooseMenuItem("从书架移除");
  await again.waitUntil(() => again.count("打开 Geometry 几何") === 0 && documents(again).length === 0);
  expect(again.count("第 1 页，共 6 页")).toBe(0);
});

headless("cancelling the open dialog changes nothing", async () => {
  const app = await open("./App.tsx", { width: 1200, height: 800, platform: "linux", locale: "zh-CN", modules: picking("") });
  await app.press("选择文件");
  await app.wait(100);
  expect(app.count("选择文件")).toBe(1);
  expect(app.count("text:无法打开文件")).toBe(0);
});

headless("each document keeps its own layout", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.press("双页");
  await app.waitUntil(() => documents(app)[0]?.view.pageLayout === "double");
  await app.dropFiles("id:app", [fixtureUri("two-pages.pdf")]);
  await app.waitFor("第 1 页，共 2 页");
  await app.press("单页");
  await app.waitUntil(() => documents(app).length === 2 && documents(app)[0].view.pageLayout === "single");
  await app.dropFiles("id:app", [fixtureUri("book.pdf")]);
  await app.waitFor("第 1 页，共 6 页");
  await app.waitFor("第 2 页");
});

headless("a page comes back scrolled as it was", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("mod+.");
  await app.press("页宽");
  await app.press("关闭阅读设置");
  await app.scroll("id:single-page-viewport", 300);
  const before = app.layout("第 1 页")?.y ?? 0;
  await app.waitUntil(() => documents(app)[0]?.position > 0.1);
  const again = await open("./App.tsx", { width: 1200, height: 800, platform: "linux", locale: "zh-CN", storage: app.storage() });
  await again.press("打开 Geometry 几何");
  await again.waitUntil(() => Math.abs((again.layout("第 1 页")?.y ?? 0) - before) <= 3);
  await again.press("下一页");
  await again.waitUntil(() => documents(again)[0]?.page === 2 && documents(again)[0].position === 0);
});

headless("a moved file says so, and its place waits for it", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.press("下一页");
  await app.waitUntil(() => documents(app)[0]?.page === 2);
  const [known] = documents(app);
  const again = await open("./App.tsx", {
    width: 1200, height: 800, platform: "linux", locale: "zh-CN", modules: picking("book.pdf"),
    storage: { library: JSON.stringify([{ ...known, path: "/nowhere/book.pdf" }]) },
  });
  await again.press("打开 Geometry 几何");
  await again.waitFor("text:找不到“Geometry 几何”");
  await again.press("重新选择…");
  await again.waitFor("第 2 页，共 6 页");
  await again.waitUntil(() => documents(again)[0]?.path.endsWith("tests/data/book.pdf") === true);
});

headless("the reader goes on with the last document when asked to", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.press("下一页");
  await app.press("设置");
  await app.press("启动时继续上次打开的文档");
  await app.waitUntil(() => JSON.parse(app.storage().reading ?? "{}").reopenLast === true && documents(app)[0]?.page === 2);
  const again = await open("./App.tsx", { width: 1200, height: 800, platform: "linux", locale: "zh-CN", storage: app.storage() });
  await again.waitFor("第 2 页，共 6 页");
});

headless("records of an older version still work", async () => {
  const old = {
    id: "1-2", title: "Old", path: fixturePath("book.pdf"), page: 3, pageCount: 6, zoom: 1, rotation: 0,
  };
  const app = await open("./App.tsx", {
    width: 1200, height: 800, platform: "linux", locale: "zh-CN", storage: { library: JSON.stringify([old, { id: 5 }, null]) },
  });
  await app.waitFor("打开 Old");
  expect(app.texts()).toContain("50%");
});

headless("the last page is kept when the window closes right after it", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.waitUntil(() => documents(app)[0]?.page === 1);
  await app.press("下一页");
  await app.window("main").pressClose();
  await app.waitUntil(() => app.quit());
  expect(documents(app)[0].page).toBe(2);
});

headless("the PDF engine can be changed while a document is open, and the choice is kept", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.press("设置");
  await app.press("高级");
  await app.press("使用 pdfium-rs（实验性）");
  await app.waitUntil(() => JSON.parse(app.storage().reading ?? "{}").rustEngine === true);
  await app.press("关闭设置");
  // It searches, and what it draws is shown.
  await app.keyboard.press("mod+f");
  await app.type("搜索文档", "golden");
  await app.waitUntil(() => app.texts().some((text) => /^1 \/ \d+$/.test(text)));

  const again = await openFixture("book.pdf", { storage: app.storage() });
  await again.waitFor("Geometry 几何");
  await again.press("设置");
  await again.press("高级");
  await again.press("使用 pdfium-rs（实验性）");
  await again.waitUntil(() => JSON.parse(again.storage().reading ?? "{}").rustEngine === false);
});

headless("a paper is read column by column", async () => {
  const app = await openFixture("columns.pdf", { width: 1200, height: 800 });
  await app.waitFor("第 1 页");
  /** The middle of what is shown of a page, in 0..1 of its width, or -1 where the page is not there. */
  const middle = (page: number) => {
    const whole = app.layout(`id:page-text-${page}`);
    const view = app.layout("id:single-page-viewport");
    return whole && view ? (view.x + view.width / 2 - whole.x) / whole.width : -1;
  };
  const read = async (key: string, until: () => boolean) => {
    for (let step = 0; step < 12 && !until(); step++) {
      await app.keyboard.press(key);
      await app.wait(80);
    }
    await app.waitUntil(until);
  };
  const left = (page: number) => () => middle(page) > 0.2 && middle(page) < 0.3;
  const right = (page: number) => () => middle(page) > 0.6;
  const title = () => middle(1) > 0.4 && middle(1) < 0.45;
  await app.waitUntil(() => Math.abs(middle(1) - 0.5) < 0.01);
  await app.keyboard.press("v");
  // The title comes first, then the left column, then the right one.
  await app.waitUntil(title);
  // A link leads to a place on a page: its column is shown, and as far down as that is.
  const page = app.layout("id:page-text-1")!;
  await app.press("id:page-text-1", { position: { x: page.width * 0.42, y: page.height * 0.095 } });
  await app.waitUntil(right(2));
  await app.waitUntil(() => app.layout("id:page-text-2")!.y < -300);
  await app.keyboard.press("mod+[");
  await app.waitUntil(title);
  expect(app.storage().notes).toContain('"columns":true');
  await read("space", left(1));
  await read("space", right(1));
  // The column is kept, for the next time.
  await app.waitUntil(() => JSON.parse(app.storage().library ?? "[]")[0]?.part > 0);
  const again = await openFixture("columns.pdf", { width: 1200, height: 800, storage: app.storage() });
  await again.waitUntil(() => {
    const [whole, view] = [again.layout("id:page-text-1"), again.layout("id:single-page-viewport")];
    return !!whole && !!view && (view.x + view.width / 2 - whole.x) / whole.width > 0.6;
  });
  await read("space", left(2));
  // Back is to the last column of the page before.
  await read("shift+space", right(1));
  // A found word shows its column.
  await app.keyboard.press("mod+f");
  await app.type("搜索文档", "left1");
  await app.waitUntil(left(1));
  await app.keyboard.press("escape");
  await app.keyboard.press("escape");
  await app.keyboard.press("v");
  await app.waitUntil(() => Math.abs(middle(1) - 0.5) < 0.01);
  expect(app.storage().notes).toBe("{}");
});

headless("a paper from right to left begins with its right column", async () => {
  const app = await openFixture("columns.pdf", { width: 1200, height: 800 });
  await app.waitFor("第 1 页");
  const middle = () => {
    const [whole, view] = [app.layout("id:page-text-1"), app.layout("id:single-page-viewport")];
    return whole && view ? (view.x + view.width / 2 - whole.x) / whole.width : -1;
  };
  await app.keyboard.press("mod+.");
  await app.press("从右往左翻页");
  await app.press("关闭阅读设置");
  await app.keyboard.press("v");
  await app.waitUntil(() => middle() > 0.4 && middle() < 0.45);
  for (let step = 0; step < 6 && middle() < 0.5; step++) {
    await app.keyboard.press("space");
    await app.wait(80);
  }
  expect(middle()).toBeGreaterThan(0.6);
});

headless("the page that fills the window is the current one", async () => {
  const app = await openFixture("book.pdf", { width: 1200, height: 800 });
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("mod+shift+m");
  await app.waitUntil(() => app.count("id:single-page-viewport") === 0);
  await app.waitFor("id:page-text-1");
  const height = app.layout("id:page-text-1")!.height;
  // A little of the first page is still there.
  await app.scroll("id:page-text-1", height * 0.85);
  await app.waitFor("第 2 页，共 6 页");
  // Also where the pages are so small that none of them fills it.
  for (let step = 0; step < 5; step++)
    await app.keyboard.press("mod+-");
  await app.wait(400);
  await app.scroll("id:page-text-2", app.layout("id:page-text-2")!.height * 1.8);
  await app.waitUntil(() => app.count("第 2 页，共 6 页") === 0 && app.count("第 1 页，共 6 页") === 0);
});

headless("a place above the window is scrolled to as well", async () => {
  const app = await openFixture("columns.pdf", { width: 1200, height: 800 });
  await app.waitFor("第 1 页，共 2 页");
  await app.keyboard.press("mod+shift+m");
  for (let step = 0; step < 6; step++)
    await app.keyboard.press("mod+=");
  const list = () => app.layout("id:page-text-1")!;
  const shown = () => {
    const mark = app.layout("id:active-match");
    return !!mark && mark.y > 60 && mark.y < 760;
  };
  await app.keyboard.press("mod+f");
  await app.type("搜索文档", "left46");
  await app.waitUntil(shown);
  const low = list().y;
  await app.clear("搜索文档");
  await app.type("搜索文档", "Somebody");
  await app.waitUntil(() => list().y > low + 200);
  await app.waitUntil(shown);
});

headless("two pages beside each other can be asked for at the end of a scrolled document", async () => {
  const app = await openFixture("book.pdf", { width: 1000, height: 700 });
  await app.waitFor("id:page-text-1");
  await app.keyboard.press("mod+shift+m");
  // The text view has many more pages: the rows at its end have no place in a list half as long.
  await app.keyboard.press("t");
  await app.wait(300);
  await app.keyboard.press("end");
  await app.wait(300);
  await app.keyboard.press("mod+2");
  await app.wait(300);
  await app.keyboard.press("t");
  await app.waitUntil(() => app.count("text:/ 6") > 0);
  await app.keyboard.press("home");
  await app.waitFor("id:page-text-1");
});
