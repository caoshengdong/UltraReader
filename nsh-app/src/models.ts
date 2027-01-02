import { signal, Storage } from "nsh";
import { Speech } from "ultra-reader-native";
import { t, tr } from "./i18n";
import { bearer, failureOf, isSafe, isSameHost, post } from "./voices";

/**
 * The language models that read a book for its people, places and events: those of a service the reader has a key for,
 * and those on the reader's own computer. Nothing is sent to one before the reader has chosen it.
 */
export type ModelServiceId = "anthropic" | "openai" | "deepseek" | "dashscope" | "moonshot" | "ollama" | "other";
export interface ModelSettings { address: string; model: string }
export interface Question { system: string; text: string; schema: unknown }
export interface Answer { text: string; input: number; output: number }

/** What went wrong, and whether it helps to ask again. */
export class ModelError extends Error {
  constructor(message: string, readonly kind: "again" | "long" | "form" | "stop" | "part", readonly after = 0) {
    super(message);
  }
}

interface ModelService {
  id: ModelServiceId;
  name: string;
  about: string;
  defaults: ModelSettings;
  /** Those that are offered before the service was asked. */
  models: string[];
  needsKey: boolean;
  /** How many parts are asked about at a time. */
  atOnce: number;
}

export const MODEL_SERVICES: ModelService[] = [
  {
    id: "anthropic", name: "Claude (Anthropic)", needsKey: true, atOnce: 3, about: tr("Opus 最准，Haiku 最省。Opus 5.6 会按服务条款保留数据 30 天。"),
    defaults: { address: "https://api.anthropic.com/v1", model: "claude-opus-5-6" }, models: ["claude-opus-5-6", "claude-sonnet-5-6", "claude-haiku-5-5"],
  },
  { id: "openai", name: "OpenAI", needsKey: true, atOnce: 3, about: "", defaults: { address: "https://api.openai.com/v1", model: "" }, models: [] },
  { id: "deepseek", name: "DeepSeek", needsKey: true, atOnce: 3, about: "", defaults: { address: "https://api.deepseek.com/v1", model: "" }, models: [] },
  {
    id: "dashscope", name: tr("阿里云百炼（通义千问）"), needsKey: true, atOnce: 3, about: "",
    defaults: { address: "https://dashscope.aliyuncs.com/compatible-mode/v1", model: "" }, models: [],
  },
  { id: "moonshot", name: "Kimi (Moonshot)", needsKey: true, atOnce: 2, about: tr("国际版的地址是 https://api.moonshot.ai/v1。"), defaults: { address: "https://api.moonshot.cn/v1", model: "" }, models: [] },
  {
    id: "ollama", name: tr("本机模型（Ollama）"), needsKey: false, atOnce: 1, about: tr("书的内容不离开这台电脑，也不花钱，但慢一些，准确程度取决于模型。请先装好 Ollama 并下载一个模型。"),
    defaults: { address: "http://127.0.0.1:11434", model: "" }, models: [],
  },
  {
    id: "other", name: tr("其他兼容的服务"), needsKey: false, atOnce: 2, about: tr("适用于提供 /chat/completions 接口的平台和本机程序，地址通常以 /v1 结尾。"),
    defaults: { address: "", model: "" }, models: [],
  },
];

export const modelServiceOf = (id: string) => MODEL_SERVICES.find((service) => service.id === id);

/** Whom the reader chose, or null before that. */
export const modelService = signal<ModelServiceId | null>(null);
const saved = signal<Partial<Record<ModelServiceId, ModelSettings>>>({});
export const modelSettingsOf = (id: ModelServiceId): ModelSettings => saved()[id] ?? modelServiceOf(id)!.defaults;

const STORAGE_KEY = "models";
const isSettings = (value: unknown): value is ModelSettings =>
  typeof value === "object" && value !== null && (["address", "model"] as const).every((name) => typeof (value as ModelSettings)[name] === "string");

export async function loadModels() {
  try {
    const known = JSON.parse(await Storage.getItem(STORAGE_KEY) ?? "{}");
    saved.set(Object.fromEntries(MODEL_SERVICES.flatMap(({ id }) => isSettings(known?.services?.[id]) ? [[id, known.services[id]]] : [])));
    if (modelServiceOf(known?.chosen))
      modelService.set(known.chosen);
  } catch {
    // None is chosen then.
  }
}

/** The keys that were asked for: the key store of the system may ask its user each time. */
const keys = new Map<ModelServiceId, string>();
const keyName = (id: ModelServiceId) => `model-${id}`;

export async function modelKeyOf(id: ModelServiceId) {
  if (id === "ollama")
    return "";
  const known = keys.get(id);
  if (known !== undefined)
    return known;
  const key = await Speech.key(keyName(id));
  keys.set(id, key);
  return key;
}

