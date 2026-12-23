import { expect, open, test } from "nsh/test";
import type { App, OpenOptions } from "nsh/test";
import type { GestureSnapshot } from "./src/types";

const TEST_PDF = "JVBERi0xLjQKMSAwIG9iago8PCAvVHlwZSAvQ2F0YWxvZyAvUGFnZXMgMiAwIFIgPj4KZW5kb2JqCjIgMCBvYmoKPDwgL1R5cGUgL1BhZ2VzIC9LaWRzIFszIDAgUiA1IDAgUl0gL0NvdW50IDIgPj4KZW5kb2JqCjMgMCBvYmoKPDwgL1R5cGUgL1BhZ2UgL1BhcmVudCAyIDAgUiAvTWVkaWFCb3ggWzAgMCA0MDAgNjAwXSAvUmVzb3VyY2VzIDw8IC9Gb250IDw8IC9GMSA3IDAgUiA+PiA+PiAvQ29udGVudHMgNCAwIFIgPj4KZW5kb2JqCjQgMCBvYmoKPDwgL0xlbmd0aCA2NyA+PgpzdHJlYW0KQlQgL0YxIDI4IFRmIDcwIDUwMCBUZCAoVUxUUkEgUERGIC0gUEFHRSBPTkUpIFRqIDAgLTUwIFRkIChQREZJVU0pIFRqIEVUCmVuZHN0cmVhbQplbmRvYmoKNSAwIG9iago8PCAvVHlwZSAvUGFnZSAvUGFyZW50IDIgMCBSIC9NZWRpYUJveCBbMCAwIDQwMCA2MDBdIC9SZXNvdXJjZXMgPDwgL0ZvbnQgPDwgL0YxIDcgMCBSID4+ID4+IC9Db250ZW50cyA2IDAgUiA+PgplbmRvYmoKNiAwIG9iago8PCAvTGVuZ3RoIDQ1ID4+CnN0cmVhbQpCVCAvRjEgMjggVGYgNzAgNTAwIFRkIChQQUdFIFRXTykgVGogRVQKZW5kc3RyZWFtCmVuZG9iago3IDAgb2JqCjw8IC9UeXBlIC9Gb250IC9TdWJ0eXBlIC9UeXBlMSAvQmFzZUZvbnQgL0hlbHZldGljYSA+PgplbmRvYmoKeHJlZgowIDgKMDAwMDAwMDAwMCA2NTUzNSBmIAowMDAwMDAwMDA5IDAwMDAwIG4gCjAwMDAwMDAwNTggMDAwMDAgbiAKMDAwMDAwMDEyMSAwMDAwMCBuIAowMDAwMDAwMjQ3IDAwMDAwIG4gCjAwMDAwMDAzNjkgMDAwMDAgbiAKMDAwMDAwMDQ5NSAwMDAwMCBuIAowMDAwMDAwNTg0IDAwMDAwIG4gCnRyYWlsZXIKPDwgL1NpemUgOCAvUm9vdCAxIDAgUiAvSW5mbyA4IDAgUiA+PgpzdGFydHhyZWYKNjU0CiUlRU9GCg==";

const PAGE_ONE = "第 1 页，共 2 页";
const PAGE_TWO = "第 2 页，共 2 页";

async function openDocument(options: OpenOptions = {}) {
  const app = await open("./App.tsx", { width: 1200, height: 800, platform: "linux", ...options });
  if (!onPlatform) {
    app.onPick(() => [{ name: "two-pages.pdf", type: "application/pdf", data: Buffer.from(TEST_PDF, "base64") }]);
    await app.press("选择 PDF 文件");
  }
  await app.waitFor(PAGE_ONE);
  return app;
}

/** An open hand, as the camera would report it. */
const HAND = [
  0.5, 0.95, 0.42, 0.87, 0.35, 0.75, 0.3, 0.64, 0.25, 0.56, 0.41, 0.5, 0.4, 0.33, 0.39, 0.22, 0.38, 0.12,
  0.48, 0.47, 0.48, 0.28, 0.48, 0.15, 0.48, 0.05, 0.55, 0.49, 0.57, 0.31, 0.58, 0.2, 0.59, 0.1,
  0.61, 0.55, 0.65, 0.41, 0.67, 0.32, 0.69, 0.25,
];

