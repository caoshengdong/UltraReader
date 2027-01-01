import { expect, test } from "nsh/test";
import { fakeCamera, headless, onPlatform, openDocument, PAGE_ONE, PAGE_TWO, saveScreenshot } from "./src/test-support";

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
  expect(camera.allowed).toBe(1 + 2);
  camera.next = { event: -1, source: "pinch" };
  await app.waitFor("text:识别到：上一页");
  await app.waitFor("text:已完成 1 / 2 个练习，可以随时启用。");
  await saveScreenshot(app, "gesture-guide");
  await app.press("启用食指指示");
  expect(camera.allowed).toBe(1 + 2 + 16);
  await app.press("启用手势");
  await app.waitFor(PAGE_ONE);
  await app.waitFor("text:手势已就绪");
  expect(JSON.parse(app.storage().gestures)).toEqual({
    version: 2, configured: true, sensitivity: 1, switchedOn: ["pinch", "drag", "point"], camera: "",
  });
  await app.keyboard.press("g");
  await app.waitUntil(() => !camera.running);
  expect(app.count("id:gesture-hud")).toBe(0);
});

test("the reader chooses a camera, and it is remembered", async () => {
  if (onPlatform)
    return;
  const camera = fakeCamera();
  const app = await openDocument({
    modules: camera.modules, storage: { gestures: JSON.stringify({ camera: "Desk Camera" }) },
  });
  await app.keyboard.press("g");
  await app.waitFor("text:所选摄像头未连接，暂用 Studio Display Camera。");
  await app.press("摄像头");
  await app.press("FaceTime HD Camera");
  await app.waitUntil(() => camera.state.camera === "FaceTime HD Camera");
  await app.waitUntil(() => JSON.parse(app.storage().gestures).camera === "FaceTime HD Camera");
  await app.waitUntil(() => app.count("text:所选摄像头未连接，暂用 Studio Display Camera。") === 0);
  await app.press("摄像头");
  await app.press("自动选择");
  await app.waitUntil(() => camera.state.camera === "Studio Display Camera");
});

test("gestures turn, pull and point at pages", async () => {
  if (onPlatform)
    return;
  const camera = fakeCamera();
  camera.state.handVisible = true;
  const app = await openDocument({
    modules: camera.modules,
    storage: { gestures: JSON.stringify({ version: 2, configured: true, switchedOn: ["pinch", "drag", "point"] }) },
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
    modules: camera.modules, storage: { gestures: JSON.stringify({ version: 2, configured: true, switchedOn: ["scroll"] }) },
  });
  await app.keyboard.press("mod+.");
  await app.press("页宽");
  await app.press("关闭阅读设置");
  await app.scroll("id:single-page-viewport", 1);
  const before = app.layout("第 1 页")?.y ?? 0;
  await app.keyboard.press("g");
  await app.waitFor("text:手势已就绪");
  camera.next = { mode: "scrolling", scrollDelta: 0.5 };
  await app.waitUntil(() => (app.layout("第 1 页")?.y ?? 0) < before - 100);
});

headless("closing the window ends the app, and the camera with it", async () => {
  const camera = fakeCamera();
  const app = await openDocument({ modules: camera.modules, platform: "macos" });
  await app.keyboard.press("g");
  await app.waitFor("text:手势控制");
  expect(camera.running).toBe(true);
  await app.window("main").pressClose();
  await app.waitUntil(() => app.quit() && !camera.running);
});

headless("settings from before start over with the gestures that turn pages", async () => {
  const camera = fakeCamera();
  camera.state.handVisible = true;
  const app = await openDocument({
    modules: camera.modules,
    storage: { gestures: JSON.stringify({ configured: true, sensitivity: 1.5, switchedOff: [], camera: "FaceTime HD Camera" }) },
  });
  await app.keyboard.press("g");
  await app.waitFor("text:手势已就绪");
  expect(camera.allowed).toBe(1 + 2);
  expect(camera.state.camera).toBe("FaceTime HD Camera");
  camera.next = { event: 1, source: "hold" };
  await app.waitUntil(() => camera.next === null);
  Object.assign(camera.state, { mode: "pointing" });
  await app.wait(150);
  expect(app.count(PAGE_ONE)).toBe(1);
  expect(app.count("id:gesture-pointer")).toBe(0);
});

