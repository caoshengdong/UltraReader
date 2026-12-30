import { expect } from "nsh/test";
import { headless, openFixture, picking } from "./src/test-support";

headless("a form is filled in, kept, saved as a copy and cleared", async () => {
  const saved: string[] = [];
  const native = {
    "Pdf.pickTarget": () => "/tmp/filled.pdf",
    "Pdf.saveWithMarks": (path: string, marks: string) => { saved.push(path + marks); },
  };
  const app = await openFixture("fields.pdf", { width: 1200, height: 900, modules: picking("fields.pdf", { "ultra-reader-native": native }) });
  await app.waitFor("第 1 页，共 1 页");
  await app.waitFor("id:field-0");
  const kept = () => Object.values(JSON.parse(app.storage().forms ?? "{}") as Record<string, Record<string, unknown>>)[0] ?? {};
  // Text, and on to the next field with Tab.
  await app.press("id:field-0");
  await app.waitFor("id:form-editor");
  await app.type("id:form-editor", "Ada");
  await app.keyboard.press("Tab");
  await app.waitUntil(() => JSON.stringify(kept()).includes("Ada"));
  await app.type("id:form-editor", "Two words");
  // The first one closes the message.
  await app.keyboard.press("Escape");
  await app.waitUntil(() => app.count("另存为…") === 0);
  await new Promise((done) => setTimeout(done, 600));
  await app.keyboard.press("Escape");
  expect(app.count("id:form-editor")).toBe(0);
  expect(Object.keys(kept())).toEqual(["0:0"]);
  // A box, one of two, and a list that drops down.
  await app.press("id:field-2");
  await app.waitUntil(() => Object.keys(kept()).length === 2);
  await app.press("id:field-4");
  await app.waitUntil(() => Object.keys(kept()).length === 3);
  await app.press("id:field-5");
  await app.chooseMenuItem("Japan");
  await app.waitUntil(() => JSON.stringify(kept()["0:5"]) === '{"chosen":[1]}');
  await app.press("id:field-2");
  await app.waitUntil(() => JSON.stringify(kept()["0:2"]) === '{"checked":false}');
  await app.keyboard.press("mod+k");
  await app.type("命令面板", "另存为填好");
  await app.keyboard.press("Enter");
  await app.waitUntil(() => saved.length === 1);
  expect(saved[0]).toBe("/tmp/filled.pdf[]");
  await app.keyboard.press("mod+k");
  await app.type("命令面板", "清空填写");
  await app.keyboard.press("Enter");
  await app.waitUntil(() => Object.keys(kept()).length === 0);
  await app.press("撤销");
  await app.waitUntil(() => Object.keys(kept()).length === 4);
});
