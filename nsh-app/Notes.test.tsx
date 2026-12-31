import { expect } from "nsh/test";
import { headless, openFixture } from "./src/test-support";
import { addHighlight, findNotes, markedPart, notes, notesAs, notesAsMarkdown, openNotes, toggleBookmark } from "./src/notes";
import type { DocumentNotes } from "./src/notes";
import { languageChoice } from "./src/i18n";

headless("a bookmark is added, listed, kept and removed", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.press("下一页");
  await app.press("下一页");
  await app.waitFor("第 3 页，共 6 页");
  await app.keyboard.press("mod+d");
  await app.waitFor("移除本页书签");
  await app.waitUntil(() => JSON.parse(app.storage().notes ?? "{}") !== null && (app.storage().notes ?? "").includes('"page":2'));
  // The list of notes appears with the first one.
  await app.press("笔记");
  await app.waitUntil(() => app.count("移除第 3 页的书签") === 1);
  await app.press("上一页");
  await app.waitFor("为本页添加书签");
  await app.press("移除第 3 页的书签");
  await app.waitUntil(() => app.count("笔记") === 0);
  expect(app.storage().notes).toBe("{}");
});

headless("the way back from a jump leads forward again", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  expect(app.count("回到跳转前的页面")).toBe(0);
  await app.clear("当前页码");
  await app.type("当前页码", "5");
  await app.submit("当前页码");
  await app.waitFor("第 5 页，共 6 页");
  expect(app.enabled("前进到返回前的页面")).toBe(false);
  await app.press("回到跳转前的页面");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("mod+]");
  await app.waitFor("第 5 页，共 6 页");
  expect(app.enabled("回到跳转前的页面")).toBe(true);
  // A new jump ends the way forward.
  await app.keyboard.press("mod+[");
  await app.clear("当前页码");
  await app.type("当前页码", "3");
  await app.submit("当前页码");
  await app.waitFor("第 3 页，共 6 页");
  expect(app.enabled("前进到返回前的页面")).toBe(false);
});

headless("selected text is highlighted, annotated, recolored and removed", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.press("下一页");
  await app.waitFor("id:page-text-2");
  const page = app.layout("id:page-text-2");
  if (!page)
    throw new Error("页面未显示");
  await app.drag("id:page-text-2", { x: -page.width * 0.45, y: -page.height * 0.26 });
  await app.waitFor("id:selection-bar");
  await app.press("用绿色高亮");
  await app.waitFor("id:highlight");
  expect(app.count("id:selected-text")).toBe(0);
  const saved = () => Object.values(JSON.parse(app.storage().notes ?? "{}") as Record<string, { highlights: { text: string; color: string; note: string; page: number }[] }>)[0]?.highlights ?? [];
  await app.waitUntil(() => saved().length === 1);
  expect(saved()[0]).toMatchObject({ text: "The golden ratio app", color: "green", page: 1, note: "" });

  // The list of notes leads to the highlight and opens it.
  await app.press("笔记");
  await app.press("高亮：The golden ratio app");
  await app.waitFor("id:highlight-editor");
  await app.waitFor("id:active-highlight");
  await app.type("批注", "phi");
  await app.waitUntil(() => saved()[0]?.note === "phi");
  await app.press("改为蓝色");
  await app.waitUntil(() => saved()[0]?.color === "blue");
  await app.press("删除高亮");
  await app.waitUntil(() => saved().length === 0);
  expect(app.count("id:highlight") + app.count("id:active-highlight")).toBe(0);
  expect(app.count("id:highlight-editor")).toBe(0);
});

headless("the keyboard highlights with the color used last, and the menu offers the same", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.press("下一页");
  await app.waitFor("id:page-text-2");
  await app.keyboard.press("mod+a");
  await app.waitFor("id:selected-text");
  await app.keyboard.press("mod+c");
  await app.waitUntil(() => (app.clipboard() ?? "").includes("The golden ratio appears here"));
  await app.rightClick("id:page-text-2");
  const labels = () => (app.menu() ?? []).map((entry) => entry.label);
  await app.waitUntil(() => labels().includes("高亮"));
  expect(labels()).toContain("复制");
  expect(labels()).toContain("全选本页文字");
  await app.chooseMenuItem("高亮");
  await app.waitFor("id:highlight");
  expect(app.count("id:selected-text")).toBe(0);
  // Without a selection the menu is about the page alone.
  await app.rightClick("id:page-text-2");
  await app.waitUntil(() => labels().includes("为本页添加书签"));
  expect(labels()).not.toContain("高亮");
  await app.chooseMenuItem("为本页添加书签");
  await app.waitFor("移除本页书签");
});

