import { batch, signal, Storage } from "nsh";
import { Knowledge } from "ultra-reader-native";
import { t, tr } from "./i18n";
import { giftOf, host, known, takeGiven } from "./knowledge";
import { errorText } from "./store";
import { isSafe } from "./voices";

/** What was given of a book, with the secret that takes it back, which stays on this computer: the server gets
 *  its hash. It is kept before anything is sent, with no `id` until the server answers. `of` stands for the content. */
export interface Gift { server: string; id: string; secret: string; title: string; at: number; of?: string }
export interface Findings { claims: { kind: string; name: string }[]; links: unknown[] }
export interface Offer { title: string; author: string; model: string; entities: number; relations: number; text: string }

const PLACE = "commons";
export const serverAddress = signal("");
const all = signal<Gift[]>([]);
/** Those the server has for certain. */
export const gifts = () => all().filter((one) => one.id !== "");

const isGift = (one: unknown): one is Gift => {
  const gift = one as Partial<Gift> | null;
  return typeof gift?.server === "string" && typeof gift.id === "string" && typeof gift.secret === "string" && typeof gift.title === "string";
};

export async function loadCommons() {
  try {
    const kept = JSON.parse(await Storage.getItem(PLACE) ?? "{}") as { address?: unknown; gifts?: unknown };
    batch(() => {
      serverAddress.set(typeof kept.address === "string" ? kept.address : "");
      all.set(Array.isArray(kept.gifts) ? kept.gifts.filter(isGift) : []);
    });
  } catch {
    // Without it there is only no server yet.
  }
}

const save = () => Storage.setItem(PLACE, JSON.stringify({ address: serverAddress(), gifts: all() }));

export function setServer(address: string) {
  serverAddress.set(address.trim().replace(/\/+$/, ""));
  void save();
}

/** Why the server did not take it, in words for the reader. */
const REASONS: Record<string, string> = {
  format: tr("服务器用的是另一个版本的格式"), licence: tr("服务器不接受这个许可"), empty: tr("这本书还没有可以贡献的内容"), too_much: tr("内容太多，服务器不收"),
  long_text: tr("有的说明太长，像是原文，服务器不收"), quotation: tr("里面带有原文，服务器不收"), broken: tr("内容不完整，服务器不收"),
  too_often: tr("贡献得太频繁，请过一小时再试"), unknown: tr("服务器上没有找到"), failed: tr("服务器出错了，请稍后再试"),
  full: tr("服务器出错了，请稍后再试"), enough: tr("你在这台服务器上的贡献已经到了上限，先撤回一些，或等管理者看过之后再试"),
};

/** The server got it and does not want it, which asking again would not change. */
class Refused extends Error {}

async function ask(path: string, body?: string, server = serverAddress(), headers: Record<string, string> = {}) {
  if (server === "")
    throw new Error(t("还没有填服务器地址"));
  if (!isSafe(server))
    throw new Error(t("地址要以 https:// 开头；本机程序可以用 http://127.0.0.1"));
  let response: Response;
  try {
    response = await fetch(`${server}/v1/${path}`, { redirect: "error", ...(body === undefined ? {} : { method: "POST", headers: { "Content-Type": "application/json", ...headers }, body }) });
  } catch (error) {
    throw new Error(t("连不上服务器：{0}", errorText(error)));
  }
  const text = await response.text();
  let answer: Record<string, unknown> | null = null;
  try {
    answer = JSON.parse(text);
  } catch {
    // Told below.
  }
  if (response.status === 404 && answer?.error === "unknown")
    return null;
  if (!response.ok || !answer) {
    const reason = typeof answer?.error === "string" ? REASONS[answer.error] : undefined;
    const message = reason ? t(reason) : t("服务器的回答无法识别（{0}）", response.status);
    throw answer && response.status >= 400 && response.status < 500 && response.status !== 408 ? new Refused(message) : new Error(message);
  }
  return { answer, text };
}

/** What others gave of the open book, or null when nobody did. Nothing is taken yet. */
export async function offerOf(file: string): Promise<Offer | null> {
  const key = await Knowledge.key(host.title(), known()?.author ?? "");
  const found = await ask(`books/${encodeURIComponent(key)}?file=${encodeURIComponent(file)}`);
  if (!found)
    return null;
  const { book, model, findings } = found.answer as { book?: { title?: string; author?: string }; model?: string; findings?: Partial<Findings> };
  if (!Array.isArray(findings?.claims) || !Array.isArray(findings.links))
    throw new Error(t("服务器的回答无法识别（{0}）", 200));
  return { title: `${book?.title ?? ""}`, author: `${book?.author ?? ""}`, model: `${model ?? ""}`, entities: findings.claims.length, relations: findings.links.length, text: found.text };
}

/** Puts what others gave with what is known of the book, or takes it away again for an empty text. */
export async function takeOffer(offer: Offer | null) {
  try {
    await takeGiven(offer?.text ?? "");
  } catch (error) {
    const reason = REASONS[errorText(error).replace(/^.*: /, "")];
    throw reason ? new Error(t(reason)) : error;
  }
}

/** What would be given, for the reader to see before it is. */
export async function draftOf(): Promise<{ text: string; findings: Findings; title: string; author: string; model: string }> {
  try {
    const text = await giftOf();
    const { findings, book, model } = JSON.parse(text);
    return { text, findings, title: book.title, author: book.author, model };
  } catch (error) {
    const reason = REASONS[errorText(error).replace(/^.*: /, "")];
    throw reason ? new Error(t(reason)) : error;
  }
}

const hashOf = (text: string) => crypto.createHash("sha256").update(text).digest("hex");

/** Gives it. Tells whether it is handed out already. */
export async function give(text: string, title: string) {
  const server = serverAddress();
  const of = hashOf(text);
  const known = all().find((one) => one.server === server && one.of === of);
  const mine = known ?? { server, id: "", secret: crypto.randomBytes(24).toString("hex"), title, at: Date.now(), of };
  const put = (now: Gift | null) => {
    all.update((gifts) => [...gifts.filter((one) => one.server !== server || one.of !== of), ...(now ? [now] : [])]);
    return save();
  };
  // Should the answer get lost, giving the same again finds it.
  if (!known)
    await put(mine);
  const found = await ask("contributions", text, server, { "X-Secret-SHA256": hashOf(mine.secret) }).catch(async (error: unknown) => {
    if (error instanceof Refused && mine.id === "")
      await put(null);
    throw error;
  });
  const { id, state, yours } = (found?.answer ?? {}) as { id?: string; state?: string; yours?: boolean };
  if (typeof id !== "string")
    throw new Error(t("服务器的回答无法识别（{0}）", 200));
  // Someone else may have given the very same.
  await put(yours === false ? null : { ...mine, id });
  if (state === "rejected")
    throw new Error(t("服务器的管理者看过这份内容，没有收下。"));
  return state === "accepted" ? "accepted" as const : "pending" as const;
}

export async function takeBack(gift: Gift) {
  await ask(`contributions/${encodeURIComponent(gift.id)}/withdraw`, JSON.stringify({ secret: gift.secret }), gift.server);
  // One the server does not know is gone too.
  all.update((gifts) => gifts.filter((one) => one !== gift));
  await save();
}
