import { t } from "./i18n";
import { computed, signal, Storage } from "nsh";
import { toast } from "nsh-omarchy";
import { Pdf, Speech } from "ultra-reader-native";
import { headingAt } from "./headings";
import { loadVoices, prepare, sayWithService, setServiceRate, source, stopService } from "./voices";
import type { OutlineItem, PageRect } from "./types";

/** Reading aloud, for the computer's app and the phone's: each tells what it reads from. */

export interface Place {
  /** The document that is open. */
  id: () => string;
  pageCount: () => number;
  chapters: () => OutlineItem[];
  /** Where to begin: a page from 0, and a part of it when the reader chose one. */
  from: () => { page: number; rect?: PageRect };
  /** Something else that moves the pages has to rest. */
  begins: () => void;
  /** What was chosen on the page has done its part. */
  begun: () => void;
  /** Shows what is being said, as long as `still` says so. */
  show: (page: number, rect: PageRect | undefined, still: () => boolean) => void;
}

let place: Place;
export function readsFrom(what: Place) {
  place = what;
}
const chapterAt = (page: number) => headingAt(place.chapters(), page);
const errorText = (error: unknown) => error instanceof Error ? error.message : String(error).replace(/^Error: /, "");

/** Whether it reads, and whether it rests. */
export const speech = signal<"off" | "playing" | "paused">("off");

const STORAGE_KEY = "speech";
export const RATES = [0.75, 1, 1.25, 1.5, 1.75, 2];
/** Minutes, or the end of the chapter. */
export const SLEEP = ["off", "15", "30", "45", "60", "chapter"] as const;
export type Sleep = typeof SLEEP[number];

interface Sentence { text: string; rects: PageRect[] }
export interface Voice { name: string; language: string }

/** What is being said: a page from 0 and the place among its sentences. */
export const said = signal({ page: 0, index: 0 });
export const sentences = signal<Sentence[]>([]);
export const rate = signal(1);
/** The reader's own voices, by language. Other languages are said by the first good one. */
export const chosenVoices = signal<Record<string, string>>({});
export const voices = signal<Voice[]>([]);
export const sleep = signal<Sleep>("off");
let sleepAt = 0;
let sleepChapter = -1;
/** Counts what was started: an answer to something earlier is not listened to. */
let turn = 0;

/** The rectangles of the sentence that is being said, on one page. */
export const saidOn = (page: number) => speech() !== "off" && said().page === page ? sentences()[said().index]?.rects ?? [] : [];

const SCRIPTS: [language: string, letters: RegExp][] = [
  ["ja", /[\u3040-\u30ff]/], ["ko", /[\uac00-\ud7af\u1100-\u11ff]/], ["zh", /[\u3400-\u9fff]/], ["ru", /[\u0400-\u04ff]/],
  ["ar", /[\u0600-\u06ff]/], ["he", /[\u0590-\u05ff]/], ["hi", /[\u0900-\u097f]/], ["th", /[\u0e00-\u0e7f]/], ["el", /[\u0370-\u03ff]/],
];
/** Words that tell the languages written in Latin letters apart. */
const WORDS: Record<string, RegExp> = {
  en: /\b(the|and|of|to|is|in|that|it|was|for)\b/gi, de: /\b(der|die|das|und|ist|nicht|ein|eine|zu|den)\b/gi,
  fr: /\b(le|la|les|des|et|est|une|que|dans|pas)\b/gi, es: /\b(el|los|las|que|y|en|una|por|con|es)\b/gi,
  it: /\b(il|che|di|gli|una|per|non|con|sono|della)\b/gi, pt: /\b(o|os|que|não|uma|para|com|em|do|da)\b/gi,
};

/** The language of a text, by its letters and its commonest words. */
export function languageOf(text: string, otherwise = "en") {
  for (const [language, letters] of SCRIPTS) {
    if (letters.test(text))
      return language;
  }
  let best = otherwise;
  let most = text.match(WORDS[otherwise] ?? /$^/)?.length ?? 0;
  for (const [language, words] of Object.entries(WORDS)) {
    const count = text.match(words)?.length ?? 0;
    if (count > most)
      [best, most] = [language, count];
  }
  return best;
}

/** Speech Dispatcher says `cmn` for Mandarin. */
export const speaks = (voice: Voice, language: string) => {
  const [own] = voice.language.toLowerCase().split("-");
  return own === language || (language === "zh" && (own === "cmn" || own === "yue"));
};
/** macOS lists voices that are a joke among the others: these are the plain ones, one for each language. */
const PLAIN = /^(Samantha|Tingting|Kyoko|Yuna|Anna|Thomas|Mónica|Monica|Alice|Luciana|Milena|Majed|Carmit|Lekha|Kanya|Melina)\b/;

/** The voice for a language: the reader's, or a plain one of the system, or an empty text. */
export function voiceFor(language: string, all: Voice[], chosen: Record<string, string>) {
  const own = all.filter((voice) => speaks(voice, language));
  return own.find(({ name }) => name === chosen[language])?.name ?? own.find(({ name }) => PLAIN.test(name))?.name ?? own[0]?.name ?? "";
}

