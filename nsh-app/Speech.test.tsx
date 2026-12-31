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

/** A key store and a folder for sounds, and a service that answers with a sound of its own form. */
function service(answer: (request: { url: string; headers: Record<string, string>; body: string }) => { status?: number; body?: unknown }) {
  const { voice, modules } = quietVoice(100_000);
  const store = { keys: {} as Record<string, string>, asked: [] as string[], sent: [] as Record<string, string>[], files: {} as Record<string, number> };
  Object.assign(modules["ultra-reader-native"], {
    "Speech.key": (name: string) => store.keys[name] ?? "",
    "Speech.setKey": (name: string, key: string) => { store.keys[name] = key; },
    "Speech.kept": (name: string) => name in store.files ? `voices/${name}` : "",
    "Speech.keep": (name: string, data: string) => {
      store.files[name] = data.length;
      return `voices/${name}`;
    },
    "Speech.keptSize": () => 0,
  });
  const reply = (request: { url: string; headers: Record<string, string>; body?: string | null }) => {
    store.asked.push(request.body ?? "");
    store.sent.push(request.headers);
    return answer({ url: request.url, headers: request.headers, body: request.body ?? "" });
  };
  return { voice, modules, store, reply };
}

const plays = (app: App) => app.audio().filter(({ command }) => command === "resume").map(({ src }) => src);
const MINIMAX = "https://api.minimax.io/v1/t2a_v2";

headless("a service reads with the reader's own key, sentence after sentence, and only once it is chosen", async () => {
  const { voice, modules, store, reply } = service(() => ({ body: { data: { audio: "49443304".repeat(40) }, base_resp: { status_code: 0 } } }));
  const app = await openFixture("book.pdf", { modules, network: { [`POST ${MINIMAX}`]: reply } });
  await app.waitFor("第 1 页，共 6 页");
  voice.left = 1;
  await app.keyboard.press("s");
  await rests(app);
  expect(store.asked).toEqual([]);
  await app.press("朗读的声音：Samantha");
  await app.press("id:voices >> 声音来源");
  await app.press("text:MiniMax");
  // Without a key nothing is sent.
  await app.press("使用这个声音");
  await app.waitFor("text:还没有填密钥");
  expect(store.asked).toEqual([]);
  await app.type("密钥（API Key）", "test-key");
  await app.press("使用这个声音");
  await app.waitUntil(() => app.count("id:voices") === 0);
  expect(store.keys).toEqual({ minimax: "test-key" });
  await app.press("继续朗读");
  await app.waitUntil(() => plays(app).length === 1);
  // The next ones are there before they are due.
  await app.waitUntil(() => store.asked.length === 4);
  expect(store.sent.every((headers) => Object.entries(headers).some(([name, value]) => name.toLowerCase() === "authorization" && value === "Bearer test-key"))).toBe(true);
  expect(JSON.parse(store.asked[0]).text).toBe(voice.said[0]);
  await app.endAudio();
  await app.waitUntil(() => plays(app).length === 2);
  expect(new Set(plays(app)).size).toBe(2);
  // What was said once is not asked for again.
  const asked = store.asked.length;
  await app.press("上一句");
  await app.waitUntil(() => plays(app).length === 3);
  expect(plays(app)[2]).toBe(plays(app)[0]);
  expect(store.asked.length).toBeLessThanOrEqual(asked + 1);
  // The key is in no record that a backup would take along.
  expect(JSON.stringify(app.storage())).not.toContain("test-key");
  expect(voice.said.length).toBe(1);
});

headless("a service that refuses stops the reading and says why", async () => {
  const { modules, store, reply } = service(() => ({ body: { base_resp: { status_code: 1008, status_msg: "insufficient balance" } } }));
  store.keys.minimax = "test-key";
  const app = await openFixture("book.pdf", {
    modules, network: { [`POST ${MINIMAX}`]: reply }, storage: { voices: JSON.stringify({ source: "minimax", services: {} }) },
  });
  await app.waitFor("第 1 页，共 6 页");
  await app.keyboard.press("s");
  await app.waitFor("text:MiniMax 1008: insufficient balance");
  // The player stays, for another voice or key.
  expect(app.count("继续朗读")).toBe(1);
});

headless("the player shows what is said, and goes where it is pressed", async () => {
  const { voice, modules } = quietVoice(1);
  const app = await openFixture("books/sample.epub", { modules });
  await app.waitFor("第 1 页");
  await app.keyboard.press("s");
  await rests(app);
  await app.press("打开播放页");
  await app.waitFor("id:listen");
  expect(app.count("id:script")).toBe(1);
  voice.left = 1;
  await app.press("下一章");
  await app.waitUntil(() => voice.said.length === 2);
  await rests(app);
  expect(voice.said[1]).not.toBe(voice.said[0]);
  await app.keyboard.press("escape");
  await app.waitUntil(() => app.count("id:listen") === 0);
  // The reading goes on over the library.
  await app.press("书架");
  await app.waitFor("主页");
  expect(app.count("id:speech-bar")).toBe(1);
  // Once it was stopped in the player, it starts in the bar.
  await app.press("打开播放页");
  await app.press("id:listen >> 停止朗读");
  await app.waitUntil(() => app.count("id:listen") === 0 && app.count("id:speech-bar") === 0);
});

headless("each service is asked in its own way", async () => {
  const { SERVICES, isSafe, nameOf, bytesOfHex } = await import("./src/voices");
  const said = (id: string) => {
    const one = SERVICES.find((service) => service.id === id)!;
    return one.ask({ settings: { ...one.defaults, voice: "a<b" }, key: "k", text: "1 < 2 & “3”", language: "en" });
  };
  expect(said("local").url).toBe("http://127.0.0.1:8880/v1/audio/speech");
  expect(said("elevenlabs").url).toContain("/v1/text-to-speech/a%3Cb?");
  expect(said("elevenlabs").headers.get("xi-api-key")).toBe("k");
  const ssml = await said("azure").text();
  expect(ssml).toContain('name="a&lt;b"');
  expect(ssml).toContain("1 &lt; 2 &amp; “3”");
  expect(isSafe("http://example.com")).toBe(false);
  expect(isSafe("http://127.0.0.1:8880")).toBe(true);
  expect(isSafe("http://127.0.0.1.example.com")).toBe(false);
  expect(isSafe("https://example.com")).toBe(true);
  const settings = SERVICES[0].defaults;
  expect(nameOf("local", settings, "a")).toBe(nameOf("local", settings, "a"));
  expect(nameOf("local", settings, "a")).not.toBe(nameOf("local", { ...settings, voice: "b" }, "a"));
  expect([...bytesOfHex("00ff10")]).toEqual([0, 255, 16]);
});