/** A camera the test plays. What `next` holds is reported once, the rest until it changes. */
function fakeCamera() {
  const state: GestureSnapshot = {
    event: 0, source: "none", mode: "idle", handVisible: false, handX: 0.5, handY: 0.5, aspect: 4 / 3,
    holdProgress: 0, holdDirection: 0, awaitingSecondPinch: false, turnProgress: 0, scrollDelta: 0,
    zoomDelta: 0, pointerX: 0.5, pointerY: 0.5, landmarks: HAND, status: "正在寻找手", preview: null,
  };
  const camera = {
    state,
    next: null as Partial<GestureSnapshot> | null,
    running: false,
    modules: {
      "ultra-pdf-reader-native": {
        "Gestures.models": JSON.stringify({ palm: "palm.onnx", landmark: "landmark.onnx" }),
        "Gestures.start": () => {
          camera.running = true;
          return true;
        },
        "Gestures.stop": () => {
          camera.running = false;
        },
        "Gestures.rotation": () => undefined,
        "Gestures.sensitivity": () => undefined,
        "Gestures.poll": () => {
          const update = { ...state, ...camera.next };
          camera.next = null;
          return JSON.stringify(update);
        },
      },
    },
  };
  return camera;
}

/** Tests on a real platform open ULTRAPDF_TEST_FILE. Native modules and storage cannot be replaced there. */
const onPlatform = Boolean(process.env.ULTRAPDF_TEST_FILE);

async function saveScreenshot(app: App, name: string) {
  if (onPlatform && process.env.ULTRAPDF_SCREENSHOTS)
    await app.screenshot(`${process.env.ULTRAPDF_SCREENSHOTS}/${name}.png`);
}

test("shows a clear empty state", async () => {
  if (onPlatform)
    return;
  const app = await open("./App.tsx", { width: 1200, height: 800, platform: "linux" });
  expect(app.texts()).toContain("选择一个 PDF 开始阅读");
  expect(app.count("下一页")).toBe(0);
  await saveScreenshot(app, "empty");
});

