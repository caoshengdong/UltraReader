import { expect, open } from "nsh/test";
import type { App } from "nsh/test";
import { fakeCamera, fixtureUri, headless, openDocument, openFixture } from "./src/test-support";
import { TOP_BAR_HEIGHT } from "./src/parts";

const box = (app: App, label: string) => {
  const found = app.layout(label);
  if (!found)
    throw new Error(`缺少“${label}”`);
  return { ...found, right: found.x + found.width, centre: found.x + found.width / 2, middle: found.y + found.height / 2 };
};
const near = (one: number, other: number, what: string) => {
  if (Math.abs(one - other) > 1)
    throw new Error(`${what}：${one} 与 ${other} 不齐`);
};

headless("the toolbar's middle is the window's, beside the system's window buttons too", async () => {
  for (const platform of ["linux", "macos"] as const) {
    const app = await openFixture("book.pdf", { platform });
    await app.waitFor("第 1 页，共 6 页");
    near((box(app, "上一页").x + box(app, "双页（封面单独一页）").right) / 2, 600, `${platform} 工具栏中间`);
    for (const label of ["书架", "上一页", "当前页码", "放大", "单页", "搜索", "朗读", "开启手势", "阅读设置"])
      near(box(app, label).middle, (TOP_BAR_HEIGHT - 1) / 2, `${platform} ${label}`);
  }
});

headless("a bar over the page is in the middle of the page, beside the sidebar too", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  if (app.layout("id:page-scroll-1") && app.count("页面") === 0)
    await app.keyboard.press("mod+t");
  await app.waitUntil(() => box(app, "第 1 页").centre > 610);
  const page = () => box(app, "第 1 页").centre;
  await app.keyboard.press("w");
  await app.waitFor("id:draw-bar");
  near(box(app, "id:draw-bar").centre, page(), "手写");
  await app.keyboard.press("escape");
  await app.keyboard.press("x");
  await app.waitFor("id:capture-prompt");
  near(box(app, "id:capture-prompt").centre, page(), "截图");
  await app.keyboard.press("escape");
  await app.keyboard.press("m");
  await app.waitFor("id:mark-prompt");
  near(box(app, "id:mark-prompt").centre, page(), "书签");
});

headless("the gesture page has a bar of the same height", async () => {
  const app = await openDocument({ modules: fakeCamera().modules });
  await app.keyboard.press("g");
  await app.waitFor("text:手势控制");
  near(box(app, "text:手势控制").middle, (TOP_BAR_HEIGHT - 1) / 2, "标题");
  near(box(app, "返回阅读").middle, (TOP_BAR_HEIGHT - 1) / 2, "返回");
});

headless("the books of the shelf are below its title, and their rows end where it ends", async () => {
  const item = (id: string) => ({ id, title: `Book ${id}`, path: `/gone/${id}.pdf`, page: 1, pageCount: 9, zoom: 1, rotation: 0, readAt: 5 });
  const app = await open("./App.tsx", {
    width: 1200, height: 800, platform: "linux", locale: "zh-CN",
    storage: { library: JSON.stringify(["1", "2", "3", "4", "5", "6", "7", "8", "9"].map(item)) },
  });
  await app.waitFor("id:shelf");
  await app.press("全部");
  await app.waitFor("排序");
  near(box(app, "排序").middle, box(app, "id:shelf-title").middle, "排序");
  near(box(app, "打开 Book 1").x, box(app, "id:shelf-title").x, "第一本书");
  // The last book of a full row ends where the heading does.
  const ends = ["1", "2", "3", "4", "5", "6"].map((id) => box(app, `打开 Book ${id}`).right);
  expect(Math.abs(Math.max(...ends) - box(app, "更多书架操作").right)).toBeLessThanOrEqual(6);
});

