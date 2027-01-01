import { expect, open } from "nsh/test";
import { Pdf } from "ultra-reader-native";
import { entryAt } from "./src/links";
import { formatBytes, paperSize, pdfDate } from "./src/info";
import { fixturePath, headless, picking } from "./src/test-support";

const reading = { width: 1200, height: 800, platform: "linux", locale: "zh-CN" } as const;
const storage = (app: { storage(): Record<string, string> }, key: string) => JSON.parse(app.storage()[key] ?? "null");

/** Opens a document that says more of itself than its file does. */
const saying = (name: string, more: object) => picking(name, { "ultra-reader-native": {
  "Pdf.open": async (path: string, password: string, typeset: string) => JSON.stringify({ ...JSON.parse(await Pdf.open(path, password, typeset)), ...more }),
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
  await app.keyboard.press("mod+.");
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
    "Pdf.open": (path: string, password: string, typeset: string) => Pdf.open(written ? fixturePath("two-pages.pdf") : path, password, typeset),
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
  await app.waitFor("目录");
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
  expect(JSON.parse(await Pdf.open(target, "", "")).pages.length).toBe(6);
});

headless("the records are written into a file and joined to those of another computer", async () => {
  let written = "";
  const native = { "ultra-reader-native": { "Pdf.save": (_title: string, _name: string, _kind: string, _extension: string, text: string) => {
    written = text;
    return "/tmp/backup.json";
  } } };
  const app = await open("./App.tsx", { ...reading, modules: picking("book.pdf", native) });
  await app.press("选择文件");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("pagedown");
  await app.waitFor("第 2 页，共 6 页");
  await app.keyboard.press("mod+d");
  await app.waitUntil(() => (app.storage().notes ?? "").includes('"page":1'));
  await app.press("设置");
  await app.press("id:settings-records");
  await app.press("备份阅读记录");
  await app.waitUntil(() => written !== "");
  const other = JSON.parse(written) as { format: string; kept: Record<string, string> };
  expect(other.format).toBe("ultrareader-backup");
  other.kept.dictionaries = JSON.stringify({ folders: ["/words"], words: [{ word: "Tide", book: "Sea", at: 5 }, { word: "moon", book: "Sea", at: 9 }, { word: 3 }] });
  other.kept.forms = JSON.stringify({ form: { "0:2": { text: "Ada" }, bad: 1 }, broken: null });
  other.kept.catalogs = JSON.stringify({ folder: "/there", sources: [{ name: "Mine", url: "http://127.0.0.1:8080/opds" }, { name: "Bad", url: "file:///etc" }] });
  written = JSON.stringify(other);

  // On the other computer the same book has a bookmark of its own, and is further on.
  const [book] = JSON.parse(other.kept.library ?? app.storage().library) as { id: string; page: number; readAt: number }[];
  const again = await open("./App.tsx", {
    ...reading, storage: {
      library: JSON.stringify([{ ...book, page: 5, readAt: book.readAt + 1000 }]),
      notes: JSON.stringify({ [book.id]: { bookmarks: [{ page: 3, title: "Mine", createdAt: 1 }], highlights: [], crop: false } }),
      theme: "dark",
      dictionaries: JSON.stringify({ folders: ["/own"], words: [{ word: "tide", book: "Moon", at: 7 }] }),
    },
    modules: picking("book.pdf", { "ultra-reader-native": { "Pdf.pickText": () => written } }),
  });
  await again.waitFor("选择文件");
  await again.press("设置");
  await again.press("id:settings-records");
  await again.press("恢复阅读记录");
  await again.waitFor("text:已恢复阅读记录");
  const joined = Object.values(storage(again, "notes"))[0] as { bookmarks: { page: number }[] };
  expect(joined.bookmarks.map(({ page }) => page).join()).toBe("1,3");
  expect(storage(again, "library")[0].page).toBe(5);
  expect(again.storage().theme).toBe("dark");
  const words = JSON.parse(again.storage().dictionaries) as { folders: string[]; words: { word: string }[] };
  expect([words.folders.join(), words.words.map(({ word }) => word).join()]).toEqual(["/own", "moon,tide"]);
  expect(JSON.parse(again.storage().forms).form).toEqual({ "0:2": { text: "Ada" } });
  const catalogs = JSON.parse(again.storage().catalogs) as { folder: string; sources: { name: string }[] };
  expect([catalogs.folder, catalogs.sources.map(({ name }) => name).join()]).toEqual(["", "Project Gutenberg,Mine"]);
});

headless("a file that is no backup changes nothing", async () => {
  const app = await open("./App.tsx", { ...reading, modules: picking("", { "ultra-reader-native": { "Pdf.pickText": () => "[1, 2]" } }) });
  await app.waitFor("选择文件");
  await app.press("设置");
  await app.press("id:settings-records");
  await app.press("恢复阅读记录");
  await app.waitFor("text:这不是 UltraReader 的备份文件");
});

headless("pale text is made darker, and the file is shown in its folder", async () => {
  const outside: unknown[][] = [];
  const app = await open("./App.tsx", {
    ...reading, modules: picking("book.pdf", { "ultra-reader-native": { "Pdf.openOutside": (...parts: unknown[]) => { outside.push(parts); } } }),
  });
  await app.press("选择文件");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("mod+.");
  await app.press("强");
  await app.waitUntil(() => JSON.parse(app.storage().reading ?? "{}").ink === 3);
  await app.keyboard.press("escape");
  await app.keyboard.press("i");
  await app.press("在文件夹中显示");
  await app.waitUntil(() => outside.length === 1);
  expect(outside[0]).toEqual([fixturePath("book.pdf"), true]);
});

headless("a PDF without an outline gets one from its headings", async () => {
  const app = await open("./App.tsx", { ...reading, modules: picking("two-pages.pdf", { "ultra-reader-native": {
    "Pdf.headings": () => JSON.stringify([{ title: "1 Beginning", page: 0, depth: 0 }, { title: "2 End", page: 1, depth: 0 }]),
  } }) });
  await app.press("选择文件");
  await app.waitFor("第 1 页，共 2 页");
  await app.waitFor("目录");
  await app.press("目录");
  await app.waitFor("text:根据标题自动生成，可能不完整。");
  await app.press("目录：2 End");
  await app.waitFor("第 2 页，共 2 页");
});

headless("a part of a page is framed and taken as a picture", async () => {
  const taken: number[][] = [];
  const app = await open("./App.tsx", { ...reading, modules: picking("book.pdf", { "ultra-reader-native": {
    "Pdf.capture": async (...parts: [number, number, number, number, number, number, number]) => {
      taken.push(parts);
      return Pdf.capture(...parts);
    },
  } }) });
  await app.press("选择文件");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("x");
  await app.waitFor("id:capture-prompt");
  await app.keyboard.press("escape");
  await app.waitUntil(() => app.count("id:capture-prompt") === 0);
  await app.keyboard.press("x");
  await app.drag("id:page-text-1", { x: -150, y: -120 });
  await app.waitFor("text:图片已复制");
  const [page, x, y, width, height] = taken[0] ?? [];
  expect(page).toBe(0);
  expect(x > 0 && y > 0 && width > 0.1 && height > 0.05 && x + width < 1 && y + height < 1).toBe(true);
  // The text under the frame was not selected.
  expect(app.count("id:selection")).toBe(0);
});

headless("the text of a PDF is set anew, and its pages come back at the same place", async () => {
  const app = await open("./App.tsx", { ...reading, modules: picking("book.pdf") });
  await app.press("选择文件");
  await app.waitFor("第 1 页，共 6 页");
  for (let page = 2; page <= 4; ++page)
    await app.keyboard.press("right");
  await app.waitFor("第 4 页，共 6 页");
  await app.keyboard.press("t");
  await app.waitUntil(() => app.count("第 4 页，共 6 页") === 0);
  // The one tab stays, and the text can be made larger.
  expect(app.count("关闭 几何之美")).toBeLessThan(2);
  await app.keyboard.press("mod+.");
  await app.waitFor("text:排版");
  // How it is laid out is kept while the pages are shown.
  await app.press("只用于这份文档");
  await app.press("增大字号");
  const own = () => JSON.parse(app.storage().library ?? "[]")[0]?.typeset?.fontSize;
  await app.waitUntil(() => own() > 0);
  await app.press("关闭阅读设置");
  await app.keyboard.press("t");
  await app.waitFor("第 4 页，共 6 页");
  await app.press("下一页");
  await app.wait(700);
  expect(own()).toBeGreaterThan(0);
  await app.press("上一页");
});

headless("a PDF is given to the printer as it is wanted", async () => {
  const jobs: { path: string; wanted: Record<string, unknown>; marks: string }[] = [];
  let refused = true;
  const app = await open("./App.tsx", { ...reading, modules: picking("book.pdf", { "ultra-reader-native": {
    "Pdf.printers": () => JSON.stringify([{ name: "Home", default: false }, { name: "Front_Office", default: true }]),
    // A test never prints.
    "Pdf.print": (path: string, _title: string, wanted: string, marks: string) => {
      if (refused)
        throw new Error("页码范围不对，例如 1-3,8");
      jobs.push({ path, wanted: JSON.parse(wanted) as Record<string, unknown>, marks });
    },
  } }) });
  await app.press("选择文件");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("mod+p");
  await app.waitFor("text:Front Office");
  await app.press("指定");
  await app.press("id:print >> 多一份");
  await app.press("开始打印");
  await app.waitFor("id:print-problem");
  expect(jobs.length).toBe(0);
  await app.type("要打印的页码", "2-3，5");
  await app.press("双面，长边翻页");
  await app.press("开始打印");
  await app.waitFor("text:页码范围不对，例如 1-3,8");
  refused = false;
  await app.press("开始打印");
  await app.waitFor("text:已交给打印机");
  expect(jobs[0]?.wanted).toEqual({ printer: "Front_Office", copies: 2, sides: "long", gray: false, pages: "2-3,5" });
  expect(jobs[0]?.marks).toBe("");
  expect(app.count("id:print")).toBe(0);
});

headless("an entry of a bibliography is found below where a link leads", async () => {
  const line = (text: string, y: number, x = 0.1) => ({ text, rects: [{ x, y, width: 0.35, height: 0.015 }] });
  const parts = [line("References", 0.1), line("[1] A. Ada.", 0.14), line("On engines. Journal, 1843.", 0.16), line("[2] B. Boole.", 0.2), line("Laws of thought.", 0.22), line("[9] In the other column.", 0.2, 0.55)];
  expect(entryAt(parts, 0, 0.135)).toBe("A. Ada. On engines. Journal, 1843.");
  expect(entryAt(parts, 0.1, 0.2)).toBe("B. Boole. Laws of thought.");
  expect(entryAt(parts, 0.55, 0.2)).toBe("In the other column.");
  expect(entryAt([line("Plain words 3.5 and more", 0.3)], 0, 0.3)).toBe("");
  expect(entryAt([], 0, 0.3)).toBe("");
  expect(entryAt([line("12. Twelfth 1999. A 13 inch thing. 13. Next", 0.3)], 0, 0.3)).toBe("Twelfth 1999. A 13 inch thing.");
});

headless("the LaTeX source of a place opens in the reader's editor", async () => {
  const asked: unknown[][] = [];
  let answer = async () => "main.tex:12";
  const modules = saying("book.pdf", { source: true });
  const native = { ...modules?.["ultra-reader-native"], "Pdf.editSource": (...values: unknown[]) => {
    asked.push(values);
    return answer();
  } };
  const app = await open("./App.tsx", { ...reading, modules: { ...modules, "ultra-reader-native": native }, storage: { reading: JSON.stringify({ sourceEditor: "code -g {file}:{line}" }) } });
  await app.press("选择文件");
  await app.waitFor("id:page-text-1");
  await app.wait(300);
  await app.hover("id:page-text-1");
  await app.rightClick("id:page-text-1");
  await app.chooseMenuItem("打开这里的 LaTeX 源文件");
  await app.wait(200);
  expect(asked.length).toBe(1);
  expect(asked[0].slice(1, 2)).toEqual([0]);
  expect(asked[0][4]).toBe("code -g {file}:{line}");
  expect(Math.abs((asked[0][2] as number) - 0.5) < 0.05 && Math.abs((asked[0][3] as number) - 0.5) < 0.05).toBe(true);
  await app.waitFor("main.tex:12");
  answer = async () => { throw new Error("找不到源文件"); };
  await app.rightClick("id:page-text-1");
  await app.chooseMenuItem("打开这里的 LaTeX 源文件");
  await app.waitFor("找不到源文件");
});
