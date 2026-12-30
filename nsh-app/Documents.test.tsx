import { expect, open } from "nsh/test";
import { Pdf } from "ultra-reader-native";
import { formatBytes, paperSize, pdfDate } from "./src/info";
import { fixturePath, headless, picking } from "./src/test-support";

const reading = { width: 1200, height: 800, platform: "linux", locale: "zh-CN" } as const;
const storage = (app: { storage(): Record<string, string> }, key: string) => JSON.parse(app.storage()[key] ?? "null");

/** Opens a document that says more of itself than its file does. */
const saying = (name: string, more: object) => picking(name, { "ultra-reader-native": {
  "Pdf.open": async (path: string, password: string) => JSON.stringify({ ...JSON.parse(await Pdf.open(path, password)), ...more }),
} });

headless("in a document from right to left the next page lies on the left", async () => {
  const app = await open("./App.tsx", { ...reading, modules: saying("book.pdf", { rightToLeft: true }) });
  await app.press("选择文件");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("left");
  await app.waitFor("第 2 页，共 6 页");
  await app.keyboard.press("right");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("space");
  await app.keyboard.press("pagedown");
  await app.press("阅读设置");
  await app.press("从右往左翻页");
  await app.waitUntil(() => storage(app, "library")?.[0]?.view?.rightToLeft === false);
});

headless("pages are shown and found by what they are called", async () => {
  const app = await open("./App.tsx", { ...reading, modules: saying("book.pdf", { labels: ["i", "ii", "1", "2", "3", "A-1"] }) });
  await app.press("选择文件");
  await app.waitFor("text:(1 / 6)");
  await app.clear("当前页码");
  await app.type("当前页码", "2");
  await app.submit("当前页码");
  await app.waitFor("第 4 页，共 6 页");
  await app.waitFor("text:(4 / 6)");
  await app.clear("当前页码");
  await app.type("当前页码", "a-1");
  await app.submit("当前页码");
  await app.waitFor("第 6 页，共 6 页");
  await app.keyboard.press("mod+k");
  await app.type("命令面板", "ii");
  await app.waitFor("text:跳到第 ii 页");
});

headless("a document whose file is written anew is shown anew, with its place and its notes", async () => {
  let written = false;
  const modules = picking("book.pdf", { "ultra-reader-native": {
    "Pdf.open": (path: string, password: string) => Pdf.open(written ? fixturePath("two-pages.pdf") : path, password),
    "Pdf.stamp": () => written ? "[2,20]" : "[1,10]",
  } });
  const app = await open("./App.tsx", { ...reading, modules, clock: {} });
  await app.press("选择文件");
  await app.waitFor("第 1 页，共 6 页");
  await app.clock?.runFor(2100);
  await app.keyboard.press("pagedown");
  await app.keyboard.press("mod+d");
  await app.clock?.runFor(2100);
  written = true;
  // Looked at every two seconds, and read when it stays as it is.
  for (let step = 0; step < 16 && app.count("text:文件有更新，已重新载入") === 0; ++step)
    await app.clock?.runFor(500);
  expect(app.count("text:文件有更新，已重新载入")).toBe(1);
  await app.waitFor("第 2 页，共 2 页");
  await app.clock?.runFor(1000);
  const library = storage(app, "library") as { id: string }[];
  expect(library.length).toBe(1);
  expect(Object.keys(storage(app, "notes"))).toEqual([library[0].id]);
});

headless("the document tells what it is", async () => {
  const app = await open("./App.tsx", { ...reading, modules: picking("book.pdf") });
  await app.press("选择文件");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("i");
  await app.waitFor("id:document-info");
  await app.waitFor("text:文件大小");
  expect(app.texts()).toContain("6");
  expect(pdfDate("D:20240102030405+08'00'")).toBe("2024-01-02 03:04");
  expect(pdfDate("2023")).toBe("2023");
  expect(pdfDate("soon")).toBe("soon");
  expect(paperSize(595.28, 841.89)).toBe("210 × 297 mm (A4)");
  expect(paperSize(792, 612)).toBe("279 × 216 mm (Letter)");
  expect(formatBytes(5 * 1024 * 1024)).toBe("5.0 MB");
});

headless("a text in Markdown is read as a book", async () => {
  const app = await open("./App.tsx", { ...reading, modules: picking("books/guide.md") });
  await app.press("选择文件");
  await app.waitFor("text:The Guide");
  await app.press("目录");
  await app.waitFor("Second part");
});

headless("a letter marks a place and leads back to it", async () => {
  const app = await open("./App.tsx", { ...reading, modules: picking("book.pdf") });
  await app.press("选择文件");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("pagedown");
  await app.waitFor("第 2 页，共 6 页");
  await app.keyboard.press("m");
  await app.waitFor("id:mark-prompt");
  await app.keyboard.press("n");
  await app.waitFor("text:已记下位置 n");
  expect(app.count("id:mark-prompt")).toBe(0);
  await app.keyboard.press("end");
  await app.waitFor("第 6 页，共 6 页");
  await app.keyboard.press("'");
  await app.keyboard.press("n");
  await app.waitFor("第 2 页，共 6 页");
  // A message is closed before the question is.
  await app.waitUntil(() => app.count("text:已记下位置 n") === 0);
  await app.keyboard.press("'");
  await app.keyboard.press("escape");
  await app.waitUntil(() => app.count("id:mark-prompt") === 0);
  await app.waitUntil(() => Object.values(storage(app, "marks") ?? {}).length === 1);
});

headless("a picture of a book is shown by itself, larger and dragged about", async () => {
  const app = await open("./App.tsx", { ...reading, modules: picking("books/sample.epub") });
  await app.press("选择文件");
  await app.waitFor("id:page-text-1");
  await app.press("id:page-text-1");
  await app.press("id:page-text-1");
  await app.waitFor("id:picture");
  await app.press("放大图片");
  await app.waitFor("text:125%");
  await app.keyboard.press("plus");
  await app.waitFor("text:156%");
  await app.keyboard.press("0");
  await app.waitFor("text:100%");
  await app.keyboard.press("escape");
  await app.waitUntil(() => app.count("id:picture") === 0);
});

headless("the marks are written into a copy of the PDF, which shows them", async () => {
  // There is no way to take a file away here: the same one is written each time.
  const target = "/tmp/ultrareader-test-marked.pdf";
  const app = await open("./App.tsx", { ...reading, modules: picking("book.pdf", { "ultra-reader-native": { "Pdf.pickTarget": () => target } }) });
  await app.press("选择文件");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("mod+a");
  await app.waitFor("id:selection-bar");
  await app.press("用绿色高亮");
  await app.waitFor("id:highlight");
  await app.press("笔记");
  await app.press("导出笔记…");
  await app.chooseMenuItem("另存为带批注的 PDF…");
  await app.waitFor("text:已保存带批注的 PDF");
  const size = async (path: string) => (JSON.parse(await Pdf.stamp(path)) as [number, number])[1];
  expect(await size(target)).toBeGreaterThan(await size(fixturePath("book.pdf")));
  expect(JSON.parse(await Pdf.open(target, "")).pages.length).toBe(6);
});
