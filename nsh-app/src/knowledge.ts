import { batch, computed, effect, signal } from "nsh";
import { toast } from "nsh-omarchy";
import { Knowledge, Pdf } from "ultra-reader-native";
import { t, tr } from "./i18n";
import { askModel, ModelError, modelKeyOf, modelService, modelServiceOf, modelSettingsOf } from "./models";
import type { ModelServiceId, ModelSettings, Question } from "./models";
import { documentId, documentTitle, errorText, currentPage, jumpToSpot, pagePlaces, pages, plainId, spotted, textOrigins } from "./store";
import type { PageRect } from "./types";

/** What a book tells of, as the native side keeps it. The words for it stand here. */
export type EntityKind = "person" | "group" | "place" | "event" | "thing" | "work" | "idea";
export type TieName = "family" | "social" | "power" | "conflict" | "takes_part" | "at" | "part_of" | "causes" | "before" | "has" | "other";
export interface Entity {
  id: string; kind: EntityKind; name: string; sort: string; aliases: string[]; about: string; time: string; weight: number;
  /** The part it is told of first. */
  part: number | null;
  /** And where in it. */
  at: [number, number, number] | null;
  x?: number; y?: number;
}
export interface TextPlace { part: number; spot: [number, number]; from: number; to: number; quote?: string; count?: number }
export interface Relation { from: string; to: string; tie: TieName; label: string; about: string; concluded: boolean; places: TextPlace[] }
export interface EntityDetails extends Entity {
  relations: (Relation & { other: Pick<Entity, "id" | "kind" | "name" | "part"> })[];
  evidence: TextPlace[]; mentions: TextPlace[]; elsewhere: { book: string; title: string; about: string }[];
}
export interface Graph { entities: Entity[]; relations: Relation[] }
export interface KnownPart { title: string; piece: number; pieces: number; size: number; read: boolean }
export interface Known { parts: KnownPart[]; author: string; model: string; across: boolean; given: boolean; entities: number; relations: number }

export const KINDS: EntityKind[] = ["person", "group", "place", "event", "thing", "work", "idea"];
export const KIND_NAMES: Record<EntityKind, string> = {
  person: tr("人物"), group: tr("群体"), place: tr("地点"), event: tr("事件"), thing: tr("事物"), work: tr("作品"), idea: tr("概念"),
};
export const TIE_NAMES: Record<TieName, string> = {
  family: tr("亲属"), social: tr("交往"), power: tr("上下级"), conflict: tr("对立"), takes_part: tr("参与"), at: tr("所在"), part_of: tr("属于"),
  causes: tr("导致"), before: tr("早于"), has: tr("拥有"), other: tr("相关"),
};

/** Of the open document, or null before it was looked at. */
export const known = signal<Known | null>(null);
export const entities = signal<Entity[]>([]);
/** The one that is looked at, by its id. */
export const chosen = signal("");
export const details = signal<EntityDetails | null>(null);
export const hasKnowledge = computed(() => entities().length > 0);

/** The open document, of a computer's reader or, where `Phone.tsx` says so, of a phone's. */
export const host = {
  /** The document as a PDF is the same as the one set as a book. */
  id: () => plainId(documentId()),
  title: () => documentTitle(),
  isOpen: () => documentId() !== "" && pages().length > 0,
  /** The place the open page begins with, or the page of a PDF it is from. */
  here: () => ({ place: textOrigins().length === 0 ? pagePlaces()[currentPage() - 1] ?? "" : "", page: textOrigins()[currentPage() - 1] ?? currentPage() - 1 }),
  go: (page: number, rect: PageRect | undefined) => jumpToSpot(page, rect),
  /** Whether what is known of it is on the screen. */
  isShown: () => knowledgeOpen(),
};
const theDocument = () => host.id();

/** The knowledge of the book fills the window. */
export const knowledgeOpen = signal(false);

const forgetShown = () => batch(() => {
  known.set(null);
  entities.set([]);
  chosen.set("");
  details.set(null);
});

