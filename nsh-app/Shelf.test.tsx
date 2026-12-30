import { expect, open } from "nsh/test";
import { arrange } from "./src/shelf";
import type { ShelfBook } from "./src/shelf";
import { fixturePath, headless } from "./src/test-support";

const folder = () => fixturePath("books").replace(/\/$/, "");

headless("a folder of books is put on the shelf, with titles and covers, and a book is opened from it", async () => {
  const app = await open("./App.tsx", {
    width: 1200, height: 800, platform: "linux", locale: "zh-CN", modules: { "ultra-reader-native": { "Pdf.pickFolder": () => folder() } },
  });
  await app.press("添加放书的文件夹…");
  await app.waitFor("id:shelf");
  // The names of the files give way to the titles in them.
  await app.waitFor("打开 The Lantern Keeper & 守灯人");
  await app.waitFor("text:书架新增 5 本");
  const files = () => JSON.parse(app.storage().shelf ?? "{}").files as { path: string; author: string }[];
  await app.waitUntil(() => files()?.length === 5 && files().some(({ author }) => author !== ""));
  await app.type("搜索书架", "sample.epub");
  await app.waitFor("text:1 本");
  await app.press("更多：The Lantern Keeper & 守灯人");
  await app.chooseMenuItem("收藏");
  await app.press("打开 The Lantern Keeper & 守灯人");
  await app.waitFor("第 1 页");
  await app.waitUntil(() => (app.storage().library ?? "").includes("sample.epub"));
  // From the document back to the shelf, and to the document again.
  await app.keyboard.press("mod+b");
  await app.waitFor("id:shelf");
  await app.press("在读");
  await app.waitFor("打开 The Lantern Keeper & 守灯人");
  await app.press("收藏");
  await app.waitFor("text:1 本");
  // A message is closed before the shelf is.
  await app.waitUntil(() => app.count("text:书架新增 5 本") === 0);
  await app.keyboard.press("escape");
  await app.waitUntil(() => app.count("id:shelf") === 0);
  await app.waitFor("第 1 页");
});

headless("books are searched, filtered and sorted", async () => {
  const book = (title: string, changes: Partial<ShelfBook> = {}): ShelfBook =>
    ({ path: `/books/${title}.pdf`, title, author: "", id: "", page: 0, pageCount: 0, readAt: 0, added: 0, favorite: false, ...changes });
  const all = [
    book("Volume 10", { author: "Knuth" }), book("Volume 2", { author: "Knuth", id: "a", page: 5, pageCount: 10, readAt: 5 }),
    book("Alice", { id: "b", page: 9, pageCount: 9, readAt: 9, added: 3 }), book("红楼梦", { favorite: true, added: 8 }),
  ];
  const titles = (...rest: [string, Parameters<typeof arrange>[2], Parameters<typeof arrange>[3]]) => arrange(all, ...rest).map(({ title }) => title);
  expect(titles("volume knuth", "all", "title")).toEqual(["Volume 2", "Volume 10"]);
  expect(titles("", "reading", "recent")).toEqual(["Volume 2"]);
  expect(titles("", "done", "recent")).toEqual(["Alice"]);
  expect(titles("", "favorite", "recent")).toEqual(["红楼梦"]);
  expect(titles("", "unread", "added")).toEqual(["红楼梦", "Volume 10"]);
  expect(titles("", "all", "recent").slice(0, 2)).toEqual(["Alice", "Volume 2"]);
  expect(titles("", "all", "progress").slice(0, 2)).toEqual(["Alice", "Volume 2"]);
  expect(titles("", "all", "author").slice(0, 2)).toEqual(["Volume 2", "Volume 10"]);
});

headless("words are looked for inside all books, and one is opened where they are", async () => {
  const app = await open("./App.tsx", {
    width: 1200, height: 800, platform: "linux", locale: "zh-CN", modules: { "ultra-reader-native": { "Pdf.pickFolder": () => folder() } },
  });
  await app.press("添加放书的文件夹…");
  await app.waitFor("打开 The Lantern Keeper & 守灯人");
  await app.waitUntil(() => (app.storage().shelf ?? "").includes("Ultra Reader Samples"));
  await app.type("搜索书架", "woven cotton");
  await app.press("在书里搜索“woven cotton”");
  await app.waitFor("id:found-in-all");
  await app.waitUntil(() => app.texts().some((text) => /^\d 本书里有“woven cotton”$/.test(text) && !text.startsWith("0")));
  const place = app.texts().length > 0 ? "打开 The woven cotton that carries oil to the flame." : "";
  await app.press(place);
  await app.waitFor("id:search-bar");
  await app.waitFor("第 4 页");
  await app.waitFor("text:1 / 1");
});
