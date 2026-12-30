import { expect } from "nsh/test";
import type { App } from "nsh/test";
import { headless, openFixture } from "./src/test-support";
import { languageOf, voiceFor } from "./src/speech";

/** A voice that says nothing. After `left` sentences it stops, and the reading rests. */
function quietVoice(left: number) {
  const voice = { said: [] as string[], names: [] as string[], left };
  const modules = {
    "ultra-reader-native": {
      "Speech.voices": () => JSON.stringify([
        { name: "Bad News", language: "en-US" }, { name: "Samantha", language: "en-US" }, { name: "Tingting", language: "zh-CN" },
      ]),
      "Speech.speak": (text: string, name: string) => {
        voice.said.push(text);
        voice.names.push(name);
        return --voice.left > 0;
      },
      "Speech.stop": () => undefined,
    },
  };
  return { voice, modules };
}

const rests = (app: App) => app.waitFor("继续朗读");

headless("a document is read aloud, sentence by sentence and page by page", async () => {
  const { voice, modules } = quietVoice(1);
  const app = await openFixture("book.pdf", { modules });
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("s");
  await rests(app);
  await app.waitFor("id:said");
  expect(voice.names).toEqual(["Samantha"]);
  // Going on says the same sentence again, and the ones after it, over the end of the page.
  for (let round = 0; round < 40 && app.count("第 2 页，共 6 页") === 0; ++round) {
    voice.left = 2;
    await app.keyboard.press("space");
    await app.waitUntil(() => voice.left === 0);
    await rests(app);
  }
  await app.waitFor("第 2 页，共 6 页");
  expect(voice.said[1]).toBe(voice.said[0]);
  expect(voice.said[2]).not.toBe(voice.said[0]);
  // One sentence back leads to the page before.
  await app.press("上一句");
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("escape");
  await app.waitUntil(() => app.count("id:speech-bar") === 0 && app.count("id:said") === 0);
});

headless("a book is read aloud to its end in the voice of each language, and starts at the selected text", async () => {
  const { voice, modules } = quietVoice(100_000);
  const app = await openFixture("books/sample.epub", { modules });
  await app.waitFor("第 1 页");
  await app.press("朗读");
  await app.waitFor("text:朗读完了");
  await app.waitUntil(() => app.count("id:speech-bar") === 0);
  expect(new Set(voice.names)).toEqual(new Set(["Samantha", "Tingting"]));
  expect(voice.said.every((text) => text.trim() !== "" && !text.includes("\n"))).toBe(true);
  // No sentence is said twice where a page ends within it.
  const long = voice.said.filter((text) => text.length > 60);
  expect(new Set(long).size).toBe(long.length);
  expect(app.count("text:无法朗读")).toBe(0);
});

headless("a computer without voices says what is missing", async () => {
  const { modules } = quietVoice(1);
  modules["ultra-reader-native"]["Speech.speak"] = () => { throw new Error("missing: spd-say"); };
  const app = await openFixture("book.pdf", { modules });
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("s");
  await app.waitFor("text:无法朗读");
  expect(app.count("id:speech-bar")).toBe(0);
});

headless("the language of a text and its voice", async () => {
  expect(languageOf("The end of it")).toBe("en");
  expect(languageOf("守灯人")).toBe("zh");
  expect(languageOf("これは本です")).toBe("ja");
  expect(languageOf("Der Mann und die Frau ist nicht da")).toBe("de");
  expect(languageOf("Paris", "fr")).toBe("fr");
  const voices = [{ name: "Bells", language: "en-US" }, { name: "Samantha", language: "en-US" }, { name: "Mandarin", language: "cmn" }];
  expect(voiceFor("en", voices, {})).toBe("Samantha");
  expect(voiceFor("en", voices, { en: "Bells" })).toBe("Bells");
  expect(voiceFor("zh", voices, {})).toBe("Mandarin");
  expect(voiceFor("fr", voices, {})).toBe("");
});
