import { expect, open, test } from "nsh/test";

const TEST_PDF = "JVBERi0xLjQKMSAwIG9iago8PCAvVHlwZSAvQ2F0YWxvZyAvUGFnZXMgMiAwIFIgPj4KZW5kb2JqCjIgMCBvYmoKPDwgL1R5cGUgL1BhZ2VzIC9LaWRzIFszIDAgUiA1IDAgUl0gL0NvdW50IDIgPj4KZW5kb2JqCjMgMCBvYmoKPDwgL1R5cGUgL1BhZ2UgL1BhcmVudCAyIDAgUiAvTWVkaWFCb3ggWzAgMCA0MDAgNjAwXSAvUmVzb3VyY2VzIDw8IC9Gb250IDw8IC9GMSA3IDAgUiA+PiA+PiAvQ29udGVudHMgNCAwIFIgPj4KZW5kb2JqCjQgMCBvYmoKPDwgL0xlbmd0aCA2NyA+PgpzdHJlYW0KQlQgL0YxIDI4IFRmIDcwIDUwMCBUZCAoVUxUUkEgUERGIC0gUEFHRSBPTkUpIFRqIDAgLTUwIFRkIChQREZJVU0pIFRqIEVUCmVuZHN0cmVhbQplbmRvYmoKNSAwIG9iago8PCAvVHlwZSAvUGFnZSAvUGFyZW50IDIgMCBSIC9NZWRpYUJveCBbMCAwIDQwMCA2MDBdIC9SZXNvdXJjZXMgPDwgL0ZvbnQgPDwgL0YxIDcgMCBSID4+ID4+IC9Db250ZW50cyA2IDAgUiA+PgplbmRvYmoKNiAwIG9iago8PCAvTGVuZ3RoIDQ1ID4+CnN0cmVhbQpCVCAvRjEgMjggVGYgNzAgNTAwIFRkIChQQUdFIFRXTykgVGogRVQKZW5kc3RyZWFtCmVuZG9iago3IDAgb2JqCjw8IC9UeXBlIC9Gb250IC9TdWJ0eXBlIC9UeXBlMSAvQmFzZUZvbnQgL0hlbHZldGljYSA+PgplbmRvYmoKeHJlZgowIDgKMDAwMDAwMDAwMCA2NTUzNSBmIAowMDAwMDAwMDA5IDAwMDAwIG4gCjAwMDAwMDAwNTggMDAwMDAgbiAKMDAwMDAwMDEyMSAwMDAwMCBuIAowMDAwMDAwMjQ3IDAwMDAwIG4gCjAwMDAwMDAzNjkgMDAwMDAgbiAKMDAwMDAwMDQ5NSAwMDAwMCBuIAowMDAwMDAwNTg0IDAwMDAwIG4gCnRyYWlsZXIKPDwgL1NpemUgOCAvUm9vdCAxIDAgUiAvSW5mbyA4IDAgUiA+PgpzdGFydHhyZWYKNjU0CiUlRU9GCg==";

test("shows a clear empty state", async () => {
  if (process.env.ULTRAPDF_TEST_FILE)
    return;
  const app = await open("./App.tsx");
  expect(app.texts()).toContain("选择一个 PDF 开始阅读");
  expect(app.texts()).toContain("打开 PDF…");
});

test("opens, navigates and rotates a real PDF", async () => {
  const app = await open("./App.tsx", { width: 1200, height: 800, platform: "linux" });
  const bytes = Buffer.from(TEST_PDF, "base64");
  if (!process.env.ULTRAPDF_TEST_FILE) {
    app.onPick(() => [{ name: "two-pages.pdf", type: "application/pdf", data: bytes }]);
    await app.press(app.texts().filter((text) => text === "打开 PDF…").length > 1 ? "打开 PDF… >> nth=1" : "打开 PDF…");
  }
  await app.waitFor("text:1 / 2");
  await app.press("更多操作");
  await app.press("适应整页");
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
  await app.press("更多操作");
  await app.press("自动适配 >> nth=1");

  await app.press("跳到第 2 页");
  await app.waitFor("text:2 / 2");
  await app.press("跳到第 1 页");
  await app.waitFor("text:1 / 2");
  await app.keyboard.press("down");
  await app.waitFor("text:2 / 2");
  await app.keyboard.press("up");
  await app.waitFor("text:1 / 2");
  await app.keyboard.press("right");
  await app.waitFor("text:2 / 2");
  await app.keyboard.press("left");
  await app.waitFor("text:1 / 2");
  await app.keyboard.press("mod+t");
  await app.scroll("第 1 页", 240);
  await app.keyboard.press("mod+t");
  await app.press("下一页");
  await app.waitFor("text:2 / 2");
  await app.press("更多操作");
  await app.press("PDF 顺时针旋转");
  await app.press("更多操作");
  await app.press("适应页高");
  await app.press("更多操作");
  await app.press("连续滚动");
  await app.press("更多操作");
  await app.press("单页阅读");
  await app.press("更多操作");
  await app.press("窗口与界面逆时针旋转 90°");
  if (process.env.ULTRAPDF_ROTATED_SCREENSHOT)
    await app.screenshot(process.env.ULTRAPDF_ROTATED_SCREENSHOT);
  if (process.env.ULTRAPDF_SCREENSHOT)
    await app.screenshot(process.env.ULTRAPDF_SCREENSHOT);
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

test("gesture setup explains and gates activation", async () => {
  const app = await open("./App.tsx", { width: 1200, height: 800, platform: "linux" });
  await app.press("更多操作");
  await app.press("手势设置… >> nth=0");
  await app.waitFor("text:1  定位");
  expect(app.texts()).toContain("1  定位");
  expect(app.texts()).toContain("2  张手");
  expect(app.texts()).toContain("3  握拳");
  if (process.env.ULTRAPDF_GESTURE_SCREENSHOT)
    await app.screenshot(process.env.ULTRAPDF_GESTURE_SCREENSHOT);
  await app.press("返回阅读");
});