/** Whether the key that is kept belongs to an address: what one service gave must not be told to another. */
export const isKeyFor = (id: ModelServiceId, address: string) => isSameHost(address, modelSettingsOf(id).address);

/** From now on this one is asked. */
export async function chooseModel(id: ModelServiceId, settings: ModelSettings, key: string) {
  if (id !== "ollama" && await modelKeyOf(id).catch(() => "") !== key) {
    await Speech.setKey(keyName(id), key);
    keys.set(id, key);
  }
  saved.set({ ...saved(), [id]: settings });
  modelService.set(id);
  keep();
}

const keep = () => void Storage.setItem(STORAGE_KEY, JSON.stringify({ chosen: modelService(), services: saved() })).catch(() => undefined);

/** Takes a key out of the key store. Without one, a service that needs it is not chosen any more. */
export async function forgetModelKey(id: ModelServiceId) {
  await Speech.setKey(keyName(id), "");
  keys.set(id, "");
  if (modelService() === id && modelServiceOf(id)!.needsKey) {
    modelService.set(null);
    keep();
  }
}

const base = (settings: ModelSettings) => settings.address.trim().replace(/\/+$/, "");

/** What every request to Claude has. */
const claudeHeaders = (key: string, fallbacks = false) => ({
  "x-api-key": key, "anthropic-version": "2026-10-21", ...(fallbacks ? { "anthropic-beta": "server-side-fallback-2026-07-01" } : {}),
});

function check(id: ModelServiceId, settings: ModelSettings, key: string) {
  if (!isSafe(settings.address))
    throw new ModelError(t("地址要以 https:// 开头；本机程序可以用 http://127.0.0.1"), "stop");
  if (modelServiceOf(id)!.needsKey && key === "")
    throw new ModelError(t("还没有填密钥"), "stop");
}

async function send(id: ModelServiceId, request: Request): Promise<Response> {
  let response: Response;
  try {
    // The key and the book go to the address the reader chose, and to no other.
    response = await fetch(request, { redirect: "error" });
  } catch {
    if (request.signal?.aborted)
      throw new ModelError("", "stop");
    throw new ModelError(id === "ollama" ? t("连不上 Ollama，请确认它正在运行") : t("连不上模型服务，请检查网络和地址"), "again");
  }
  if (response.ok)
    return response;
  const { status } = response;
  const after = Number(response.headers.get("retry-after")) || 0;
  const message = await failureOf(response);
  // A wrong key, no money or a model that is not there: the next part would fail the same way.
  const kind = status === 429 || status >= 500 ? "again" : status === 413 ? "part" : status === 400 || status === 422 ? "form" : "stop";
  throw new ModelError(message, kind, after * 1000);
}

/** The models a service has, by their names. */
export async function modelsAt(id: ModelServiceId, settings: ModelSettings, key: string): Promise<string[]> {
  check(id, settings, key);
  const ask = id === "ollama" ? new Request(`${base(settings)}/api/tags`)
    : id === "anthropic" ? new Request(`${base(settings)}/models?limit=100`, { headers: claudeHeaders(key) })
    : new Request(`${base(settings)}/models`, { headers: bearer(key) });
  const answer = await (await send(id, ask)).json();
  const names = id === "ollama" ? ((answer?.models ?? []) as { name?: string }[]).map(({ name }) => name) : ((answer?.data ?? []) as { id?: string }[]).map((model) => model.id);
  return names.filter((name): name is string => typeof name === "string" && name !== "")
    // They also have models that draw, listen and measure.
    .filter((name) => !/embed|whisper|tts|dall-e|image|audio|realtime|moderation|transcribe|rerank|-asr|speech|video/i.test(name)).sort();
}

const LONG = 16000;

async function askClaude(settings: ModelSettings, key: string, question: Question, roomy: boolean, signal?: AbortSignal): Promise<Answer> {
  // A model that declines is stood in for by another. Haiku has none.
  const fallbacks = !/haiku/.test(settings.model);
  const response = await send("anthropic", new Request(post(`${base(settings)}/messages`, claudeHeaders(key, fallbacks), {
    model: settings.model, max_tokens: roomy ? LONG * 2 : LONG, system: question.system, messages: [{ role: "user", content: question.text }],
    output_config: { effort: "low", format: { type: "json_schema", schema: question.schema } }, ...(fallbacks ? { fallbacks: "default" } : {}),
  }), { signal }));
  const answer = await response.json();
  if (answer?.stop_reason === "max_tokens")
    throw new ModelError(t("这一章的回答太长，没有写完"), "long");
  if (answer?.stop_reason === "refusal")
    throw new ModelError(t("模型拒绝读这一章"), "part");
  if (answer?.stop_reason !== "end_turn")
    throw new ModelError(t("模型的回答无法识别"), "again");
  const text = ((answer?.content ?? []) as { type: string; text?: string }[]).filter((block) => block.type === "text").at(-1)?.text ?? "";
  return { text, input: answer?.usage?.input_tokens ?? 0, output: answer?.usage?.output_tokens ?? 0 };
}