/** The language of most of the page: a single sentence in Latin letters says little about it. */
export const pageLanguage = computed(() => languageOf(sentences().map(({ text }) => text).join(" ").slice(0, 4000)));
export const saidLanguage = () => languageAt(said().index);

async function sentencesOf(page: number): Promise<Sentence[]> {
  return JSON.parse(await Pdf.sentences(page)) as Sentence[];
}

/** Ends what is being said, whoever says it. */
function silence() {
  stopService();
  return Speech.stop().catch(() => undefined);
}

/** The language of a sentence among those of its page. */
function languageAt(index: number) {
  const text = sentences()[index]?.text ?? "";
  return languageOf(text, /[\u0370-\uffff]/.test(text) || !(pageLanguage() in WORDS) ? "en" : pageLanguage());
}

/** How many sentences are asked for before they are due. */
const AHEAD = 3;

export function stopSpeech() {
  ++turn;
  speech.set("off");
  sleep.set("off");
  sentences.set([]);
  silence();
}

export function pauseSpeech() {
  ++turn;
  speech.set("paused");
  silence();
}

function showSaid() {
  const { page, index } = said();
  place.show(page, sentences()[index]?.rects[0], () => speech() !== "off" && said().page === page && said().index === index);
}

/** Whether the timer ends the reading before this sentence. */
function isAsleep(page: number) {
  return sleep() === "chapter" ? chapterAt(page) !== sleepChapter : sleep() !== "off" && Date.now() >= sleepAt;
}

/** Says one sentence after another from the place in `said`, page after page. */
async function play() {
  const mine = ++turn;
  const id = place.id();
  speech.set("playing");
  let failed = "";
  while (mine === turn) {
    const { page, index } = said();
    if (index >= sentences().length) {
      let next = page + 1;
      let found: Sentence[] = [];
      while (next < place.pageCount() && found.length === 0 && mine === turn) {
        found = await sentencesOf(next).catch(() => []);
        next += found.length === 0 ? 1 : 0;
      }
      if (mine !== turn || id !== place.id())
        return;
      if (found.length === 0) {
        stopSpeech();
        toast({ id: "speech", title: t("朗读完了"), timeout: 2500 });
        return;
      }
      sentences.set(found);
      said.set({ page: next, index: 0 });
      continue;
    }
    if (isAsleep(page)) {
      sleep.set("off");
      pauseSpeech();
      return;
    }
    showSaid();
    const language = saidLanguage();
    try {
      const { text } = sentences()[index];
      const saying = source() === "system" ? Speech.speak(text, voiceFor(language, voices(), chosenVoices()), language, rate()) : sayWithService(text, language, rate());
      prepare(sentences().slice(index + 1, index + 1 + AHEAD).map((next, after) => ({ text: next.text, language: languageAt(index + 1 + after) })));
      const whole = await saying;
      failed = "";
      // Something else ended it: the reader goes on when asked to.
      if (!whole && mine === turn) {
        speech.set("paused");
        return;
      }
    } catch (error) {
      if (mine !== turn)
        return;
      // A single sentence that a voice cannot say is passed over.
      const message = errorText(error);
      // A service that refuses one sentence refuses the next one as well, and may ask money for it.
      if (failed !== "" || message.includes("missing:") || source() !== "system") {
        // With a service the player stays: another voice or key may do.
        if (source() === "system")
          stopSpeech();
        else
          pauseSpeech();
        toast({
          id: "speech", title: t("无法朗读"), kind: "error",
          description: message.includes("missing:") ? t("请先安装 Speech Dispatcher（spd-say）和一个语音引擎。") : message,
        });
        return;
      }
      failed = message;
    }
    // The pages may have changed below it: the place that counts is the one it has now.
    if (mine === turn)
      said.set({ page: said().page, index: said().index + 1 });
  }
}

/** Reads aloud from the selected text, or from the start of the shown page. */
export async function startSpeech() {
  if (place.pageCount() === 0)
    return;
  place.begins();
  const mine = ++turn;
  const id = place.id();
  const { page, rect: part } = place.from();
  const [found] = await Promise.all([
    sentencesOf(page).catch((): Sentence[] => []),
    voices().length > 0 ? undefined : Speech.voices().then((list) => voices.set(JSON.parse(list) as Voice[])).catch(() => undefined),
  ]);
  if (mine !== turn || id !== place.id())
    return;
  let index = 0;
  if (part) {
    const { x, y, width, height } = part;
    const at = { x: x + Math.min(0.004, width / 2), y: y + height / 2 };
    const inside = found.findIndex(({ rects }) => rects.some((rect) =>
      at.x >= rect.x - 0.002 && at.x <= rect.x + rect.width && at.y >= rect.y && at.y <= rect.y + rect.height));
    index = Math.max(0, inside);
  }
  place.begun();
  sentences.set(found);
  said.set({ page, index });
  await play();
}

