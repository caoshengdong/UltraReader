import { expect } from "nsh/test";
import type { App } from "nsh/test";
import { fixtureUri, headless, openFixture } from "./src/test-support";
import type { KnownDocument } from "./src/library";
import type { DocumentNotes } from "./src/notes";
import type { TypesetSettings } from "./src/types";
import { Pdf } from "ultra-reader-native";

/** What the reader keeps of the open book. How many pages a book has depends on the fonts of the computer. */
const kept = (app: App, title: string) =>
  (JSON.parse(app.storage().library ?? "[]") as KnownDocument[]).find((item) => item.title === title);
const pageCount = async (app: App, title: string) => {
  await app.waitUntil(() => (kept(app, title)?.pageCount ?? 0) > 0);
  return kept(app, title)?.pageCount ?? 0;
};

const BOOK = "The Lantern Keeper & 守灯人";

headless("an EPUB opens as pages, with its outline, and is searched", async () => {
  const app = await openFixture("books/sample.epub");
  await app.waitFor(BOOK);
  const pages = await pageCount(app, BOOK);
  expect(pages).toBeGreaterThan(4);
  await app.waitFor(`第 1 页，共 ${pages} 页`);
  await app.press("目录");
  await app.waitFor("第二章 潮信");
  await app.press("第二章 潮信");
  await app.waitUntil(() => app.count(`第 1 页，共 ${pages} 页`) === 0);
  // The text is found, with the words around it.
  await app.keyboard.press("mod+f");
  await app.type("搜索文档", "灯塔");
  await app.waitUntil(() => app.texts().some((text) => /^1 \/ \d+$/.test(text)));
});

headless("larger type lays a book out on more pages and keeps the place and the bookmark", async () => {
  const app = await openFixture("books/sample.epub");
  const pages = await pageCount(app, BOOK);
  await app.press("目录");
  await app.press("第二章 潮信");
  await app.waitUntil(() => (kept(app, BOOK)?.page ?? 1) > 1 && (kept(app, BOOK)?.place ?? "") !== "");
  const place = kept(app, BOOK)?.place ?? "";
  await app.keyboard.press("mod+d");
  await app.waitUntil(() => (app.storage().notes ?? "").includes('"place"'));
  const notes = () => Object.values(JSON.parse(app.storage().notes ?? "{}") as Record<string, DocumentNotes>)[0];
  const before = notes().bookmarks[0];
  expect(before.place).toBe(place);

  await app.keyboard.press("mod+.");
  await app.waitFor("text:排版");
  for (let step = 0; step < 6; ++step)
    await app.press("增大字号");
  await app.waitUntil(() => (kept(app, BOOK)?.pageCount ?? 0) > pages);
  // The chapter starts on a later page now, the reader is still at its start, and so is the bookmark.
  await app.waitUntil(() => kept(app, BOOK)?.place === place && (kept(app, BOOK)?.page ?? 0) > (before.page + 1));
  await app.press("关闭阅读设置");
  await app.waitFor("移除本页书签");
  expect(JSON.parse(app.storage().reading ?? "{}").typeset.fontSize).toBe(18);

  // The size is kept, and the book opens where it was left.
  const again = await openFixture("books/sample.epub", { storage: app.storage() });
  await again.waitFor("移除本页书签");
  expect(kept(again, BOOK)?.place).toBe(place);
  expect(await pageCount(again, BOOK)).toBeGreaterThan(pages);
});

headless("the other kinds of books open, and a PDF has no typesetting", async () => {
  for (const [file, title] of [
    ["books/sample.fb2", ""], ["books/sample.mobi", ""], ["books/sample.azw3", ""], ["books/sample-gbk.txt", "sample-gbk"],
    ["books/sample.cbz", ""],
  ]) {
    const app = await openFixture(file);
    await app.waitUntil(() => (JSON.parse(app.storage().library ?? "[]") as KnownDocument[]).some((item) => item.pageCount > 0));
    const [known] = JSON.parse(app.storage().library ?? "[]") as KnownDocument[];
    expect(known.title).not.toBe("");
    if (title !== "")
      expect(known.title).toBe(title);
    expect(app.count("text:无法打开文件")).toBe(0);
    await app.keyboard.press("mod+.");
    await app.waitFor("text:页面适配");
    // A comic has no text to set.
    expect(app.count("text:排版")).toBe(file.endsWith(".cbz") ? 0 : 1);
  }
  const pdf = await openFixture("two-pages.pdf");
  await pdf.waitFor("第 1 页，共 2 页");
  await pdf.keyboard.press("mod+.");
  await pdf.waitFor("text:页面适配");
  expect(pdf.count("text:排版")).toBe(0);
});

