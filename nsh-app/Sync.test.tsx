import { expect, open } from "nsh/test";
import { headless, picking } from "./src/test-support";
import { joinLibrary, library } from "./src/library";
import { noteChanges, toJoin } from "./src/sync";
import type { Changes, Items } from "./src/sync";

const NONE: Changes = { known: {}, times: {}, gone: {} };
const mark = (note: string, createdAt = 1) => ({ id: "a", page: 1, rects: [], note, createdAt });

/** A computer with items of its own, which reads what another one wrote. */
function computer() {
  let changes = NONE;
  const items: Items = {};
  return {
    items,
    look: (now: number) => { changes = noteChanges(changes, items, now); },
    file: () => ({ items: { ...items }, times: changes.times, gone: changes.gone }),
    take(other: { items: Items; times: Record<string, number>; gone: Record<string, number> }) {
      const join = toJoin(changes, items, other);
      ({ changes } = join);
      Object.assign(items, join.put);
      join.drop.forEach((key) => delete items[key]);
      return Object.keys(join.put).length + join.drop.length;
    },
  };
}

headless("what changed last counts, on whichever computer", async () => {
  const [desk, lap] = [computer(), computer()];
  desk.items["h:x:a"] = mark("one", 5);
  desk.look(10);
  lap.look(11);
  expect(lap.take(desk.file())).toBe(1);
  expect(lap.take(desk.file())).toBe(0);
  // A note is rewritten on one, and the old one on the other does not win.
  lap.items["h:x:a"] = mark("two", 5);
  lap.look(20);
  desk.look(21);
  expect(desk.take(lap.file())).toBe(1);
  expect(lap.take(desk.file())).toBe(0);
  expect((desk.items["h:x:a"] as { note: string }).note).toBe("two");
  // It is deleted on one, and does not come back from the other.
  delete desk.items["h:x:a"];
  desk.look(30);
  expect(desk.take(lap.file())).toBe(0);
  lap.look(31);
  expect(lap.take(desk.file())).toBe(1);
  expect(Object.keys(lap.items)).toEqual([]);
  lap.look(32);
  expect(desk.take(lap.file())).toBe(0);
  // Made anew, it is there again on both.
  desk.items["h:x:a"] = mark("three", 40);
  desk.look(40);
  expect(lap.take(desk.file())).toBe(1);
});

headless("a clock that is ahead does not beat what was done later", async () => {
  const [desk, lap] = [computer(), computer()];
  desk.items["h:x:a"] = mark("one", 5);
  desk.look(10);
  desk.items["h:x:a"] = mark("two", 5);
  desk.look(1000);
  lap.take(desk.file());
  lap.look(500);
  // The other clock says 501, and the note is rewritten after the one of 1000.
  lap.items["h:x:a"] = mark("three", 5);
  lap.look(501);
  expect(desk.take(lap.file())).toBe(1);
  delete desk.items["h:x:a"];
  desk.look(400);
  expect(lap.take(desk.file())).toBe(1);
  expect(Object.keys(lap.items)).toEqual([]);
});

headless("a word that made room for others is not deleted elsewhere, and a bookmark is renamed", async () => {
  const word = (at: number) => ({ word: "tide", book: "Sea", at });
  const before = noteChanges(NONE, { "w:tide": word(1), "b:x:3": { page: 3, title: "Page 4", createdAt: 1 } }, 10);
  const after = noteChanges(before, { "b:x:3": { page: 3, title: "The storm", createdAt: 1 } }, 20, (key) => key.startsWith("w:"));
  expect(after.gone).toEqual({});
  expect(after.times).toEqual({ "b:x:3": 20 });
});

headless("another layout of a book changes nothing", async () => {
  const item = { id: "a", page: 3, rects: [{ x: 0, y: 0, width: 1, height: 1 }], note: "", from: "1", to: "2", createdAt: 1 };
  const before = noteChanges(NONE, { "h:x:a": item }, 10);
  const after = noteChanges(before, { "h:x:a": { to: "2", createdAt: 1, from: "1", note: "", id: "a", page: 9, rects: [] } }, 20);
  expect(after.times["h:x:a"]).toBe(1);
});

