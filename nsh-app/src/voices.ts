import { t, tr } from "./i18n";
import { AudioPlayer, signal, Storage } from "nsh";
import { Speech } from "ultra-reader-native";

/**
 * The voices that are no part of the system: those of a service the reader has a key for, and those of an open source
 * program on the reader's own computer. Nothing is sent to a service before the reader has chosen it.
 */
export type ServiceId = "local" | "minimax" | "elevenlabs" | "azure" | "dashscope" | "openai";
export interface ServiceVoice { id: string; name: string }

/** What the reader set for a service. Its key is not among it: that is in the key store of the system. */
export interface ServiceSettings { address: string; model: string; voice: string }

interface Said { settings: ServiceSettings; key: string; text: string; language: string }

interface Service {
  id: ServiceId;
  name: string;
  /** What is said about it where it is chosen. */
  about: string;
  defaults: ServiceSettings;
  models: string[];
  voices: ServiceVoice[];
  needsKey: boolean;
  /** Where the address has something of the reader's own in it. */
  addressIsOwn?: boolean;
  ask: (said: Said) => Request;
  /** The sound in the answer. Most answer with nothing else. */
  read?: (response: Response) => Promise<Uint8Array>;
  /** Asks for the voices there are. */
  list?: (settings: ServiceSettings, key: string) => Promise<ServiceVoice[]>;
}

const JSON_TYPE = { "Content-Type": "application/json" };
export const bearer = (key: string): Record<string, string> => key === "" ? {} : { Authorization: `Bearer ${key}` };
export const post = (url: string, headers: Record<string, string>, body: unknown) =>
  new Request(url, { method: "POST", headers: { ...JSON_TYPE, ...headers }, body: JSON.stringify(body) });
const at = (settings: ServiceSettings, path: string) => settings.address.trim().replace(/\/+$/, "").replace(/\/v[12]$/, "") + path;

async function json(response: Response) {
  if (!response.ok)
    throw new Error(await failureOf(response));
  return response.json();
}

/** `/v1/audio/speech`, which servers of many makers answer to, those on the reader's own computer among them. */
const speechOf = ({ settings, key, text }: Said) =>
  post(at(settings, "/v1/audio/speech"), bearer(key), { model: settings.model, input: text, voice: settings.voice, response_format: "mp3" });

async function voicesOf(settings: ServiceSettings, key: string): Promise<ServiceVoice[]> {
  const answer = await json(await fetch(at(settings, "/v1/audio/voices"), { headers: bearer(key), redirect: "error" }));
  return ((answer?.voices ?? []) as (string | { id?: string; name?: string })[])
    .map((voice) => typeof voice === "string" ? voice : voice.id ?? voice.name ?? "").filter(Boolean).map((id) => ({ id, name: id }));
}

export function bytesOfHex(hex: string) {
  if (hex.length % 2 !== 0 || /[^0-9a-f]/i.test(hex))
    throw new Error(t("声音服务的回答无法识别"));
  return Uint8Array.from({ length: hex.length / 2 }, (_, index) => parseInt(hex.slice(index * 2, index * 2 + 2), 16));
}

const escaped = (text: string) => text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&apos;");

