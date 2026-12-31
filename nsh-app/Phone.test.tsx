import { expect, open, test } from "nsh/test";
import type { OpenOptions } from "nsh/test";
import { firstFrom } from "./src/phone";
import { fixturePath, headless } from "./src/test-support";

/** The phone's app with the books of `tests/data`, on a screen of that size. */
async function phone(options: OpenOptions = {}) {
  const app = await open("./Phone.tsx", {
    width: 402, height: 874, platform: "ios", locale: "zh-CN", safeArea: { top: 62, bottom: 34, left: 0, right: 0 },
    modules: { "ultra-reader-native": { "Pdf.ownFolder": () => fixturePath("").replace(/\/$/, "") } }, ...options,
  });
  await app.waitFor("书架");
  return app;
}
const number = (app: Awaited<ReturnType<typeof phone>>) => app.texts().find((text) => /^\d+ \/ \d+$/.test(text)) ?? "";

headless("a phone shows its books and turns the pages of a PDF", async () => {
  const app = await phone();
  await app.waitFor("打开 two-pages.pdf");
  await app.press("打开 two-pages.pdf");
  await app.waitFor("id:phone-reader");
  expect(number(app)).toBe("1 / 2");
  // At the right side a tap turns on, at the left side back, and in the middle it shows the bars.
  await app.press("id:phone-page-number", { position: { x: 380, y: 5 } });
  await app.waitFor("2 / 2");
  await app.press("id:phone-page-number", { position: { x: 380, y: 5 } });
  expect(number(app)).toBe("2 / 2");
  await app.press("id:phone-page-number", { position: { x: 20, y: 5 } });
  await app.waitFor("1 / 2");
  // A swipe does the same; a short one lets the page go back to its place.
  await app.drag("id:phone-page-number", { x: -220, y: 0 });
  await app.waitFor("2 / 2");
  // As text it begins at the page that was read, not at the last one with its words.
  await app.press("id:phone-page-number", { position: { x: 200, y: 5 } });
  await app.press("id:phone-text");
  await app.waitFor("id:phone-reader");
  await app.press("id:phone-page-number", { position: { x: 200, y: 5 } });
  await app.press("id:phone-back");
  // It was read to its last page.
  await app.waitFor("读完");
});

headless("a phone sets a book for its screen and finds the place again", async () => {
  const app = await phone();
  await app.waitFor("打开 The Lantern Keeper & 守灯人");
  await app.press("打开 The Lantern Keeper & 守灯人");
  await app.waitFor("id:phone-reader");
  const pages = Number(number(app).split(" / ")[1]);
  for (let time = 0; time < 4; time += 1)
    await app.press("id:phone-page-number", { position: { x: 380, y: 5 } });
  await app.press("id:phone-page-number", { position: { x: 200, y: 5 } });
  await app.press("id:phone-type");
  for (let step = 0; step < 4; step += 1)
    await app.press("增大字号");
  expect(Number(number(app).split(" / ")[1])).toBeGreaterThan(pages);
  const place = number(app);
  expect(Number(place.split(" / ")[0])).toBeGreaterThan(1);
  // However often the layout changes and changes back, the page that was read is the one it comes back to.
  for (let time = 0; time < 3; time += 1) {
    await app.press("减小字号");
    await app.press("减小字号");
    await app.press("增大字号");
    await app.press("增大字号");
  }
  expect(number(app)).toBe(place);
});

test("text set anew begins where the page of the document does", () => {
  // Pages 1, 2 and 4 of the document have text, on two, three and one pages of the phone.
  const origins = [0, 0, 1, 1, 1, 3];
  expect([0, 1, 2, 3, 9].map((page) => firstFrom(origins, page))).toEqual([0, 2, 4, 5, 5]);
  expect(firstFrom([2, 2, 3], 0)).toBe(0);
});