headless("a broken book says so and leaves the open document alone", async () => {
  const app = await openFixture("two-pages.pdf");
  await app.waitFor("第 1 页，共 2 页");
  await app.dropFiles("id:app", [`file://${"/nowhere/missing.epub"}`]);
  await app.waitFor("text:无法打开文件");
  expect(app.count("第 1 页，共 2 页")).toBe(1);
  await app.dropFiles("id:app", ["file:///nowhere/picture.png"]);
  await app.waitFor("text:请拖入电子书或 PDF 文件");
});

headless("a book is set in any installed font, with spacing to taste", async () => {
  const app = await openFixture("books/sample.epub", { width: 1100, height: 800 });
  await app.waitFor("第 1 页");
  const set = () => JSON.parse(app.storage().reading ?? "{}").typeset as TypesetSettings;
  await app.keyboard.press("mod+.");
  await app.waitFor("text:排版");
  await app.press("更多排版选项");
  const pages = await pageCount(app, BOOK);
  await app.press("一行");
  await app.press("两字");
  await app.press("稍粗");
  await app.press("特宽");
  await app.waitUntil(() => set()?.letterSpacing === 0.1);
  expect([set().paragraphGap, set().indent, set().weight]).toEqual([1, 2, 0.012]);
  await app.waitUntil(() => (kept(app, BOOK)?.pageCount ?? 0) >= pages);
  const fonts = JSON.parse(await Pdf.fonts()) as { name: string }[];
  const font = fonts.find(({ name }) => /^(Georgia|DejaVu Sans|Noto Sans)$/.test(name)) ?? fonts[0];
  await app.type("已安装的字体", font.name);
  await app.waitFor(`text:${font.name}`);
  await app.keyboard.press("enter");
  await app.waitUntil(() => set().font === font.name);
  await app.press("长单词在行尾断开");
  await app.waitUntil(() => set().hyphenate === true);
  await app.press("恢复默认排版");
  await app.waitUntil(() => set().font === "" && !set().hyphenate && set().indent === null && set().weight === 0);
});

headless("a book can be set in a way of its own", async () => {
  const app = await openFixture("books/sample.epub", { width: 1100, height: 800 });
  await app.waitFor("第 1 页");
  const common = () => JSON.parse(app.storage().reading ?? "{}").typeset as TypesetSettings;
  const own = () => kept(app, BOOK)?.typeset;
  await app.keyboard.press("mod+.");
  await app.press("增大字号");
  await app.waitUntil(() => common()?.fontSize === 12);
  await app.press("只用于这份文档");
  await app.press("增大字号");
  await app.press("增大字号");
  await app.waitUntil(() => own()?.fontSize === 14);
  expect(common().fontSize).toBe(12);

  // Another book is set as all are; this one comes back as it was left, also after a new start.
  await app.dropFiles("id:app", [fixtureUri("books/sample.fb2")]);
  await app.waitFor("text:字号 12");
  await app.keyboard.press("ctrl+tab");
  await app.waitFor("text:字号 14");
  await app.wait(600);
  const pages = await pageCount(app, BOOK);
  const again = await openFixture("books/sample.epub", { width: 1100, height: 800, storage: app.storage() });
  await again.waitFor("第 1 页");
  await again.waitUntil(() => kept(again, BOOK)?.pageCount === pages);
  await again.keyboard.press("mod+.");
  await again.waitFor("text:字号 14");
  await again.press("只用于这份文档");
  await again.waitFor("text:字号 12");
  await again.waitUntil(() => kept(again, BOOK)?.typeset === undefined);
});

headless("a Chinese book is read in the other characters", async () => {
  const app = await openFixture("books/sample-gbk.txt", { width: 1100, height: 800 });
  await app.waitFor("第 1 页");
  await app.keyboard.press("mod+.");
  await app.waitFor("text:简体和繁体");
  await app.press("目录");
  await app.waitFor("text:第一卷 潮起");
  await app.press("繁体");
  await app.waitFor("text:第一章 守燈的人");
  await app.press("简体");
  await app.waitFor("text:第一章 守灯的人");
  await app.press("按原书");
  await app.waitUntil(() => JSON.parse(app.storage().reading ?? "{}").typeset?.characters === null);
  // Others have nothing to choose.
  await app.dropFiles("id:app", [fixtureUri("books/sample.fb2")]);
  await app.waitUntil(() => app.count("text:简体和繁体") === 0);
});
