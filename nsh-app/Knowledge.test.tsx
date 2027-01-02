import { expect } from "nsh/test";
import { Knowledge, Pdf } from "ultra-reader-native";
import { answerTo } from "./src/test-chronicle";
import { fixturePath, headless, openFixture } from "./src/test-support";

const SERVICE = "https://api.openai.com/v1";
const store = (): Record<string, unknown> => ({ "Speech.key": () => "secret", "Speech.setKey": () => undefined });
const chosen = { models: JSON.stringify({ chosen: "openai", services: { openai: { address: SERVICE, model: "a-model" } } }) };

/** Answers as a model would: by the chapter it is asked about. */
function model(own: (asked: string, turn: number) => unknown = () => undefined) {
  const asked: string[] = [];
  const reply = (request: { body?: string | null }) => {
    const body = JSON.parse(request.body ?? "{}");
    const text: string = body.messages.at(-1).content;
    asked.push(text);
    const special = own(text, asked.length);
    if (special !== undefined)
      return special;
    const content = answerTo(text);
    return { body: JSON.stringify({ choices: [{ finish_reason: "stop", message: { content: JSON.stringify(content) } }], usage: { prompt_tokens: 1000, completion_tokens: 500 } }) };
  };
  return { asked, network: { [`POST ${SERVICE}/chat/completions`]: reply } as Record<string, unknown> };
}

const BOOK = "chronicle.epub";

async function openChronicle(options: Record<string, unknown> = {}) {
  // What an earlier test kept of the book is let go of.
  const { id } = JSON.parse(await Pdf.open(fixturePath(BOOK), "", "")) as { id: string };
  await Knowledge.forget(id);
  const app = await openFixture(BOOK, { modules: { "ultra-reader-native": store() }, storage: chosen, ...options } as Parameters<typeof openFixture>[1]);
  await app.waitUntil(() => app.count("id:open-knowledge") > 0);
  await app.press("id:open-knowledge");
  await app.waitFor("id:knowledge");
  const parts = async () => (JSON.parse(await Knowledge.open(id, "")) as { parts: { read: boolean }[]; entities: number; across: boolean });
  return Object.assign(app, { parts });
}

headless("a book is read with a model, and its people and events lead to their places", async () => {
  const { asked, network } = model();
  const app = await openChronicle({ network });
  await app.press("开始读…");
  await app.waitFor("开始读");
  // Nothing was sent before that.
  expect(asked.length).toBe(0);
  await app.press("开始读");
  await app.waitUntil(() => app.count("id:entities") > 0 && app.count("id:reading") === 0);
  const known = await app.parts();
  expect(known.parts.every((part) => part.read)).toBe(true);
  // The chapters, and what goes across them.
  expect(asked.length).toBe(known.parts.length + 1);
  // The second chapter was told of the names in the first.
  expect(asked[1].includes("项羽")).toBe(true);
  await app.type("查找人物、事件、地点…", "刘季");
  await app.waitUntil(() => app.count("人物 韩信") === 0);
  expect(app.count("人物 刘邦")).toBe(1);
  // It was made up, and is not in the book.
  await app.clear("查找人物、事件、地点…");
  await app.type("查找人物、事件、地点…", "吕布");
  await app.waitFor("没有结果");
  await app.clear("查找人物、事件、地点…");
  await app.press("人物 韩信");
  await app.waitFor("id:entity");
  await app.press("跳到：第二章 高祖本纪 – 第三章 淮阴侯列传");
  await app.waitUntil(() => app.count("id:knowledge") === 0 && app.count("id:spotted") > 0);
  // The list stays at the side of the book.
  await app.press("知识");
  await app.waitFor("id:entity");
  await app.press("关闭详情");
  await app.waitFor("事件 鸿门宴");
});

headless("events are listed as the book tells them, also within a chapter", async () => {
  const { network } = model();
  const app = await openChronicle({ network });
  await app.press("开始读…");
  await app.press("开始读");
  await app.waitUntil(() => app.count("id:entities") > 0 && app.count("id:reading") === 0);
  const told = ["观始皇出巡", "巨鹿之战", "鸿门宴", "垓下之围", "乌江自刎", "子婴出降", "约法三章", "垓下之战", "南宫论功", "漂母饭信", "萧何追韩信", "登坛拜将", "井陉之战", "蒯通劝自立", "长乐宫之变"];
  await app.press("只看事件");
  await app.press("改按在书中出现的先后排列");
  await app.waitFor("改按重要程度排列");
  expect(app.texts().filter((text) => told.includes(text))).toEqual(told);
  await app.press("改按重要程度排列");
  await app.press("只看事件");
});