export const SERVICES: Service[] = [
  {
    id: "local", name: tr("本机开源语音"), needsKey: false,
    about: tr("由你电脑上的语音程序合成，不联网，也不用密钥。推荐开源的 Kokoro（Apache 2.0），先按它的说明装好并运行 Kokoro-FastAPI。"),
    defaults: { address: "http://127.0.0.1:8880", model: "kokoro", voice: "zf_xiaoxiao" }, models: ["kokoro"],
    voices: [
      ...["zf_xiaoxiao", "zf_xiaobei", "zf_xiaoni", "zf_xiaoyi", "zm_yunxi", "zm_yunjian", "zm_yunxia", "zm_yunyang", "af_heart", "af_bella", "am_michael", "bf_emma"].map((id) => ({ id, name: id })),
    ],
    ask: speechOf, list: voicesOf,
  },
  {
    id: "minimax", name: "MiniMax", needsKey: true, about: tr("中文自然，也会说多种语言。国内和国际版的地址不同，请按你的账号填写。"),
    defaults: { address: "https://api.minimax.io", model: "speech-2.8-turbo", voice: "Chinese (Mandarin)_Lyrical_Voice" },
    models: ["speech-2.8-turbo", "speech-2.8-hd", "speech-2.6-turbo", "speech-2.6-hd", "speech-02-turbo", "speech-02-hd"],
    voices: ["Chinese (Mandarin)_Lyrical_Voice", "Chinese (Mandarin)_News_Anchor", "Chinese (Mandarin)_Reliable_Executive", "English_Graceful_Lady", "English_Insightful_Speaker"].map((id) => ({ id, name: id })),
    ask: ({ settings, key, text }) => post(at(settings, "/v1/t2a_v2"), bearer(key), {
      model: settings.model, text, stream: false, output_format: "hex", voice_setting: { voice_id: settings.voice, speed: 1, vol: 1, pitch: 0 },
      audio_setting: { sample_rate: 32000, format: "mp3", bitrate: 128000, channel: 1 },
    }),
    read: async (response) => {
      const answer = await response.json();
      // It says that something went wrong inside an answer that says all is well.
      if (answer?.base_resp?.status_code !== 0)
        throw new Error(`MiniMax ${answer?.base_resp?.status_code ?? ""}: ${answer?.base_resp?.status_msg ?? ""}`);
      return bytesOfHex(answer?.data?.audio ?? "");
    },
    list: async (settings, key) => {
      const answer = await json(await fetch(post(at(settings, "/v1/get_voice"), bearer(key), { voice_type: "system" }), { redirect: "error" }));
      if (answer?.base_resp && answer.base_resp.status_code !== 0)
        throw new Error(`MiniMax ${answer.base_resp.status_code}: ${answer.base_resp.status_msg ?? ""}`);
      return ((answer?.system_voice ?? []) as { voice_id: string; voice_name?: string }[]).map((voice) => ({ id: voice.voice_id, name: voice.voice_name || voice.voice_id }));
    },
  },
  {
    id: "elevenlabs", name: "ElevenLabs", needsKey: true, about: tr("外语尤其自然。填好密钥后点“刷新声音列表”。"),
    defaults: { address: "https://api.elevenlabs.io", model: "eleven_multilingual_v2", voice: "" }, models: ["eleven_multilingual_v2"], voices: [],
    ask: ({ settings, key, text }) => post(
      at(settings, `/v1/text-to-speech/${encodeURIComponent(settings.voice)}?output_format=mp3_44100_128`), { "xi-api-key": key }, { text, model_id: settings.model },
    ),
    list: async (settings, key) => {
      const answer = await json(await fetch(at(settings, "/v2/voices?page_size=100"), { headers: { "xi-api-key": key }, redirect: "error" }));
      return ((answer?.voices ?? []) as { voice_id: string; name: string }[]).map((voice) => ({ id: voice.voice_id, name: voice.name }));
    },
  },
  {
    id: "azure", name: "Azure", needsKey: true, addressIsOwn: true, about: tr("把地址里的 eastasia 换成你的资源所在的区域。"),
    defaults: { address: "https://eastasia.tts.speech.microsoft.com", model: "", voice: "zh-CN-XiaoxiaoNeural" }, models: [],
    voices: ["zh-CN-XiaoxiaoNeural", "zh-CN-YunxiNeural", "zh-CN-YunyangNeural", "en-US-JennyNeural", "en-US-GuyNeural"].map((id) => ({ id, name: id })),
    ask: ({ settings, key, text }) => new Request(at(settings, "/cognitiveservices/v1"), {
      method: "POST",
      headers: { "Content-Type": "application/ssml+xml", "Ocp-Apim-Subscription-Key": key, "X-Microsoft-OutputFormat": "audio-24khz-96kbitrate-mono-mp3", "User-Agent": "reader" },
      body: `<speak version="1.0" xml:lang="${escaped(settings.voice.split("-").slice(0, 2).join("-") || "en-US")}"><voice name="${escaped(settings.voice)}">${escaped(text)}</voice></speak>`,
    }),
    list: async (settings, key) => {
      const answer = await json(await fetch(at(settings, "/cognitiveservices/voices/list"), { headers: { "Ocp-Apim-Subscription-Key": key }, redirect: "error" }));
      return (answer as { ShortName: string; LocalName?: string }[]).map((voice) => ({ id: voice.ShortName, name: voice.LocalName ? `${voice.LocalName} · ${voice.ShortName}` : voice.ShortName }));
    },
  },
  {
    id: "dashscope", name: tr("阿里云百炼 CosyVoice"), needsKey: true, addressIsOwn: true, about: tr("把地址里的 WorkspaceId 换成你的业务空间 ID。"),
    defaults: { address: "https://WorkspaceId.cn-beijing.maas.aliyuncs.com", model: "cosyvoice-v3-flash", voice: "longanyang" }, models: ["cosyvoice-v3-flash"],
    voices: ["longanyang", "longanhuan_v3", "longxiaochun_v3", "longanwen_v3", "longshuo_v3", "longyue_v3", "longjiayi_v3"].map((id) => ({ id, name: id })),
    ask: ({ settings, key, text }) => post(at(settings, "/api/v1/services/audio/tts/SpeechSynthesizer"), bearer(key), {
      model: settings.model, input: { text, voice: settings.voice, format: "mp3", sample_rate: 24000 },
    }),
    read: async (response) => {
      const url = (await response.json())?.output?.audio?.url;
      if (typeof url !== "string" || !/^https?:/.test(url))
        throw new Error(t("声音服务的回答无法识别"));
      // The key is for the service, not for the place its files are kept at.
      const sound = await fetch(url.replace(/^http:/, "https:"));
      if (!sound.ok)
        throw new Error(await failureOf(sound));
      return new Uint8Array(await sound.arrayBuffer());
    },
  },
  {
    id: "openai", name: tr("其他兼容的服务"), needsKey: false, addressIsOwn: true, about: tr("适用于提供 /v1/audio/speech 接口的平台。地址、模型和声音按平台的说明填写。"),
    defaults: { address: "", model: "", voice: "" }, models: [], voices: [], ask: speechOf, list: voicesOf,
  },
];