headless("a selection goes on over the pages below", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("mod+shift+m");
  await app.waitFor("id:page-text-1");
  await app.wait(200);
  const first = app.layout("id:page-text-1");
  if (!first)
    throw new Error("页面未显示");
  // From the middle of the first page down into the second one.
  await app.drag("id:page-text-1", { x: 0, y: first.height * 0.9 });
  await app.waitFor("id:selection-bar");
  await app.keyboard.press("mod+c");
  await app.waitUntil(() => (app.clipboard() ?? "").includes("\n"));
  await app.keyboard.press("h");
  await app.waitFor("id:highlight");
  const pages = new Set((Object.values(JSON.parse(app.storage().notes ?? "{}") as Record<string, { highlights: { page: number }[] }>)[0]?.highlights ?? []).map((item) => item.page));
  expect([...pages]).toEqual([0, 1]);
});

headless("notes are told as Markdown", async () => {
  openNotes("test");
  toggleBookmark(4, "Chapter two");
  addHighlight([{ page: 1, rects: [{ x: 0.1, y: 0.2, width: 0.3, height: 0.02 }] }], "The golden\nratio", "yellow");
  languageChoice.set("zh-Hans");
  expect(notesAsMarkdown("Book")).toBe("# Book\n\n## 书签\n\n- 第 5 页：Chapter two\n\n## 高亮\n\n> The golden ratio\n\n— 第 2 页\n");
  // The notes are told in the language of the interface.
  languageChoice.set("en");
  expect(notesAsMarkdown("Book")).toBe("# Book\n\n## Bookmarks\n\n- Page 5: Chapter two\n\n## Highlights\n\n> The golden ratio\n\n— Page 2\n");
  languageChoice.set("auto");
});

headless("the white margins are cut off, and the text stays where the pointer is", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.press("下一页");
  await app.waitFor("id:page-text-2");
  const whole = app.layout("id:page-text-2");
  const before = app.layout("第 2 页");
  if (!whole || !before)
    throw new Error("页面未显示");
  expect(Math.abs(whole.width - before.width)).toBeLessThanOrEqual(1);

  await app.keyboard.press("c");
  // The page is as large as before, and the whole of it, larger now, lies behind.
  await app.waitUntil(() => (app.layout("id:page-text-2")?.width ?? 0) > whole.width * 1.08);
  const page = app.layout("id:page-text-2");
  const shown = app.layout("第 2 页");
  if (!page || !shown)
    throw new Error("页面未显示");
  expect(shown.width).toBeLessThan(page.width);
  expect(shown.height).toBeLessThanOrEqual(before.height + 1);
  expect(page.x).toBeLessThan(shown.x);
  expect(app.storage().notes).toContain('"crop":true');
  await app.waitUntil(() => app.viewStyle("id:page-image-2")?.opacity === 1);

  await app.drag("id:page-text-2", { x: -page.width * 0.45, y: -page.height * 0.26 });
  await app.waitFor("id:selected-text");
  await app.keyboard.press("mod+c");
  await app.waitUntil(() => app.clipboard() === "The golden ratio app");
  await app.keyboard.press("escape");

  await app.keyboard.press("c");
  await app.waitUntil(() => Math.abs((app.layout("id:page-text-2")?.width ?? 0) - whole.width) <= 1);
  expect(app.storage().notes).toBe("{}");
});

const color = "yellow" as const;
const example: DocumentNotes = {
  bookmarks: [{ page: 2, title: "Start & end", createdAt: 1 }],
  highlights: [
    { id: "a", page: 0, rects: [{ x: 0.1, y: 0.2, width: 0.5, height: 0.02 }], text: "The golden\nratio", color, style: "mark", note: "=1+1", createdAt: 2 },
    { id: "b", page: 4, rects: [{ x: 0.1, y: 0.2, width: 0.5, height: 0.02 }], text: "A <second> \"one\"", color: "blue", style: "strike", note: "", createdAt: 3 },
  ],
  crop: false,
};

headless("notes are found and written in every format", async () => {
  notes.set(example);
  expect(findNotes(example, "RATIO golden", []).highlights.map(({ id }) => id)).toEqual(["a"]);
  expect(findNotes(example, "", ["blue"])).toEqual({ bookmarks: [], highlights: [example.highlights[1]] });
  expect(findNotes(example, "end", []).bookmarks.length).toBe(1);
  const html = notesAs("html", "A & B");
  expect(html).toContain("<h1>A &amp; B</h1>");
  expect(html).toContain("A &lt;second&gt; &quot;one&quot;");
  const csv = notesAs("csv", "A").split("\r\n");
  expect(csv.length).toBe(5);
  // No program for tables takes a note for a formula.
  expect(csv[2]).toContain("\"'=1+1\"");
  expect(csv[3]).toContain('"A <second> ""one"""');
  expect(notesAs("txt", "A")).toContain("The golden ratio (1)");
  expect(notesAs("md", "A")).toContain("> The golden ratio");
  const rect = { x: 0.1, y: 0.2, width: 0.5, height: 0.02 };
  expect(markedPart(rect, "mark")).toEqual(rect);
  expect(markedPart(rect, "underline").y).toBeGreaterThan(markedPart(rect, "strike").y);
  notes.set({ bookmarks: [], highlights: [], crop: false });
});