test("opens, navigates and rotates a real PDF", async () => {
  const app = await openDocument();
  await app.press("阅读设置");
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
  await app.press("关闭设置");
  expect(app.count("关闭设置")).toBe(0);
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
  await app.press("阅读设置");
  await app.press("PDF 顺时针旋转");
  await app.press("页高");
  await app.press("连续滚动");
  await app.press("单页阅读");
  await app.press("窗口逆时针旋转");
  expect(app.texts()).toContain("窗口与界面旋转 · 270°");
  await saveScreenshot(app, "settings-rotated");
  await app.keyboard.press("escape");
  expect(app.count("关闭设置")).toBe(0);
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

test("a narrow window keeps every main action", async () => {
  // A real window opens at the app's own size.
  if (onPlatform)
    return;
  const app = await openDocument({ width: 640, height: 480 });
  for (const label of ["上一页", "下一页", "开启手势", "打开 PDF…", "阅读设置"]) {
    const button = app.layout(label);
    if (!button)
      throw new Error(`窄窗口中缺少“${label}”`);
    expect(button.x).toBeGreaterThanOrEqual(0);
    expect(button.x + button.width).toBeLessThanOrEqual(640);
  }
  await saveScreenshot(app, "narrow");
});

test("fit modes include screen rotation and viewport limits", async () => {
  const app = await open("./App.tsx", { width: 800, height: 600, platform: "linux" });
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
  expect(withPreview.height).toBe(572);
  store.showSidebar.set(false);
  const withoutPreview = store.pageDimensions({ width: 400, height: 600 });
  expect(withoutPreview.width).toBe(552);
  expect(withoutPreview.height).toBe(828);
  store.showSidebar.set(true);
  store.screenRotation.set(0);
});

test("the gesture guide waits for a hand, then lets the reader practice", async () => {
  if (onPlatform)
    return;
  const camera = fakeCamera();
  const app = await openDocument({ modules: camera.modules });
  await app.keyboard.press("g");
  await app.waitFor("text:手势控制");
  expect(camera.running).toBe(true);
  await expect(app.press("启用手势")).rejects.toMatchObject({ code: "ERR_NSH_TEST_DISABLED" });
  camera.state.handVisible = true;
  await app.waitFor("text:已识别到手。照着清单练习，此时不会翻动文档。");
  camera.next = { event: 1, source: "pinch" };
  await app.waitFor("text:已完成 1 / 5 个练习，可以随时启用。");
  await saveScreenshot(app, "gesture-guide");
  await app.press("启用双指缩放");
  await app.press("启用手势");
  await app.waitFor(PAGE_ONE);
  await app.waitFor("text:手势已就绪");
  expect(JSON.parse(app.storage().gestures)).toEqual({ configured: true, sensitivity: 1, switchedOff: ["zoom"] });
  await app.keyboard.press("g");
  await app.waitUntil(() => !camera.running);
  expect(app.count("id:gesture-hud")).toBe(0);
});

test("gestures turn, pull and point at pages", async () => {
  if (onPlatform)
    return;
  const camera = fakeCamera();
  camera.state.handVisible = true;
  const app = await openDocument({
    modules: camera.modules,
    storage: { gestures: JSON.stringify({ configured: true, sensitivity: 1, switchedOff: ["hold", "zoom"] }) },
  });
  await app.keyboard.press("g");
  await app.waitFor("text:手势已就绪");
  expect(app.count("text:手势控制")).toBe(0);

  camera.state.awaitingSecondPinch = true;
  await app.waitFor("text:再捏一下即可翻页");
  camera.state.awaitingSecondPinch = false;
  camera.next = { event: 1, source: "pinch" };
  await app.waitFor(PAGE_TWO);
  await app.waitFor("text:下一页 · 2 / 2");
  camera.next = { event: 1, source: "pinch" };
  await app.waitFor("text:已经是最后一页");
  await app.waitFor("text:手势已就绪");

  Object.assign(camera.state, { mode: "turning", turnProgress: -0.5 });
  await app.waitFor("text:继续向右拉：上一页");
  camera.state.turnProgress = -1.2;
  await app.waitFor("text:松手翻到上一页");
  await saveScreenshot(app, "gesture-turning");
  Object.assign(camera.state, { mode: "idle", turnProgress: 0 });
  camera.next = { event: -1, source: "drag" };
  await app.waitFor(PAGE_ONE);

  // A gesture that is switched off does nothing.
  await app.waitFor("text:手势已就绪");
  camera.next = { event: 1, source: "hold" };
  await app.waitUntil(() => camera.next === null);
  await app.wait(100);
  expect(app.count(PAGE_ONE)).toBe(1);
  Object.assign(camera.state, { mode: "zooming", zoomDelta: 1 });
  await app.wait(150);
  expect(app.texts()).toContain("100%");

  Object.assign(camera.state, { mode: "pointing", zoomDelta: 0, pointerX: 0.35, pointerY: 0.65 });
  await app.waitFor("id:gesture-pointer");
  const area = app.layout("id:single-page-viewport");
  const dot = app.layout("id:gesture-pointer");
  if (!area || !dot)
    throw new Error("光点未显示");
  expect(Math.abs(dot.x + dot.width / 2 - area.x - area.width * 0.25)).toBeLessThanOrEqual(2);
  expect(Math.abs(dot.y + dot.height / 2 - area.y - area.height * 0.75)).toBeLessThanOrEqual(2);
  await saveScreenshot(app, "gesture-pointing");
});

test("pinching up scrolls a page that is taller than the window", async () => {
  if (onPlatform)
    return;
  const camera = fakeCamera();
  camera.state.handVisible = true;
  const app = await openDocument({
    modules: camera.modules, storage: { gestures: JSON.stringify({ configured: true }) },
  });
  await app.press("阅读设置");
  await app.press("页宽");
  await app.press("关闭设置");
  await app.scroll("id:single-page-viewport", 1);
  const before = app.layout("第 1 页")?.y ?? 0;
  await app.keyboard.press("g");
  await app.waitFor("text:手势已就绪");
  camera.next = { mode: "scrolling", scrollDelta: 0.5 };
  await app.waitUntil(() => (app.layout("第 1 页")?.y ?? 0) < before - 100);
});