export const serviceOf = (id: string) => SERVICES.find((service) => service.id === id);

/** Whose voice reads: the system's, or a service's. */
export const source = signal<"system" | ServiceId>("system");
const saved = signal<Partial<Record<ServiceId, ServiceSettings>>>({});
export const settingsOf = (id: ServiceId): ServiceSettings => saved()[id] ?? serviceOf(id)!.defaults;

const STORAGE_KEY = "voices";

const isSettings = (value: unknown): value is ServiceSettings =>
  typeof value === "object" && value !== null && (["address", "model", "voice"] as const).every((name) => typeof (value as ServiceSettings)[name] === "string");

export async function loadVoices() {
  try {
    const known = JSON.parse(await Storage.getItem(STORAGE_KEY) ?? "{}");
    saved.set(Object.fromEntries(SERVICES.flatMap(({ id }) => isSettings(known?.services?.[id]) ? [[id, known.services[id]]] : [])));
    if (serviceOf(known?.source))
      source.set(known.source);
  } catch {
    // The voices of the system do.
  }
}

function keep() {
  void Storage.setItem(STORAGE_KEY, JSON.stringify({ source: source(), services: saved() })).catch(() => undefined);
}

export function chooseSystem() {
  source.set("system");
  keep();
}

/** Whether two addresses are of one server. */
export function isSameHost(one: string, other: string) {
  try {
    return new URL(one.trim()).origin === new URL(other.trim()).origin;
  } catch {
    return false;
  }
}