headless("reading stops at a wrong key, and what was read stays", async () => {
  const { network } = model((_, turn) => turn === 2 ? { status: 401, body: "{}" } : undefined);
  const app = await openChronicle({ network });
  await app.press("开始读…");
  await app.press("开始读");
  await app.waitFor("text:密钥不对，或者没有权限（401）");
  const known = await app.parts();
  expect(known.parts.filter((part) => part.read).length).toBe(1);
  expect(known.entities > 10).toBe(true);
  await app.waitFor("继续读…");
});

headless("a service that is busy is asked again, and an answer in another form too", async () => {
  const { asked, network } = model((_, turn) => turn === 1 ? { status: 429, body: "{}", headers: { "retry-after": "0.01" } }
    : turn === 2 ? { body: JSON.stringify({ choices: [{ finish_reason: "stop", message: { content: "I am sorry" } }] }) } : undefined);
  const app = await openChronicle({ network });
  await app.press("开始读…");
  await app.press("开始读");
  await app.waitUntil(() => app.count("id:entities") > 0 && app.count("id:reading") === 0);
  const known = await app.parts();
  expect(known.parts.every((part) => part.read)).toBe(true);
  expect(asked.length).toBe(known.parts.length + 3);
});

headless("two are made one, one is taken out, and the way between two is shown", async () => {
  const { network } = model();
  const app = await openChronicle({ network });
  await app.press("开始读…");
  await app.press("开始读");
  await app.waitUntil(() => app.count("id:entities") > 0 && app.count("id:reading") === 0);
  const before = (await app.parts()).entities;
  await app.press("事件 垓下之战");
  await app.press("和另一项是同一个…");
  await app.press("事件 垓下之围");
  await app.waitUntil(() => app.count("id:entity") > 0);
  expect((await app.parts()).entities).toBe(before - 1);
  await app.press("不要这一项");
  await app.waitUntil(() => app.count("id:entity") === 0);
  expect((await app.parts()).entities).toBe(before - 2);
  await app.press("人物 张良");
  await app.press("和谁的联系…");
  await app.type("查找人物、事件、地点…", "蒯通");
  await app.waitUntil(() => app.count("人物 蒯通") === 1);
  await app.press("人物 蒯通");
  await app.waitFor("text:张良 和 蒯通 的联系");
});

headless("a model is connected with a key, which goes to the key store and nowhere else", async () => {
  const keys: Record<string, string> = {};
  const app = await openChronicle({
    storage: {}, network: { "https://api.anthropic.com/v1/models?limit=100": { body: JSON.stringify({ data: [{ id: "claude-opus-5-6" }, { id: "claude-next" }] }) } },
    modules: { "ultra-reader-native": { "Speech.key": (name: string) => keys[name] ?? "", "Speech.setKey": (name: string, key: string) => { keys[name] = key; } } },
  });
  await app.press("连接模型…");
  await app.waitFor("id:models");
  await app.type("id:models >> 密钥（API Key）", "sk-mine");
  await app.press("使用这个模型");
  await app.waitUntil(() => app.count("id:models") === 0);
  expect(keys).toEqual({ "model-anthropic": "sk-mine" });
  await app.waitFor("开始读…");
});

headless("the key of one service is not told to another address", async () => {
  const told: string[] = [];
  const list = (request: { headers: Record<string, string> }) => {
    told.push(request.headers.authorization ?? request.headers.Authorization ?? "");
    return { body: JSON.stringify({ data: [{ id: "a-model" }] }) };
  };
  const app = await openChronicle({ network: { [`${SERVICE}/models`]: list, "https://elsewhere.example/v1/models": list } });
  await app.press("开始读…");
  await app.press("换模型…");
  await app.waitFor("id:models");
  await app.press("刷新模型列表");
  await app.waitUntil(() => told.length === 1);
  await app.clear("服务地址");
  await app.type("服务地址", "https://elsewhere.example/v1");
  await app.press("刷新模型列表");
  await app.waitUntil(() => told.length === 2 || app.count("text:还没有填密钥") > 0);
  expect(told[0]).toBe("Bearer secret");
  expect(told[1] ?? "").toBe("");
});

