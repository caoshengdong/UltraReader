import { expect, open, test } from "nsh/test";
import { fixtureUri, headless, onPlatform, openDocument, PAGE_ONE, PAGE_TWO, saveScreenshot } from "./src/test-support";

test("shows a clear empty state", async () => {
  if (onPlatform)
    return;
  const app = await open("./App.tsx", { width: 1200, height: 800, platform: "linux", locale: "zh-CN" });
  expect(app.texts()).toContain("选择一本书或一份文档开始阅读");
  expect(app.count("下一页")).toBe(0);
  await saveScreenshot(app, "empty");
});

test("opens, navigates and rotates a real PDF", async () => {
  const app = await openDocument();
  await app.keyboard.press("mod+.");
  await app.press("整页");
  const viewport = app.layout("id:single-page-viewport");
  const fittedPage = app.layout("第 1 页");
  if (!viewport || !fittedPage)
    throw new Error("单页视口或页面未显示");
  const horizontalDifference = Math.abs(
    fittedPage.x - viewport.x - (viewport.width - fittedPage.width) / 2,
  );
  const verticalDifference = Math.abs(
    fittedPage.y - viewport.y - (viewport.height - fittedPage.height) / 2,
  );
  expect(horizontalDifference).toBeLessThanOrEqual(1);
  expect(verticalDifference).toBeLessThanOrEqual(1);
  await saveScreenshot(app, "settings");
  await app.press("自动");
  await app.press("关闭阅读设置");
  expect(app.count("关闭阅读设置")).toBe(0);
  await saveScreenshot(app, "reader");

  await app.press("跳到第 2 页");
  await app.waitFor(PAGE_TWO);
  await app.press("跳到第 1 页");
  await app.waitFor(PAGE_ONE);
  await app.keyboard.press("down");
  await app.waitFor(PAGE_TWO);
  await app.keyboard.press("up");
  await app.waitFor(PAGE_ONE);
  await app.keyboard.press("right");
  await app.waitFor(PAGE_TWO);
  await app.keyboard.press("left");
  await app.waitFor(PAGE_ONE);
  await app.keyboard.press("mod+t");
  await app.scroll("第 1 页", 240);
  await app.keyboard.press("mod+t");
  await app.press("下一页");
  await app.waitFor(PAGE_TWO);
  await app.keyboard.press("mod+.");
  await app.press("页面顺时针旋转");
  await app.press("页高");
  await app.press("连续滚动");
  await app.press("逐页翻阅");
  await app.press("窗口逆时针旋转");
  expect(app.texts()).toContain("窗口与界面旋转 · 270°");
  await saveScreenshot(app, "settings-rotated");
  await app.keyboard.press("escape");
  expect(app.count("关闭阅读设置")).toBe(0);
  await saveScreenshot(app, "reader-rotated");
});

test("typing a page number goes there when it is submitted", async () => {
  const app = await openDocument();
  await app.clear("当前页码");
  await app.type("当前页码", "2");
  await app.submit("当前页码");
  await app.waitFor(PAGE_TWO);
});

test("a page wider than the window can be scrolled sideways", async () => {
  const app = await openDocument();
  expect(app.count("id:page-scroll-1")).toBe(0);
  for (let step = 0; step < 8; ++step)
    await app.press("放大");
  await app.waitFor("id:page-scroll-1");
  const viewport = app.layout("id:single-page-viewport");
  const page = app.layout("第 1 页");
  if (!viewport || !page)
    throw new Error("单页视口或页面未显示");
  expect(page.width).toBeGreaterThan(viewport.width);
  expect(Math.abs(page.x - viewport.x)).toBeLessThanOrEqual(1);
  await app.scroll("id:page-scroll-1", 5000);
  const scrolled = app.layout("第 1 页");
  expect(Math.abs((scrolled?.x ?? 0) + page.width - viewport.x - viewport.width)).toBeLessThanOrEqual(1);
});

headless("the start and error screens are centred", async () => {
  const app = await open("./App.tsx", { width: 1000, height: 700, platform: "linux", locale: "zh-CN" });
  const expectCentred = (label: string) => {
    const box = app.layout(label);
    if (!box)
      throw new Error(`缺少“${label}”`);
    expect(Math.abs(box.x + box.width / 2 - 500)).toBeLessThanOrEqual(1);
  };
  await app.waitFor("选择文件");
  expectCentred("text:选择一本书或一份文档开始阅读");
  expectCentred("选择文件");
  await app.dropFiles("id:app", [fixtureUri("missing.pdf")]);
  await app.waitFor("text:无法打开文件");
  expectCentred("重新选择…");
});

test("a narrow window keeps every main action", async () => {
  // A real window opens at the app's own size.
  if (onPlatform)
    return;
  const app = await openDocument({ width: 640, height: 480 });
  for (const label of ["上一页", "下一页", "开启手势", "打开文件…", "设置"]) {
    const button = app.layout(label);
    if (!button)
      throw new Error(`窄窗口中缺少“${label}”`);
    expect(button.x).toBeGreaterThanOrEqual(0);
    expect(button.x + button.width).toBeLessThanOrEqual(640);
  }
  await saveScreenshot(app, "narrow");
});

test("fit modes include screen rotation and viewport limits", async () => {
  const app = await open("./App.tsx", { width: 800, height: 600, platform: "linux", locale: "zh-CN" });
  const store = await import("./src/store");
  store.readerSize.set({ width: 800, height: 600 });
  store.fitMode.set("auto");
  store.showSidebar.set(true);
  store.rotation.set(90);
  store.screenRotation.set(0);
  const sideways = store.pageDimensions({ width: 400, height: 600 });
  expect(sideways.width).toBeGreaterThan(sideways.height);
  store.rotation.set(0);
  store.screenRotation.set(90);
  const upright = store.pageDimensions({ width: 400, height: 600 });
  expect(upright.height).toBeGreaterThan(upright.width);
  store.rotation.set(90);
  store.fitMode.set("width");
  const fitted = store.pageDimensions({ width: 400, height: 600 });
  expect(fitted.width).toBe(552);
  store.rotation.set(0);
  store.fitMode.set("auto");
  const withPreview = store.pageDimensions({ width: 400, height: 600 });
  expect(withPreview.height).toBe(572 - store.STATUS_HEIGHT);
  store.showSidebar.set(false);
  const withoutPreview = store.pageDimensions({ width: 400, height: 700 });
  expect(withoutPreview.width).toBe(552);
  expect(withoutPreview.height).toBe(966);
  // A page that would lack only a strip of its height is shown whole.
  const nearly = store.pageDimensions({ width: 400, height: 600 });
  expect(nearly.height).toBe(withPreview.height + 180);
  store.showSidebar.set(true);
  store.screenRotation.set(0);
});