headless("text is underlined, a bookmark is renamed, and the notes are filtered", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  const saved = () => Object.values(JSON.parse(app.storage().notes ?? "{}") as Record<string, DocumentNotes>)[0];
  await app.keyboard.press("mod+a");
  await app.waitFor("id:selection-bar");
  await app.press("下划线");
  await app.press("用绿色高亮");
  await app.waitUntil(() => saved()?.highlights[0]?.style === "underline");
  expect(saved().highlights[0].color).toBe("green");
  await app.keyboard.press("mod+d");
  await app.press("笔记");
  await app.press("重命名第 1 页的书签");
  await app.clear("书签名称");
  await app.type("书签名称", "My place");
  await app.submit("书签名称");
  await app.waitFor("书签：My place");
  await app.press("导出笔记…");
  expect((app.menu() ?? []).length).toBeGreaterThanOrEqual(5);
  await app.chooseMenuItem("复制为 Markdown");
  expect(app.clipboard()).toContain("My place");
  for (let page = 2; page <= 6; ++page) {
    await app.keyboard.press("right");
    await app.waitFor(`第 ${page} 页，共 6 页`);
    await app.keyboard.press("mod+d");
  }
  await app.type("筛选笔记", "my PLACE");
  await app.waitUntil(() => app.count("移除第 2 页的书签") === 0 && app.count("移除第 1 页的书签") === 1);
});

headless("a note is put on the page, moved, written and taken off", async () => {
  const app = await openFixture("book.pdf", { width: 900, height: 900 });
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("e");
  await app.waitFor("id:draw-bar");
  await app.keyboard.press("escape");
  await app.waitUntil(() => app.count("id:draw-bar") === 0);
  await app.keyboard.press("e");
  await app.press("id:page-text-1");
  await app.waitFor("id:highlight-editor");
  expect(app.count("id:draw-bar")).toBe(0);
  expect(app.count("id:active-note")).toBe(1);
  await app.type("批注", "想一想");
  await app.waitUntil(() => (app.storage().notes ?? "").includes("想一想"));
  const place = () => (Object.values(JSON.parse(app.storage().notes ?? "{}") as Record<string, DocumentNotes>)[0]?.highlights[0]?.rects[0]);
  const before = place();
  expect(Math.abs((before?.x ?? 0) - 0.5) < 0.02).toBe(true);
  await app.press("关闭");
  await app.drag("id:page-text-1", { x: 60, y: 40 });
  await app.waitUntil(() => (place()?.x ?? 0) > (before?.x ?? 1) + 0.03);
  expect((place()?.y ?? 0) > (before?.y ?? 1)).toBe(true);
  // It is in the list, and pressing it there opens it.
  await app.press("笔记");
  await app.press("高亮：便签");
  await app.press("删除便签");
  await app.waitUntil(() => app.storage().notes === "{}");
  expect(app.count("id:note") + app.count("id:active-note")).toBe(0);
});

headless("what is drawn on a page stays there and is taken back line by line", async () => {
  const app = await openFixture("book.pdf", { width: 900, height: 900 });
  await app.waitFor("第 1 页，共 6 页");
  const drawn = () => Object.values(JSON.parse(app.storage().notes ?? "{}") as Record<string, DocumentNotes>)[0]?.highlights ?? [];
  await app.keyboard.press("w");
  await app.waitFor("id:draw-bar");
  await app.press("用粉色的笔");
  await app.drag("id:page-text-1", { x: 120, y: 0 });
  await app.waitUntil(() => drawn().length === 1);
  await app.drag("id:page-text-1", { x: 0, y: 90 });
  // Drawn soon after, it is the same mark.
  await app.waitUntil(() => drawn()[0]?.lines?.length === 2);
  expect(drawn().length).toBe(1);
  const [mark] = drawn();
  expect(mark?.style === "ink" && mark.color === "pink" && (mark.rects[0]?.width ?? 0) > 0.05 && (mark.rects[0]?.height ?? 0) > 0.05).toBe(true);
  await app.keyboard.press("mod+z");
  await app.waitUntil(() => drawn()[0]?.lines?.length === 1);
  await app.press("完成");
  // The line is pressed where it is, and not beside it.
  await app.press("id:page-text-1");
  await app.waitFor("id:highlight-editor");
  expect(app.count("底色")).toBe(0);
  await app.press("删除手写");
  await app.waitUntil(() => app.storage().notes === "{}");
  // The pen marks no text.
  expect(app.count("id:selection")).toBe(0);
});