headless("what was found is given without a word of the book, got by others and taken back", async () => {
  const server = "https://commons.test";
  const { network } = model();
  const key = await Knowledge.key("楚汉纪事", "司马迁");
  let kept = "";
  let back = "";
  Object.assign(network, {
    [`POST ${server}/v1/contributions`]: (request: { body?: string | null }) => {
      kept = request.body ?? "";
      return { status: 201, body: JSON.stringify({ id: "one", secret: "mine", state: "pending" }) };
    },
    [`POST ${server}/v1/contributions/one/withdraw`]: (request: { body?: string | null }) => {
      back = request.body ?? "";
      return { body: JSON.stringify({ state: "withdrawn" }) };
    },
  });
  const app = await openChronicle({ network });
  // There is nothing to give yet.
  await app.press("获取别人贡献的…");
  await app.waitFor("这本书还没有可以贡献的内容");
  await app.press("关闭");
  await app.press("开始读…");
  await app.press("开始读");
  await app.waitUntil(() => app.count("id:entities") > 0 && app.count("id:reading") === 0);
  const { entities } = await app.parts();
  const { id } = JSON.parse(await Pdf.open(fixturePath(BOOK), "", "")) as { id: string };
  const text = await Knowledge.gift(id);
  expect(JSON.parse(text).findings.claims.length).toBe(entities);
  expect(text.includes("quote")).toBe(false);

  // Another reader, who has read nothing.
  const other = await openChronicle({
    network: { ...network, [`${server}/v1/books/${key}?file=${encodeURIComponent(id)}`]: { body: text } }, storage: { ...chosen, commons: JSON.stringify({ address: server }) },
  });
  await other.press("获取别人贡献的…");
  await other.press("查一查");
  await other.waitFor(`text:《楚汉纪事》：${entities} 项、${JSON.parse(text).findings.links.length} 条关系`);
  await other.press("合并到这本书");
  await other.waitFor("去掉别人贡献的");
  // It is not theirs to give.
  await other.waitFor("这本书还没有可以贡献的内容");
  await other.press("关闭");
  await other.press("人物 项羽");
  await other.press("跳到：第一章 项羽本纪");
  await other.waitUntil(() => other.count("id:spotted") > 0);
  expect(kept + back).toBe("");
});

headless("a contribution is sent and withdrawn", async () => {
  const server = "https://commons.test";
  const sent: string[] = [];
  const hashes: string[] = [];
  const { network } = model();
  const app = await openChronicle({
    storage: { ...chosen, commons: JSON.stringify({ address: server }) },
    network: {
      ...network,
      [`POST ${server}/v1/contributions`]: (request: { body?: string | null; headers: Record<string, string> }) => {
        sent.push(request.body ?? "");
        hashes.push(Object.entries(request.headers).find(([name]) => name.toLowerCase() === "x-secret-sha256")?.[1] ?? "");
        // Refused, then taken with the answer lost on its way, then known.
        return [
          { status: 429, body: JSON.stringify({ error: "too_often" }) }, { status: 502, body: "" }, { body: JSON.stringify({ id: "one", state: "pending", yours: true }) },
        ][sent.length - 1];
      },
      [`POST ${server}/v1/contributions/one/withdraw`]: (request: { body?: string | null }) => {
        sent.push(request.body ?? "");
        return { body: JSON.stringify({ state: "withdrawn" }) };
      },
    },
  });
  await app.press("开始读…");
  await app.press("开始读");
  await app.waitUntil(() => app.count("id:entities") > 0 && app.count("id:reading") === 0);
  await app.press("贡献和获取…");
  await app.waitFor("id:commons");
  expect(sent).toEqual([]);
  await app.press("按 CC0 公开贡献");
  await app.waitFor("贡献得太频繁，请过一小时再试");
  await app.press("按 CC0 公开贡献");
  await app.waitFor("服务器的回答无法识别（502）");
  expect(app.count("已贡献《楚汉纪事》")).toBe(0);
  await app.press("按 CC0 公开贡献");
  await app.waitFor("已贡献《楚汉纪事》");
  expect(JSON.parse(sent[1]).licence).toBe("CC0-1.0");
  expect(sent[1].includes("quote")).toBe(false);
  await app.press("撤回");
  await app.waitUntil(() => app.count("已贡献《楚汉纪事》") === 0);
  // What takes it back was made here, and the server had only its hash. The one refused is done with.
  const { secret } = JSON.parse(sent[3]) as { secret: string };
  expect(crypto.createHash("sha256").update(secret).digest("hex")).toBe(hashes[2]);
  expect(hashes[1]).toBe(hashes[2]);
  expect(hashes[0] === hashes[1]).toBe(false);
});

headless("a book can be forgotten while it is read, and what is typed meanwhile stays", async () => {
  const server = "https://commons.test";
  // The second chapter and what goes across all are to be asked for again after a while.
  const { asked, network } = model((_, turn) => turn === 2 || turn === 4 ? { status: 429, body: "{}", headers: { "retry-after": "2" } } : undefined);
  const app = await openChronicle({ network });
  await app.press("开始读…");
  await app.press("开始读");
  await app.waitUntil(() => app.count("id:entities") > 0 && asked.length === 2);
  await app.press("贡献和获取…");
  await app.waitFor("id:commons");
  await app.type("服务器地址", server);
  await app.waitUntil(() => asked.length === 4);
  expect(app.value("服务器地址")).toBe(server);
  await app.press("关闭");

  await app.press("更多");
  await app.chooseMenuItem("清除这本书的知识图谱…");
  await app.press("清除");
  await app.waitUntil(() => app.count("id:reading") === 0 && app.count("开始读…") > 0);
  await app.wait(2500);
  expect(asked.length).toBe(4);
  expect((await app.parts()).parts.some((part) => part.read)).toBe(false);
  expect(app.count("text:读完了《楚汉纪事》")).toBe(0);
});