/** Said where a key is kept for an address the reader has changed. */
export const OTHER_ADDRESS = tr("换了地址：已保存的密钥不会发给新地址。要用请重新填写，确定后原来的会被忘掉。");

/** Whether the key that is kept belongs to an address: what one service gave must not be told to another. */
export const isVoiceKeyFor = (id: ServiceId, address: string) => isSameHost(address, settingsOf(id).address);

/** From now on this service reads: what is read aloud goes to it. */
export async function chooseService(id: ServiceId, settings: ServiceSettings, key: string) {
  await setKey(id, key);
  saved.set({ ...saved(), [id]: settings });
  source.set(id);
  keep();
}

/** The keys that were asked for: the key store of the system may ask its user each time. */
const keys = new Map<ServiceId, string>();

export async function keyOf(id: ServiceId) {
  if (id === "local")
    return "";
  const known = keys.get(id);
  if (known !== undefined)
    return known;
  const key = await Speech.key(id);
  keys.set(id, key);
  return key;
}

/** Takes a key out of the key store. A service that needs it does not read any more then. */
export async function forgetVoiceKey(id: ServiceId) {
  await Speech.setKey(id, "");
  keys.set(id, "");
  if (source() === id && serviceOf(id)!.needsKey)
    chooseSystem();
}

async function setKey(id: ServiceId, key: string) {
  if (id === "local" || await keyOf(id).catch(() => "") === key)
    return;
  await Speech.setKey(id, key);
  keys.set(id, key);
}

/** Why a service did not do as it was asked, without what was sent to it. */
export async function failureOf(response: Response) {
  const text = await response.text().catch(() => "");
  const detail = (() => {
    try {
      const answer = JSON.parse(text);
      const found = answer?.error?.message ?? answer?.detail?.message ?? answer?.detail ?? answer?.message ?? answer?.error;
      return typeof found === "string" ? found : "";
    } catch {
      return "";
    }
  })();
  if (response.status === 401 || response.status === 403)
    return t("密钥不对，或者没有权限（{0}）", response.status);
  if (response.status === 429)
    return t("请求太多，或者额度用完了");
  return detail === "" ? t("服务器回答 {0}", response.status) : `${detail.slice(0, 200)} (${response.status})`;
}

/** An address on another computer has to be a safe one: a key and the text of a book go there. */
export const isSafe = (address: string) => {
  try {
    const { protocol, hostname } = new URL(address);
    return protocol === "https:" || (protocol === "http:" && /^(localhost|127\.0\.0\.1|\[::1\])$/.test(hostname));
  } catch {
    return false;
  }
};

/** Has a sentence said by a service. */
export async function synthesize(id: ServiceId, said: Said): Promise<Uint8Array> {
  const service = serviceOf(id)!;
  if (!isSafe(said.settings.address))
    throw new Error(t("地址要以 https:// 开头；本机程序可以用 http://127.0.0.1"));
  if (service.needsKey && said.key === "")
    throw new Error(t("还没有填密钥"));
  if (said.settings.voice === "")
    throw new Error(t("还没有选声音"));
  let response: Response;
  try {
    response = await fetch(service.ask(said), { redirect: "error" });
  } catch {
    throw new Error(id === "local" ? t("连不上本机的语音程序，请确认它正在运行") : t("连不上声音服务，请检查网络和地址"));
  }
  if (!response.ok)
    throw new Error(await failureOf(response));
  const sound = service.read ? await service.read(response) : new Uint8Array(await response.arrayBuffer());
  if (sound.length < 64)
    throw new Error(t("声音服务的回答无法识别"));
  return sound;
}

export async function voicesAt(id: ServiceId, settings: ServiceSettings, key: string) {
  const service = serviceOf(id)!;
  if (!service.list)
    return service.voices;
  if (!isSafe(settings.address))
    throw new Error(t("地址要以 https:// 开头；本机程序可以用 http://127.0.0.1"));
  return service.list(settings, key);
}