headless("a guided test records what the reader was asked to do", async () => {
  const camera = fakeCamera();
  camera.state.handVisible = true;
  const app = await openDocument({
    modules: camera.modules,
    storage: { gestures: JSON.stringify({ version: 2, configured: false, switchedOn: ["pinch"] }) },
  });
  await app.keyboard.press("g");
  await app.waitFor("text:画面只在本机内存中处理，不保存，也不上传。");
  await app.waitUntil(() => camera.allowed === 1);
  await app.waitFor("text:已识别到手。照着清单练习，此时不会翻动文档。");
  await app.press("开始录制测试");
  await app.waitFor("正在录制摄像头画面");
  expect(camera.allowed).toBe(1 + 2);
  await app.waitUntil(() => camera.labels.length > 0);
  expect(camera.labels).toEqual(["prepare"]);
  await app.waitFor("text:现在做 · 第 1 / 10 次");
  camera.next = { event: 1, source: "pinch" };
  await app.waitFor("text:现在做 · 第 2 / 10 次");
  await app.waitUntil(() => camera.labels.length === 3);
  expect(camera.labels).toEqual(["prepare", "next-pinch 1", "next-pinch 2"]);
  camera.next = { event: -1, source: "pinch" };
  await app.waitFor("text:现在做 · 第 3 / 10 次");
  await app.press("停止测试");
  await app.waitFor("text:成功 1 / 2 · 翻错 1");
  expect(camera.state.recording).toBe("");
  expect(camera.allowed).toBe(1);
  expect(app.count("正在录制摄像头画面")).toBe(0);
  await app.waitFor("text:已保存 1 段录像，4 MB");
  await app.press("删除全部录像…");
  expect(camera.videos).toBe(1);
  await app.press("永久删除");
  await app.waitUntil(() => camera.videos === 0 && app.count("text:已保存 1 段录像，4 MB") === 0);
});

headless("reading is only recorded when asked for, and says so", async () => {
  const camera = fakeCamera();
  camera.state.handVisible = true;
  const app = await openDocument({ modules: camera.modules });
  await app.keyboard.press("g");
  await app.waitFor("text:已识别到手。照着清单练习，此时不会翻动文档。");
  expect(camera.state.recording).toBe("");
  await app.press("阅读时也录制（关闭阅读器后停止）");
  await app.press("启用手势");
  await app.waitFor(PAGE_ONE);
  await app.waitFor("正在录制摄像头画面");
  camera.state.recording = "磁盘剩余空间不足 5 GB，录制已停止";
  await app.waitUntil(() => app.count("正在录制摄像头画面") === 0);
});

headless("the toolbar records while gestures are on", async () => {
  const camera = fakeCamera();
  const app = await openDocument({
    modules: camera.modules, storage: { gestures: JSON.stringify({ version: 2, configured: true, switchedOn: ["pinch"] }) },
  });
  expect(app.count("录制摄像头画面")).toBe(0);
  await app.keyboard.press("g");
  await app.press("录制摄像头画面");
  await app.waitFor("正在录制摄像头画面");
  await app.press("停止录制摄像头画面");
  await app.waitFor("text:录像已保存在这台电脑上");
  expect(app.count("正在录制摄像头画面")).toBe(0);
  expect(camera.videos).toBe(1);
  await app.press("录制摄像头画面");
  await app.waitFor("正在录制摄像头画面");
  camera.state.recording = "录制需要 ffmpeg，请先安装";
  await app.waitFor("text:录制需要 ffmpeg，请先安装");
  expect(app.count("录制摄像头画面")).toBe(1);
});

headless("the camera images are turned back as far as the screen is turned", async () => {
  const camera = fakeCamera();
  const native = camera.modules["ultra-reader-native"];
  const app = await openDocument({
    // The system has turned the display the window is on.
    modules: { "ultra-reader-native": { ...native, "Gestures.screenTurn": 270 } },
    storage: {
      gestures: JSON.stringify({ version: 2, configured: true, switchedOn: ["pinch"], camera: "FaceTime HD Camera" }),
    },
  });
  await app.keyboard.press("g");
  // The system turned the display, and the camera sits in it.
  await app.waitUntil(() => camera.running && camera.turn === 270);
  // The reader turns the interface on top of that, and back.
  await app.keyboard.press("mod+shift+r");
  await app.waitUntil(() => camera.turn === 0);
  await app.keyboard.press("mod+0");
  await app.waitUntil(() => camera.turn === 270);
  // A Studio Display keeps the picture of its own camera upright: only the interface counts.
  camera.state.camera = "Studio Display Camera";
  await app.waitUntil(() => camera.turn === 0);
  await app.keyboard.press("mod+shift+r");
  await app.waitUntil(() => camera.turn === 90);
});