headless("Claude is asked in its own way", async () => {
  const { askModel, costOf } = await import("./src/models");
  const sent: { url: string; headers: Headers; body: Record<string, unknown> }[] = [];
  const real = globalThis.fetch;
  const answers: unknown[] = [
    { stop_reason: "end_turn", content: [{ type: "thinking", thinking: "" }, { type: "text", text: "{}" }], usage: { input_tokens: 5, output_tokens: 6 } },
    { stop_reason: "max_tokens", content: [] }, { stop_reason: "refusal", content: [] },
  ];
  globalThis.fetch = (async (request: Request) => {
    sent.push({ url: request.url, headers: request.headers, body: JSON.parse(await request.text()) });
    return new Response(JSON.stringify(answers.shift()), { status: 200 });
  }) as typeof fetch;
  try {
    const settings = { address: "https://api.anthropic.com/v1/", model: "claude-opus-5-6" };
    const question = { system: "s", text: "t", schema: { type: "object" } };
    expect(await askModel("anthropic", settings, "k", question)).toEqual({ text: "{}", input: 5, output: 6 });
    expect(sent[0].url).toBe("https://api.anthropic.com/v1/messages");
    expect(sent[0].headers.get("x-api-key")).toBe("k");
    expect(sent[0].body.fallbacks).toBe("default");
    expect("thinking" in sent[0].body || "temperature" in sent[0].body).toBe(false);
    const kindOf = (error: unknown) => (error as { kind: string }).kind;
    expect(await askModel("anthropic", settings, "k", question).catch(kindOf)).toBe("long");
    expect(await askModel("anthropic", { ...settings, model: "claude-haiku-5-5" }, "k", question).catch(kindOf)).toBe("part");
    expect("fallbacks" in sent[2].body).toBe(false);
    // A key does not go over an open line.
    expect(await askModel("anthropic", { ...settings, address: "http://example.com" }, "k", question).catch(kindOf)).toBe("stop");
    expect(sent.length).toBe(3);
  } finally {
    globalThis.fetch = real;
  }
  expect(costOf("claude-sonnet-5-6", 1e6, 1e6)).toBe(12);
  expect(costOf("a-model", 1e6, 1e6)).toBe(null);
});

headless("what is said of a relation has room in its row", async () => {
  const { network } = model((asked) => {
    const content = answerTo(asked) as { relations: { from: string; to: string; about: string }[] };
    for (const relation of content.relations)
      relation.about = `${relation.from}和${relation.to}：${"这一句很长，要占两三行。".repeat(5)}`;
    return { body: JSON.stringify({ choices: [{ finish_reason: "stop", message: { content: JSON.stringify(content) } }] }) };
  });
  const app = await openChronicle({ network });
  await app.press("开始读…");
  await app.press("开始读");
  await app.waitUntil(() => app.count("id:entities") > 0 && app.count("id:reading") === 0);
  await app.press("人物 项梁");
  await app.waitFor("id:entity");
  const row = app.layout("叔侄 项羽")!;
  const told = app.layout(`text:项梁和项羽：${"这一句很长，要占两三行。".repeat(5)}`)!;
  expect(told.height).toBeGreaterThan(20);
  expect(told.y >= row.y && told.y + told.height <= row.y + row.height).toBe(true);
});

headless("DeepSeek answers at once, with room for a long chapter", async () => {
  const { askModel } = await import("./src/models");
  const sent: Record<string, unknown>[] = [];
  const real = globalThis.fetch;
  globalThis.fetch = (async (request: Request) => {
    sent.push(JSON.parse(await request.text()));
    return new Response(JSON.stringify({ choices: [{ finish_reason: "stop", message: { content: "{}" } }], usage: { prompt_tokens: 5, completion_tokens: 6 } }), { status: 200 });
  }) as typeof fetch;
  try {
    const question = { system: "s", text: "t", schema: { type: "object" } };
    await askModel("deepseek", { address: "https://api.deepseek.com/v1", model: "deepseek-flash" }, "k", question);
    await askModel("moonshot", { address: "https://api.moonshot.cn/v1", model: "a-model" }, "k", question);
  } finally {
    globalThis.fetch = real;
  }
  // It would think first, and its thoughts would take the room of the answer.
  expect(sent[0].thinking).toEqual({ type: "disabled" });
  expect(sent[0].max_tokens as number).toBeGreaterThan(30000);
  // Others do not know these words.
  expect("thinking" in sent[1] || "max_tokens" in sent[1]).toBe(false);
});