headless("progress, notes and words come from another computer, and go there", async () => {
  const written: string[] = [];
  let others: unknown[] = [];
  const native = {
    "Pdf.pickFolder": () => "/sync",
    "Records.others": () => JSON.stringify(others.map((other) => JSON.stringify(other))),
    "Records.write": (_folder: string, _name: string, text: string) => { written.push(text); },
  };
  const modules = picking("book.pdf", { "ultra-reader-native": native });
  const app = await open("./App.tsx", { width: 1200, height: 800, platform: "linux", locale: "zh-CN", modules });
  await app.press("选择文件");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("mod+d");
  await app.waitUntil(() => (app.storage().library ?? "").includes("book.pdf"));
  await app.keyboard.press("mod+,");
  await app.press("id:settings-records");
  await app.press("选择同步文件夹…");
  await app.waitUntil(() => written.length === 1);
  const file = JSON.parse(written[0]) as { device: string; items: Record<string, { document: string }>; library: { id: string; path: string; readAt: number }[] };
  expect(file.library[0].path).toBe("");
  const [bookmark] = Object.values(file.items);
  const { document } = bookmark;
  // The other computer took the bookmark away, marked some text and is on page 5.
  const later = Date.now() + 60_000;
  const highlight = { id: "other", page: 0, rects: [{ x: 0.1, y: 0.1, width: 0.5, height: 0.02 }], text: "a text", color: "green", style: "mark", note: "从那边来", createdAt: later, document };
  others = [{
    ...file, device: "ffffffffffffffff", made: later, items: { [`h:${document}:other`]: highlight, "w:lamp": { word: "lamp", book: "A Book", at: later } },
    times: { [`h:${document}:other`]: later, "w:lamp": later }, gone: { [Object.keys(file.items)[0]]: later },
    library: [{ ...file.library[0], page: 5, readAt: later, placeAt: later }], stats: { days: { "2026-01-02": { seconds: 600, pages: 9 } }, documents: {} },
  }];
  await app.press("立即同步");
  await app.waitUntil(() => (app.storage().notes ?? "").includes("从那边来"));
  const notes = () => Object.values(JSON.parse(app.storage().notes ?? "{}") as Record<string, { bookmarks: unknown[]; highlights: unknown[] }>)[0];
  expect([notes().bookmarks.length, notes().highlights.length]).toEqual([0, 1]);
  await app.waitUntil(() => (app.storage().dictionaries ?? "").includes("lamp"));
  await app.press("跳过去");
  await app.waitFor("第 5 页，共 6 页");
  await app.press("停止同步");
  await app.waitFor("选择同步文件夹…");
});

headless("opening a book is not reading on, and one broken item does not stop the others", async () => {
  const written: string[] = [];
  let others: unknown[] = [];
  const modules = picking("book.pdf", { "ultra-reader-native": {
    "Records.others": () => JSON.stringify(others.map((other) => JSON.stringify(other))),
    "Records.write": (_folder: string, _name: string, text: string) => { written.push(text); },
  } });
  const first = await open("./App.tsx", { width: 1200, height: 800, platform: "linux", locale: "zh-CN", modules });
  await first.press("选择文件");
  await first.waitUntil(() => (first.storage().library ?? "").includes("book.pdf"));
  const [book] = JSON.parse(first.storage().library) as { id: string; readAt: number }[];
  const DAY = 24 * 60 * 60 * 1000;
  const [then, now] = [Date.now() - DAY, Date.now()];
  // It was at page 2 here two days ago, and the other computer went on to page 5 since then.
  const own = { ...book, page: 2, readAt: then - DAY, placeAt: then - DAY };
  const note = (id: string, more: object) => ({ id, page: 0, rects: [{ x: 0.1, y: 0.1, width: 0.5, height: 0.02 }], text: "a text", color: "green", style: "mark", note: "", createdAt: then, document: book.id, ...more });
  others = [{
    format: "ultrareader-sync", version: 1, device: "ffffffffffffffff", made: now, gone: {},
    items: { [`h:${book.id}:a`]: note("a", { note: "ganz" }), [`h:${book.id}:b`]: null, [`h:${book.id}:c`]: note("c", { rects: "none" }), "w:x": 4, [`h:${book.id}:d`]: note("d", { note: "zu spät" }) },
    times: { [`h:${book.id}:a`]: then, [`h:${book.id}:b`]: then, [`h:${book.id}:c`]: then, "w:x": then, [`h:${book.id}:d`]: 1e300 },
    library: [{ ...own, page: 5, readAt: then, placeAt: then, path: "" }, { ...own, id: "gone", title: "Forgotten", readAt: then, placeAt: then, path: "" }, 7], stats: null,
  }];
  const app = await open("./App.tsx", {
    width: 1200, height: 800, platform: "linux", locale: "zh-CN", modules,
    storage: { library: JSON.stringify([own]), forgotten: JSON.stringify({ gone: then + 1 }), sync: JSON.stringify({ folder: "/sync", device: "0123456789abcdef" }), reading: JSON.stringify({ reopenLast: false }) },
  });
  await app.waitUntil(() => written.length > 0);
  await app.waitUntil(() => (app.storage().notes ?? "").includes("ganz"));
  expect(app.storage().notes).not.toContain("zu spät");
  expect((JSON.parse(app.storage().library) as { id: string; page: number }[]).map(({ id, page }) => [id === book.id, page].join())).toEqual(["true,5"]);
  await app.press("选择文件");
  await app.waitFor("第 5 页，共 6 页");
  await app.waitUntil(() => (JSON.parse(app.storage().library) as { readAt: number }[])[0].readAt >= now);
  // It was only opened: were the other one further on by now, that would count.
  expect((JSON.parse(app.storage().library) as { placeAt: number }[])[0].placeAt).toBe(then);
  await app.keyboard.press("pagedown");
  await app.waitUntil(() => (JSON.parse(app.storage().library) as { placeAt: number }[])[0].placeAt >= now);
});

headless("a backup brings the layout of a book back, but not over one that is there", async () => {
  const book = { id: "a", title: "A", path: "/a.epub", page: 3, pageCount: 9, zoom: 1, rotation: 0, position: 0, readAt: 9 };
  library.set([book]);
  joinLibrary([{ ...book, page: 2, readAt: 5, typeset: { fontSize: 20 } }]);
  expect([library()[0].page, library()[0].typeset?.fontSize]).toEqual([3, 20]);
  joinLibrary([{ ...book, readAt: 5, typeset: { fontSize: 9 } }]);
  expect(library()[0].typeset?.fontSize).toBe(20);
});