/** The sentences are on other pages now: it reads on from the shown one. */
export function readAnew() {
  if (speech() === "off")
    return;
  const playing = speech() === "playing";
  const mine = ++turn;
  void silence().then(() => {
    if (mine !== turn)
      return;
    if (playing)
      void startSpeech();
    else
      stopSpeech();
  });
}

/** The same, but on from the very sentence that was being said, on one of the `near` pages. */
export async function findAgain(near: number[]) {
  if (speech() === "off")
    return;
  const mine = turn;
  const id = place.id();
  for (const page of near) {
    if (page < 0 || page >= place.pageCount())
      continue;
    const found = await sentencesOf(page).catch((): Sentence[] => []);
    // Something else is said by now, or the pages changed again.
    if (mine !== turn || id !== place.id())
      return;
    const text = sentences()[said().index]?.text;
    const index = found.findIndex((sentence) => sentence.text === text);
    if (index >= 0) {
      sentences.set(found);
      said.set({ page, index });
      return;
    }
  }
  // A page now ends within it.
  readAnew();
}

/** The key: reads aloud, rests, goes on. */
export function toggleSpeech() {
  if (speech() === "off")
    void startSpeech();
  else if (speech() === "playing")
    pauseSpeech();
  else
    void play();
}

/** One sentence on or back. */
export async function step(delta: 1 | -1) {
  const playing = speech() === "playing";
  const mine = ++turn;
  await silence();
  const { page, index } = said();
  if (index + delta >= 0 && (index + delta < sentences().length || delta === 1)) {
    said.set({ page, index: index + delta });
  } else {
    let before = page - 1;
    let found: Sentence[] = [];
    while (before >= 0 && found.length === 0) {
      found = await sentencesOf(before).catch(() => []);
      before -= found.length === 0 ? 1 : 0;
    }
    if (mine !== turn)
      return;
    if (found.length > 0) {
      sentences.set(found);
      said.set({ page: before, index: found.length - 1 });
    }
  }
  if (mine !== turn)
    return;
  showSaid();
  if (playing)
    void play();
}

export function setSleep(value: Sleep) {
  sleep.set(value);
  sleepAt = Date.now() + Number(value) * 60_000;
  sleepChapter = chapterAt(said().page);
}

export function save() {
  void Storage.setItem(STORAGE_KEY, JSON.stringify({ rate: rate(), voices: chosenVoices() })).catch(() => undefined);
}

export async function loadSpeech() {
  await loadVoices();
  try {
    const saved = JSON.parse(await Storage.getItem(STORAGE_KEY) ?? "{}");
    // One that was offered before becomes the nearest there is.
    if (typeof saved?.rate === "number" && Number.isFinite(saved.rate))
      rate.set(RATES.reduce((best, one) => Math.abs(one - saved.rate) < Math.abs(best - saved.rate) ? one : best));
    if (typeof saved?.voices === "object" && saved.voices !== null)
      chosenVoices.set(Object.fromEntries(Object.entries(saved.voices).filter(([, name]) => typeof name === "string")) as Record<string, string>);
  } catch {
    // The voices of the system do.
  }
}

/** Reads on from another place: a page from 0 and one of its sentences. */
export async function listenAt(page: number, index = 0) {
  const mine = ++turn;
  await silence();
  let [at, found] = [page, await sentencesOf(page).catch((): Sentence[] => [])];
  while (found.length === 0 && at + 1 < place.pageCount() && mine === turn)
    found = await sentencesOf(++at).catch(() => []);
  if (mine !== turn || found.length === 0)
    return;
  sentences.set(found);
  said.set({ page: at, index: Math.min(index, found.length - 1) });
  await play();
}

/** Reads on from the sentence at a point of a page, if there is one. */
export async function listenFrom(page: number, at: { x: number; y: number }) {
  const found = await sentencesOf(page).catch((): Sentence[] => []);
  const index = found.findIndex(({ rects }) => rects.some((rect) =>
    at.x >= rect.x && at.x <= rect.x + rect.width && at.y >= rect.y && at.y <= rect.y + rect.height));
  if (index < 0)
    return false;
  if (speech() === "off") {
    place.begins();
    if (voices().length === 0)
      await Speech.voices().then((list) => voices.set(JSON.parse(list) as Voice[])).catch(() => undefined);
  }
  place.begun();
  void listenAt(page, index);
  return true;
}

/** To the start of the chapter, or of the one before or after it. */
export function listenToChapter(delta: 1 | -1) {
  const here = chapterAt(said().page);
  const start = place.chapters()[here]?.page ?? 0;
  // As a player does: back is first to where this one starts.
  const next = delta < 0 && (said().page > start || said().index > 2) ? start : place.chapters()[here + delta]?.page;
  if (next !== undefined)
    void listenAt(next);
}

export function setRate(value: number) {
  rate.set(value);
  if (source() === "system")
    restart();
  else {
    save();
    // What is being said goes on at the new pace.
    setServiceRate(value);
  }
}

/** What changed is heard at once. */
export function restart() {
  save();
  if (speech() === "playing")
    void silence().then(play);
}

export const sleepName = (value: Sleep) => value === "off" ? t("不定时") : value === "chapter" ? t("读完本章") : t("{0} 分钟", value);
