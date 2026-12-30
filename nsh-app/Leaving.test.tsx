import { Pdf } from "ultra-reader-native";
import { expect, open } from "nsh/test";
import type { KnownDocument } from "./src/library";
import type { DocumentNotes } from "./src/notes";
import { fixtureUri, headless, openFixture, picking } from "./src/test-support";

const reading = { width: 1200, height: 900, platform: "linux", locale: "zh-CN" } as const;

headless("a tab whose neighbour is gone from the disk is closed all the same", async () => {
  let gone = false;
  const app = await open("./App.tsx", { ...reading, modules: picking("book.pdf", { "ultra-reader-native": {
    "Pdf.open": async (path: string, password: string, typeset: string) => {
      if (gone && path.includes("two-pages"))
        throw new Error("找不到文件");
      return Pdf.open(path, password, typeset);
    },
  } }) });
  await app.press("选择文件");
  await app.waitFor("第 1 页，共 6 页");
  await app.dropFiles("id:app", [fixtureUri("two-pages.pdf")]);
  await app.waitFor("第 1 页，共 2 页");
  await app.keyboard.press("ctrl+tab");
  await app.waitFor("第 1 页，共 6 页");
  gone = true;
  await app.keyboard.press("mod+w");
  await app.waitFor("选择文件");
});

headless("what belongs to one document is put away when another is shown", async () => {
  const said: string[] = [];
  let stops = 0;
  const app = await openFixture("book.pdf", { modules: { "ultra-reader-native": {
    "Speech.voices": () => JSON.stringify([{ name: "Samantha", language: "en-US" }]),
    "Speech.speak": (text: string) => { said.push(text); return new Promise<boolean>((done) => setTimeout(() => done(true), 150)); },
    "Speech.stop": () => { ++stops; },
  } } });
  await app.waitFor("第 1 页，共 6 页");
  await app.dropFiles("id:app", [fixtureUri("two-pages.pdf")]);
  await app.waitFor("第 1 页，共 2 页");
  await app.keyboard.press("ctrl+tab");
  await app.waitFor("第 1 页，共 6 页");

  // The pen, and the letters of a mark.
  await app.keyboard.press("w");
  await app.waitFor("id:draw-bar");
  await app.keyboard.press("ctrl+tab");
  await app.waitFor("第 1 页，共 2 页");
  await app.waitUntil(() => app.count("id:draw-bar") === 0);
  await app.keyboard.press("m");
  await app.waitFor("id:mark-prompt");
  await app.keyboard.press("ctrl+tab");
  await app.waitFor("第 1 页，共 6 页");
  await app.waitUntil(() => app.count("id:mark-prompt") === 0);

  // The voice, also when the last tab is closed.
  await app.keyboard.press("s");
  await app.waitUntil(() => said.length >= 1);
  await app.keyboard.press("mod+w");
  await app.waitFor("第 1 页，共 2 页");
  await app.waitUntil(() => app.count("id:speech-bar") === 0 && stops > 0);
  await app.keyboard.press("s");
  const before = said.length;
  await app.waitUntil(() => said.length > before);
  await app.keyboard.press("mod+w");
  await app.waitFor("选择文件");
  const last = said.length;
  await new Promise((done) => setTimeout(done, 600));
  expect(said.length <= last + 1).toBe(true);
});

headless("the matches of a search are those of the shown document", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.dropFiles("id:app", [fixtureUri("two-pages.pdf")]);
  await app.waitFor("第 1 页，共 2 页");
  await app.keyboard.press("ctrl+tab");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("mod+f");
  await app.type("搜索文档", "golden");
  await app.waitFor("id:active-match");
  await app.keyboard.press("ctrl+tab");
  await app.waitFor("第 1 页，共 2 页");
  await app.waitUntil(() => app.count("id:active-match") === 0 && app.count("id:match") === 0);
});

headless("of the two keys for marks the one pressed last counts", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("m");
  await app.waitFor("id:mark-prompt");
  await app.keyboard.press("a");
  await app.press("下一页");
  await app.waitFor("第 2 页，共 6 页");
  await app.keyboard.press("m");
  await app.waitFor("text:按一个字母，记下现在的位置");
  await app.keyboard.press("'");
  await app.waitFor("text:按一个字母，回到记下的位置");
  await app.keyboard.press("a");
  await app.waitFor("第 1 页，共 6 页");
});

headless("only what is drawn now is taken back, and a line has no more points than it needs", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  const drawn = () => Object.values(JSON.parse(app.storage().notes ?? "{}") as Record<string, DocumentNotes>)[0]?.highlights ?? [];
  await app.keyboard.press("w");
  await app.waitFor("id:draw-bar");
  await app.drag("id:page-text-1", { x: 120, y: 90 });
  await app.waitUntil(() => drawn().length === 1);
  // A straight line is told by its ends.
  expect(drawn()[0].lines?.[0].length).toBe(4);
  await app.keyboard.press("w");
  await app.waitUntil(() => app.count("id:draw-bar") === 0);
  await app.keyboard.press("w");
  await app.waitFor("id:draw-bar");
  await app.keyboard.press("mod+z");
  await new Promise((done) => setTimeout(done, 600));
  expect(drawn().length).toBe(1);
});

headless("the page reached in a presentation is kept, and not its view", async () => {
  const app = await openFixture("book.pdf");
  await app.waitFor("第 1 页，共 6 页");
  await app.waitUntil(() => (app.storage().library ?? "").includes("book.pdf"));
  const known = () => (JSON.parse(app.storage().library) as KnownDocument[])[0];
  const before = known().view;
  await app.keyboard.press("f5");
  await app.keyboard.press("right");
  await app.keyboard.press("right");
  await app.waitUntil(() => known().page === 3);
  expect(known().view).toEqual(before);
});

headless("what is typed into a form is kept when the document is closed", async () => {
  const app = await openFixture("fields.pdf");
  await app.waitFor("id:field-0");
  await app.press("id:field-0");
  await app.waitFor("id:form-editor");
  await app.type("id:form-editor", "Ada");
  await app.keyboard.press("mod+w");
  await app.waitFor("选择文件");
  await app.waitUntil(() => (app.storage().forms ?? "").includes("Ada"));
});