headless("the days in the statistics take the whole width", async () => {
  const today = new Date();
  const key = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, "0")}-${String(today.getDate()).padStart(2, "0")}`;
  const app = await openFixture("book.pdf", {
    storage: { stats: JSON.stringify({ days: { [key]: { seconds: 12_000, pages: 40 } }, documents: {} }) },
  });
  await app.waitFor("第 1 页，共 6 页");
  await app.press("id:status-line");
  await app.waitFor("id:days-read");
  const [all, days] = [box(app, "id:stats"), box(app, "id:days-read")];
  near(days.x, all.x, "左边");
  near(days.right, all.right, "右边");
  // Three hours and twenty minutes, short enough for its box.
  await app.waitFor("text:3.3 小时");
});

headless("the small pages show the current one after another document is shown", async () => {
  const app = await openFixture("book.pdf", { height: 600 });
  await app.waitFor("第 1 页，共 6 页");
  const shown = (page: number) => {
    const small = app.layout(`跳到第 ${page} 页`);
    return small !== null && small.y > 0 && small.y + small.height < 600;
  };
  await app.waitUntil(() => shown(1));
  await app.keyboard.press("end");
  await app.waitUntil(() => shown(6) && !shown(1));
  await app.dropFiles("id:app", [fixtureUri("books/sample.epub")]);
  await app.waitUntil(() => app.count("id:document-tabs") === 1 && shown(1));
  await app.keyboard.press("ctrl+tab");
  await app.waitUntil(() => shown(6) && !shown(1));
});

headless("a narrow window has its page buttons in the middle and shows the small pages whole", async () => {
  const app = await openFixture("book.pdf", { width: 700, height: 720 });
  await app.waitFor("第 1 页，共 6 页");
  near((box(app, "上一页").x + box(app, "下一页").right) / 2, 350, "翻页按钮");
  await app.waitFor("跳到第 1 页");
  const small = box(app, "跳到第 1 页");
  const tabs = box(app, "目录");
  expect(small.y).toBeGreaterThanOrEqual(tabs.y + tabs.height);
  expect(small.y + small.height).toBeLessThanOrEqual(box(app, "id:status-line").y);
});

headless("over a book the toolbar leaves with the pointer and comes back with it", async () => {
  const app = await openFixture("books/sample.epub");
  await app.waitFor("第 1 页");
  await app.hover("第 1 页");
  await app.wait(1300);
  // Its buttons are still there for the keyboard and for screen readers.
  expect(app.count("主题与版式")).toBe(1);
  await app.hover("主题与版式");
  await app.press("主题与版式");
  await app.waitFor("id:appearance");
  await app.press("外观：书页");
  await app.waitUntil(() => JSON.parse(app.storage().reading ?? "{}").pageColors === "sepia");
  await app.press("看书时收起工具栏");
  await app.waitUntil(() => JSON.parse(app.storage().reading ?? "{}").calmBars === false);
  await app.keyboard.press("escape");
  await app.waitUntil(() => app.count("id:appearance") === 0);
});

headless("the page of a book is seen whole, with the player below it too", async () => {
  const modules = { "ultra-reader-native": { "Speech.voices": () => "[]", "Speech.speak": () => false, "Speech.stop": () => undefined } };
  const app = await openFixture("books/sample.epub", { modules });
  await app.waitFor("第 1 页");
  const bottom = () => {
    // The first page has a picture alone: the reading starts on the next.
    const page = box(app, app.count("第 1 页") > 0 ? "第 1 页" : "第 2 页");
    return page.y + page.height;
  };
  expect(bottom()).toBeLessThanOrEqual(800);
  await app.keyboard.press("s");
  await app.waitFor("id:speech-bar");
  await app.waitUntil(() => bottom() <= box(app, "id:speech-bar").y + 1);
  near(box(app, "继续朗读").middle, box(app, "id:speech-bar").middle, "播放按钮");
  near(box(app, "继续朗读").centre, 600, "播放按钮在中间");
});

headless("what is at the foot of the library's sidebar stays in it in every language", async () => {
  const book = { id: "1", title: "Book", path: "/gone/1.pdf", page: 1, pageCount: 9, zoom: 1, rotation: 0, readAt: 5 };
  for (const [language, choose, settings] of [["fr", "Choisir un fichier", "Réglages de lecture"], ["ja", "ファイルを選択", "閲覧設定"], ["ru", "Выбрать файл", "Настройки чтения"], ["id", "Pilih berkas", "Pengaturan membaca"]]) {
    const app = await open("./App.tsx", { width: 1200, height: 800, platform: "linux", storage: { language, library: JSON.stringify([book]) } });
    await app.waitFor("id:shelf-places");
    const side = box(app, "id:shelf-places");
    if (box(app, settings).right > side.right - 8 || box(app, choose).right > box(app, settings).x)
      throw new Error(`${language}：侧栏底部放不下`);
  }
});