/** A name for a sentence in a voice, the same each time. */
export function nameOf(id: string, settings: ServiceSettings, text: string) {
  const whole = [id, settings.address, settings.model, settings.voice, text].join("\n");
  const hash = (seed: number) => {
    let [a, b] = [0xdeadbeef ^ seed, 0x41c6ce57 ^ seed];
    for (let index = 0; index < whole.length; ++index) {
      const code = whole.charCodeAt(index);
      a = Math.imul(a ^ code, 2654435761);
      b = Math.imul(b ^ code, 1597334677);
    }
    a = Math.imul(a ^ (a >>> 16), 2246822507) ^ Math.imul(b ^ (b >>> 13), 3266489909);
    b = Math.imul(b ^ (b >>> 16), 2246822507) ^ Math.imul(a ^ (a >>> 13), 3266489909);
    return (b >>> 0).toString(16).padStart(8, "0") + (a >>> 0).toString(16).padStart(8, "0");
  };
  return `${id}-${hash(0)}${hash(0x9e3779b9)}.mp3`;
}

/** As base64, piece by piece: a sound is too long for one call. */
export function base64(bytes: Uint8Array) {
  const PIECE = 0x6000;
  const parts: string[] = [];
  for (let from = 0; from < bytes.length; from += PIECE)
    parts.push(btoa(String.fromCharCode(...bytes.subarray(from, from + PIECE))));
  return parts.join("");
}

/** What is being fetched: a sentence that is asked for ahead is not asked for twice. */
const fetching = new Map<string, Promise<string>>();

/** The file with a sentence in the voice that was chosen: as it was said before, or as it is said now. */
function fileOf(text: string, language: string): Promise<string> {
  const id = source() as ServiceId;
  const settings = settingsOf(id);
  const name = nameOf(id, settings, text);
  const running = fetching.get(name);
  if (running)
    return running;
  const file = (async () => {
    const kept = await Speech.kept(name).catch(() => "");
    return kept || Speech.keep(name, base64(await synthesize(id, { settings, key: await keyOf(id), text, language })));
  })();
  fetching.set(name, file);
  void file.catch(() => undefined).finally(() => fetching.delete(name));
  return file;
}

/** Has the next sentences ready, so that one follows the other without a gap. A failure is told when they are due. */
export function prepare(sentences: { text: string; language: string }[]) {
  if (source() !== "system")
    sentences.forEach(({ text, language }) => void fileOf(text, language).catch(() => undefined));
}

let playing: { player: AudioPlayer; over: (whole: boolean) => void } | null = null;
let turn = 0;

/** Says a sentence in the voice of the service, and answers whether it was said to its end. */
export async function sayWithService(text: string, language: string, rate: number): Promise<boolean> {
  const mine = ++turn;
  silence();
  const file = await fileOf(text, language);
  if (mine !== turn)
    return false;
  return playFile(file, rate);
}

export function playFile(file: string, rate: number): Promise<boolean> {
  silence();
  const address = file.startsWith("/") ? `file://${file.split("/").map(encodeURIComponent).join("/")}` : file;
  const player = new AudioPlayer(address, { rate: Math.max(0.5, Math.min(2, rate)) });
  return new Promise<boolean>((resolve, reject) => {
    let done = false;
    const finish = (then: () => void) => {
      if (done)
        return;
      done = true;
      if (playing?.player === player)
        playing = null;
      then();
      player.dispose();
    };
    playing = { player, over: (whole) => finish(() => resolve(whole)) };
    player.on("end", () => finish(() => resolve(true)));
    player.on("error", ({ message }) => finish(() => reject(new Error(message))));
    void player.play().catch((error: unknown) => finish(() => reject(error)));
  });
}

function silence() {
  playing?.over(false);
}

export function stopService() {
  ++turn;
  silence();
}

/** The pace of what is being said now. */
export function setServiceRate(rate: number) {
  if (playing)
    playing.player.rate = Math.max(0.5, Math.min(2, rate));
}