const parse = <T>(text: string): T | null => text === "" ? null : JSON.parse(text) as T;

/** Shows what is known now, if the document is still the one that is open. */
async function show(id: string, about: Known) {
  const all = about.entities === 0 ? [] : parse<Entity[]>(await Knowledge.entities(id)) ?? [];
  if (id !== theDocument())
    return;
  batch(() => {
    known.set(about);
    entities.set(all);
    if (chosen() !== "" && !all.some((one) => one.id === chosen()))
      chosen.set("");
  });
}

/** Looks at the open document. Its text is cut into parts at the first time. */
export async function openKnowledge() {
  const id = theDocument();
  if (id === "" || known())
    return;
  const about = parse<Known>(await Knowledge.open(id, host.title()));
  if (about)
    await show(id, about);
}

/** Everything about the chosen one follows the choice, and what is found meanwhile. */
export function watchKnowledge() {
  effect(() => {
    const of = chosen();
    const about = known();
    const id = theDocument();
    if (of === "" || !about) {
      queueMicrotask(() => details.set(null));
      return;
    }
    void Knowledge.details(id, of).then((text) => {
      if (chosen() === of && id === theDocument())
        details.set(parse<EntityDetails>(text));
    }, () => undefined);
  });
}

/** A book that was read before shows what is known of it as soon as it opens. */
export function watchOpened() {
  let last = "";
  effect(() => {
    const [id, isOpen] = [host.id(), host.isOpen()];
    queueMicrotask(() => {
      if (id !== last)
        forgetShown();
      last = id;
      // The text of a book nobody asked about is not gone through.
      if (isOpen && id === host.id() && Knowledge.isKnown(id))
        void openKnowledge().catch(() => undefined);
    });
  });
}

export const partTitle = (number: number | null | undefined) => {
  const part = number === null || number === undefined ? undefined : known()?.parts[number];
  if (!part)
    return "";
  const title = part.title === "" ? t("第 {0} 部分", (number ?? 0) + 1) : part.title;
  return part.pieces > 1 ? t("{0}（{1}/{2}）", title, part.piece, part.pieces) : title;
};

/** The part the open page is in. */
export async function partHere() {
  const { place, page } = host.here();
  const found = /^(\d+):(\d+):(\d+)/.exec(place);
  const [section, block, offset] = found ? found.slice(1).map(Number) : [page, 0, 0];
  return parse<number>(await Knowledge.part(theDocument(), section, block, offset)) ?? 0;
}

let fading: ReturnType<typeof setTimeout> | undefined;

/** To a place in the text, with the words marked for a moment. */
export async function jumpToText(place: TextPlace) {
  const found = parse<{ page: number; rects: PageRect[] }>(await Knowledge.place(theDocument(), place.part, place.spot[0], place.spot[1], place.from, place.to));
  if (!found) {
    toast({ id: "knowledge", title: t("在书里找不到这一处"), kind: "error", timeout: 2500 });
    return false;
  }
  host.go(found.page, found.rects[0]);
  spotted.set(found);
  clearTimeout(fading);
  fading = setTimeout(() => spotted.set(null), 6000);
  return true;
}

// Reading a book with a model.

export interface Reading {
  id: string;
  title: string;
  state: "running" | "pausing" | "joining";
  /** The parts to be read in this go, and those that were. */
  wanted: number; done: number;
  now: number[];
  failed: { part: number; message: string }[];
  input: number; output: number;
}
/** What is being read. It goes on while the reader looks at other books. */
export const reading = signal<Reading | null>(null);
/** Why it stopped, until it is started again. */
export const readingFailure = signal<{ id: string; message: string } | null>(null);
let stopping: AbortController | null = null;
/** How long to wait before asking again, where the service does not say. */
const AGAIN = 4000;

const later = (time: number, signal: AbortSignal) => new Promise<void>((resolve) => {
  const timer = setTimeout(resolve, time);
  signal.addEventListener("abort", () => {
    clearTimeout(timer);
    resolve();
  });
});

