import { expect } from "nsh/test";
import { fixtureUri, headless, openFixture } from "./src/test-support";

headless("documents open in tabs that keep their places", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  expect(app.count("id:document-tabs")).toBe(0);
  await app.press("下一页");
  await app.press("下一页");
  await app.waitFor("第 3 页，共 6 页");

  await app.dropFiles("id:app", [fixtureUri("two-pages.pdf")]);
  await app.waitFor("第 1 页，共 2 页");
  await app.waitFor("id:document-tabs");
  expect(app.count("role:tab")).toBeGreaterThanOrEqual(2);
  await app.press("下一页");
  await app.waitFor("第 2 页，共 2 页");

  // Each tab comes back where it was left.
  await app.keyboard.press("ctrl+tab");
  await app.waitFor("第 3 页，共 6 页");
  await app.keyboard.press("ctrl+shift+tab");
  await app.waitFor("第 2 页，共 2 页");

  // The same file again is its tab, not another one.
  await app.dropFiles("id:app", [fixtureUri("book.pdf")]);
  await app.waitFor("第 3 页，共 6 页");
  const tabs = () => app.count("标签页：Geometry 几何");
  expect(tabs()).toBe(1);

  // Closing the shown tab shows the one beside it; the last one leaves the start screen.
  await app.keyboard.press("mod+w");
  await app.waitFor("第 2 页，共 2 页");
  expect(app.count("id:document-tabs")).toBe(0);
  await app.keyboard.press("mod+w");
  await app.waitFor("选择文件");
});

headless("a tab is closed with its button, shown or not", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.dropFiles("id:app", [fixtureUri("two-pages.pdf")]);
  await app.waitFor("第 1 页，共 2 页");
  await app.press("关闭 Geometry 几何");
  await app.waitUntil(() => app.count("id:document-tabs") === 0);
  expect(app.count("第 1 页，共 2 页")).toBe(1);
});

headless("a tab's password is asked for once", async () => {
  const app = await openFixture("locked.pdf");
  await app.waitFor("text:这个 PDF 有密码保护");
  await app.type("PDF 密码", "open sesame");
  await app.submit("PDF 密码");
  await app.waitFor("第 1 页，共 6 页");
  await app.dropFiles("id:app", [fixtureUri("two-pages.pdf")]);
  await app.waitFor("第 1 页，共 2 页");
  await app.keyboard.press("ctrl+tab");
  await app.waitFor("第 1 页，共 6 页");
  expect(app.count("text:这个 PDF 有密码保护")).toBe(0);
  // The password is in no storage.
  expect(JSON.stringify(app.storage())).not.toContain("open sesame");
});