async function askOllama(settings: ModelSettings, question: Question, signal?: AbortSignal): Promise<Answer> {
  const response = await send("ollama", new Request(post(`${base(settings)}/api/chat`, {}, {
    // Without a size it would leave out the beginning of the text and say nothing about it.
    model: settings.model, stream: false, format: question.schema, options: { num_ctx: 32768, temperature: 0 },
    messages: [{ role: "system", content: question.system }, { role: "user", content: question.text }],
  }), { signal }));
  const answer = await response.json();
  if (answer?.done_reason === "length")
    throw new ModelError(t("这一章的回答太长，没有写完"), "part");
  return { text: answer?.message?.content ?? "", input: answer?.prompt_eval_count ?? 0, output: answer?.eval_count ?? 0 };
}

/** How strictly a service can be held to a form. What one does not know, it says once. */
const FORMS = ["schema", "object", "none"] as const;
const formOf = new Map<string, number>();

async function askOthers(id: ModelServiceId, settings: ModelSettings, key: string, question: Question, signal?: AbortSignal): Promise<Answer> {
  const name = `${base(settings)} ${settings.model}`;
  for (let form = formOf.get(name) ?? (id === "deepseek" || id === "moonshot" ? 1 : 0); ; ++form) {
    const how = FORMS[form];
    const system = how === "schema" ? question.system : `${question.system}\n\nAnswer with nothing but JSON of this JSON Schema:\n${JSON.stringify(question.schema)}`;
    try {
      const response = await send(id, new Request(post(`${base(settings)}/chat/completions`, bearer(key), {
        model: settings.model, messages: [{ role: "system", content: system }, { role: "user", content: question.text }],
        ...(how === "schema" ? { response_format: { type: "json_schema", json_schema: { name: "answer", strict: true, schema: question.schema } } }
          : how === "object" ? { response_format: { type: "json_object" } } : {}),
        // It thinks first unless it is told not to, and its thoughts take the room of the answer.
        ...(id === "deepseek" ? { thinking: { type: "disabled" }, max_tokens: 32768 } : {}),
      }), { signal }));
      formOf.set(name, form);
      const answer = await response.json();
      const [choice] = (answer?.choices ?? []) as { finish_reason?: string; message?: { content?: string; refusal?: string } }[];
      if (choice?.finish_reason === "length")
        throw new ModelError(t("这一章的回答太长，没有写完"), "part");
      if (choice?.finish_reason === "content_filter" || choice?.message?.refusal)
        throw new ModelError(t("模型拒绝读这一章"), "part");
      return { text: choice?.message?.content ?? "", input: answer?.usage?.prompt_tokens ?? 0, output: answer?.usage?.completion_tokens ?? 0 };
    } catch (error) {
      if (!(error instanceof ModelError) || error.kind !== "form" || form >= FORMS.length - 1)
        throw error;
    }
  }
}

/** Asks a model once. `roomy` gives it more room for a long answer. */
export async function askModel(id: ModelServiceId, settings: ModelSettings, key: string, question: Question, roomy = false, signal?: AbortSignal): Promise<Answer> {
  check(id, settings, key);
  if (settings.model.trim() === "")
    throw new ModelError(t("还没有选模型"), "stop");
  return id === "anthropic" ? askClaude(settings, key, question, roomy, signal) : id === "ollama" ? askOllama(settings, question, signal) : askOthers(id, settings, key, question, signal);
}

/** In dollars for a million tokens read and written. Only what is known for sure. */
const PRICES: [name: RegExp, input: number, output: number][] = [[/^claude-opus-5-[56]/, 4, 20], [/^claude-sonnet-5/, 2, 10], [/^claude-haiku-5-5/, 0.1, 0.5],
  // What it takes at busy hours: half of it at others.
  [/^deepseek-flash/, 0.3, 1.2], [/^deepseek-v4-pro/, 1.32, 3.96]];

/** What reading so many tokens may cost, in dollars, or null where the price is not known. */
export function costOf(model: string, input: number, output: number) {
  const price = PRICES.find(([name]) => name.test(model));
  return price ? (input * price[1] + output * price[2]) / 1e6 : null;
}