const TRIES = 4;
/** Longer than this nobody waits for a service: what is left can be read later. */
const LONGEST = 60_000;

/** Whom a book is read with, from its first part to its last. */
interface Reader { id: ModelServiceId; settings: ModelSettings; key: string }

/** Asks about a part until there is an answer that can be read. `keep` tells whether it could. */
async function ask({ id, settings, key }: Reader, question: Question, keep: (text: string) => Promise<boolean>, used: (input: number, output: number) => void, stop: AbortSignal) {
  let [roomy, unread] = [false, 0];
  for (let turn = 1; ; ++turn) {
    try {
      const answer = await askModel(id, settings, key, question, roomy, stop);
      used(answer.input, answer.output);
      if (await keep(answer.text))
        return;
      if (++unread > 1)
        throw new ModelError(t("模型的回答无法识别"), "part");
    } catch (error) {
      if (!(error instanceof ModelError) || stop.aborted)
        throw error;
      if (error.kind === "long" && !roomy)
        roomy = true;
      else if (error.kind === "again" && turn < TRIES)
        await later(Math.min(LONGEST, error.after || AGAIN * 2 ** (turn - 1)), stop);
      else
        throw error;
    }
  }
}

const change = (next: Partial<Reading>) => reading.update((now) => now && { ...now, ...next });
const used = (input: number, output: number) => reading.update((now) => now && { ...now, input: now.input + input, output: now.output + output });

/** Reads parts of the open document with the model of the reader's choice, and then what goes across them. */
export async function readParts(wanted: number[]) {
  const about = known();
  const service = modelService();
  if (reading() || !about || !service)
    return;
  const id = theDocument();
  const settings = modelSettingsOf(service);
  const { model } = settings;
  const queue = [...wanted];
  const stop = new AbortController();
  stopping = stop;
  readingFailure.set(null);
  reading.set({ id, title: host.title(), state: "running", wanted: queue.length, done: 0, now: [], failed: [], input: 0, output: 0 });
  let latest: Known = about;
  let broken = "";
  const reader: Reader = { id: service, settings, key: "" };
  try {
    reader.key = await modelKeyOf(service);
  } catch (error) {
    broken = errorText(error);
    stop.abort();
  }
  const take = async (part: number, text: string) => {
    // The reader may have had it forgotten meanwhile.
    if (stop.signal.aborted)
      return false;
    const kept = parse<{ kept: number; dropped: number; about: Known }>(await Knowledge.answer(id, part, text, model));
    if (!kept)
      return false;
    latest = kept.about;
    await show(id, latest);
    return true;
  };
  const questionOf = async (part: number) => JSON.parse(await Knowledge.question(id, part)) as Question;
  const worker = async () => {
    while (!stop.signal.aborted && reading()?.state === "running" && queue.length > 0) {
      const part = queue.shift()!;
      reading.update((now) => now && { ...now, now: [...now.now, part] });
      try {
        await ask(reader, await questionOf(part), (text) => take(part, text), used, stop.signal);
        reading.update((now) => now && { ...now, done: now.done + 1 });
      } catch (error) {
        if (stop.signal.aborted)
          return;
        // What fails for one part only is told, and the others are read.
        if (error instanceof ModelError && error.kind !== "part" && error.kind !== "long") {
          broken = error.message;
          stop.abort();
          return;
        }
        reading.update((now) => now && { ...now, failed: [...now.failed, { part, message: errorText(error) }] });
      } finally {
        reading.update((now) => now && { ...now, now: now.now.filter((other) => other !== part) });
      }
    }
  };
  // The first alone: its names are told to the others, so that they use the same.
  const first = queue.splice(1);
  await worker();
  queue.push(...first);
  await Promise.all(Array.from({ length: modelServiceOf(service)!.atOnce }, worker));
  const whole = latest.parts.every((part) => part.read);
  if (!stop.signal.aborted && whole && latest.parts.length > 1 && latest.entities > 2 && !latest.across) {
    change({ state: "joining" });
    try {
      await ask(reader, await questionOf(-1), (text) => take(-1, text), used, stop.signal);
    } catch (error) {
      if (!stop.signal.aborted)
        broken = t("各章已读完，但没能归纳全书：{0}", errorText(error));
    }
  }
  const ended = reading();
  const failed = ended?.failed ?? [];
  batch(() => {
    reading.set(null);
    if (broken !== "" || failed.length > 0)
      readingFailure.set({ id, message: broken || t("{0} 章没有读成：{1}", failed.length, failed[0].message) });
  });
  // Its own page shows it anyway, and the notice would lie over it.
  const isSeen = host.isShown() && theDocument() === id;
  if (ended && !isSeen && !stop.signal.aborted && ended.state !== "pausing" && broken === "" && failed.length === 0)
    toast({ id: "knowledge", title: t("读完了《{0}》", ended.title), description: t("找到 {0} 项、{1} 条关系", latest.entities, latest.relations), kind: "success", timeout: 4000 });
}

/** Only what goes across the parts, after it had failed. */
export const canJoin = () => {
  const about = known();
  return about !== null && !about.across && about.parts.length > 1 && about.entities > 2 && about.parts.every((part) => part.read);
};

/** Stops after the parts that are being read, or at once when asked a second time. What was read stays. */
export function pauseReading() {
  if (reading()?.state === "running")
    change({ state: "pausing" });
  else
    stopping?.abort();
}

/** The app is closing. */
export const stopReading = () => stopping?.abort();

/** What reading so many parts sends and brings, in tokens. It is a guess: how much there is to tell differs. A chapter of a novel
 * full of people brings almost twice its own length. */
export function estimate(parts: number[]) {
  const sizes = parts.map((part) => known()?.parts[part]?.size ?? 0);
  const text = sizes.reduce((sum, size) => sum + size, 0);
  return { input: text + parts.length * 1500, output: Math.round(text * 1.6) + parts.length * 700 };
}

// What the reader does with it.

export async function hideEntity(of: string) {
  const id = theDocument();
  const about = parse<Known>(await Knowledge.hide(id, of));
  if (about)
    await show(id, about);
}

export async function uniteEntities(one: string, other: string) {
  const id = theDocument();
  const now = parse<string>(await Knowledge.unite(id, one, other));
  const about = parse<Known>(await Knowledge.open(id, host.title()));
  if (about)
    await show(id, about);
  if (now)
    chosen.set(now);
}

export async function forgetKnowledge() {
  // What is being read of it would only fill it again.
  if (reading()?.id === theDocument())
    stopping?.abort();
  await Knowledge.forget(theDocument());
  batch(() => {
    known.set(null);
    entities.set([]);
    chosen.set("");
  });
  await openKnowledge();
}

export async function takeGiven(text: string) {
  const id = theDocument();
  const about = parse<Known>(await Knowledge.take(id, text));
  if (about)
    await show(id, about);
}

export const giftOf = () => Knowledge.gift(theDocument());

export async function exportKnowledge(format: "md" | "json") {
  try {
    const name = host.title().replace(/[\\/:*?"<>|\n]+/g, " ").trim().slice(0, 80) || t("知识图谱");
    const path = await Pdf.pickTarget(t("导出知识图谱"), `${name}.${format}`, format === "md" ? "Markdown" : "JSON", format);
    if (path === "")
      return;
    await Knowledge.export(theDocument(), path);
    toast({ id: "exported", title: t("知识图谱已导出"), description: path, kind: "success", timeout: 2500 });
  } catch (error) {
    toast({ id: "exported", title: t("无法导出知识图谱"), description: errorText(error), kind: "error" });
  }
}

export const graphOf = async (of: string, steps: number, most: number, kinds: EntityKind[]) =>
  parse<Graph>(await Knowledge.graph(theDocument(), of, steps, most, kinds.join(","))) ?? { entities: [], relations: [] };
export const wayBetween = async (from: string, to: string) =>
  parse<Graph>(await Knowledge.way(theDocument(), from, to)) ?? { entities: [], relations: [] };
