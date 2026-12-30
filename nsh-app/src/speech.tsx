import { t } from "./i18n";
import { computed, effect, keymap, signal, Storage, Text, View } from "nsh";
import { Menu } from "nsh/desktop";
import { Button, Select, toast } from "nsh-omarchy";
import { Pdf, Speech } from "ultra-reader-native";
import { chapterAt } from "./chapters";
import { GlyphButton } from "./icons";
import { afterLeaving, afterLayout, autoRead, currentPage, currentSpread, documentId, errorText, goToPage, pages, readerRefs, selection, showPart, speech } from "./store";
import type { PageRect } from "./types";

const STORAGE_KEY = "speech";
export const RATES = [0.7, 0.85, 1, 1.15, 1.3, 1.5, 1.75, 2, 2.5];
/** Minutes, or the end of the chapter. */
const SLEEP = ["off", "15", "30", "45", "60", "chapter"] as const;
type Sleep = typeof SLEEP[number];

interface Sentence { text: string; rects: PageRect[] }
interface Voice { name: string; language: string }

/** What is being said: a page from 0 and the place among its sentences. */
const said = signal({ page: 0, index: 0 });
const sentences = signal<Sentence[]>([]);
const rate = signal(1);
/** The reader's own voices, by language. Other languages are said by the first good one. */
const chosenVoices = signal<Record<string, string>>({});
const voices = signal<Voice[]>([]);
const sleep = signal<Sleep>("off");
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
const speaks = (voice: Voice, language: string) => {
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
const pageLanguage = computed(() => languageOf(sentences().map(({ text }) => text).join(" ").slice(0, 4000)));
const saidLanguage = () => {
  const text = sentences()[said().index]?.text ?? "";
  return languageOf(text, /[\u0370-\uffff]/.test(text) || !(pageLanguage() in WORDS) ? "en" : pageLanguage());
};

async function sentencesOf(page: number): Promise<Sentence[]> {
  return JSON.parse(await Pdf.sentences(page)) as Sentence[];
}

export function stopSpeech() {
  ++turn;
  speech.set("off");
  sleep.set("off");
  sentences.set([]);
  void Speech.stop().catch(() => undefined);
}

function pauseSpeech() {
  ++turn;
  speech.set("paused");
  void Speech.stop().catch(() => undefined);
}

function showSaid() {
  const { page, index } = said();
  if (!currentSpread().includes(page))
    goToPage(page + 1);
  const rect = sentences()[index]?.rects[0];
  if (!rect)
    return;
  showPart(page, rect);
  setTimeout(() => {
    if (speech() !== "off" && said().page === page && said().index === index && currentSpread().includes(page))
      readerRefs.reveal?.(page, rect);
  }, 60);
}

/** Whether the timer ends the reading before this sentence. */
function isAsleep(page: number) {
  return sleep() === "chapter" ? chapterAt(page) !== sleepChapter : sleep() !== "off" && Date.now() >= sleepAt;
}

/** Says one sentence after another from the place in `said`, page after page. */
async function play() {
  const mine = ++turn;
  const id = documentId();
  speech.set("playing");
  let failed = "";
  while (mine === turn) {
    const { page, index } = said();
    if (index >= sentences().length) {
      let next = page + 1;
      let found: Sentence[] = [];
      while (next < pages().length && found.length === 0 && mine === turn) {
        found = await sentencesOf(next).catch(() => []);
        next += found.length === 0 ? 1 : 0;
      }
      if (mine !== turn || id !== documentId())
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
      const whole = await Speech.speak(sentences()[index].text, voiceFor(language, voices(), chosenVoices()), language, rate());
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
      if (failed !== "" || message.includes("missing:")) {
        stopSpeech();
        toast({
          id: "speech", title: t("无法朗读"), kind: "error",
          description: message.includes("missing:") ? t("请先安装 Speech Dispatcher（spd-say）和一个语音引擎。") : message,
        });
        return;
      }
      failed = message;
    }
    if (mine === turn)
      said.set({ page, index: index + 1 });
  }
}

/** Reads aloud from the selected text, or from the start of the shown page. */
export async function startSpeech() {
  if (pages().length === 0)
    return;
  autoRead.set("off");
  const mine = ++turn;
  const id = documentId();
  const part = selection()?.parts[0];
  const page = part?.page ?? currentSpread()[0] ?? currentPage() - 1;
  const [found] = await Promise.all([
    sentencesOf(page).catch((): Sentence[] => []),
    voices().length > 0 ? undefined : Speech.voices().then((list) => voices.set(JSON.parse(list) as Voice[])).catch(() => undefined),
  ]);
  if (mine !== turn || id !== documentId())
    return;
  let index = 0;
  if (part?.rects[0]) {
    const { x, y, width, height } = part.rects[0];
    const at = { x: x + Math.min(0.004, width / 2), y: y + height / 2 };
    const inside = found.findIndex(({ rects }) => rects.some((rect) =>
      at.x >= rect.x - 0.002 && at.x <= rect.x + rect.width && at.y >= rect.y && at.y <= rect.y + rect.height));
    index = Math.max(0, inside);
  }
  selection.set(null);
  sentences.set(found);
  said.set({ page, index });
  await play();
}

/** Its voice does not read on after the document is gone. */
afterLeaving.push(() => {
  if (speech() !== "off")
    stopSpeech();
});

// The sentences are on other pages once a book is set in another size: they are read from the shown page on.
afterLayout.push(() => {
  if (speech() === "off")
    return;
  const playing = speech() === "playing";
  const mine = ++turn;
  void Speech.stop().catch(() => undefined).then(() => {
    if (mine !== turn)
      return;
    if (playing)
      void startSpeech();
    else
      stopSpeech();
  });
});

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
async function step(delta: 1 | -1) {
  const playing = speech() === "playing";
  const mine = ++turn;
  await Speech.stop().catch(() => undefined);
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

function setSleep(value: Sleep) {
  sleep.set(value);
  sleepAt = Date.now() + Number(value) * 60_000;
  sleepChapter = chapterAt(said().page);
}

function save() {
  void Storage.setItem(STORAGE_KEY, JSON.stringify({ rate: rate(), voices: chosenVoices() })).catch(() => undefined);
}

export async function loadSpeech() {
  try {
    const saved = JSON.parse(await Storage.getItem(STORAGE_KEY) ?? "{}");
    if (RATES.includes(saved?.rate))
      rate.set(saved.rate);
    if (typeof saved?.voices === "object" && saved.voices !== null)
      chosenVoices.set(Object.fromEntries(Object.entries(saved.voices).filter(([, name]) => typeof name === "string")) as Record<string, string>);
  } catch {
    // The voices of the system do.
  }
}

/** What changed is heard at once. */
function restart() {
  save();
  if (speech() === "playing")
    void Speech.stop().catch(() => undefined).then(play);
}

const sleepName = (value: Sleep) => value === "off" ? t("不定时") : value === "chapter" ? t("读完本章") : t("{0} 分钟", value);

/** The controls, below the pages while the document is read aloud. */
export function SpeechBar() {
  const playing = () => speech() === "playing";
  const language = computed(() => sentences().length > 0 ? saidLanguage() : pageLanguage());
  const own = () => voices().filter((voice) => speaks(voice, language()));
  keymap.bind("space", toggleSpeech);
  keymap.bind("alt+down", () => void step(1));
  keymap.bind("alt+up", () => void step(-1));
  return (
    <View testID="speech-bar" class="flex-row items-center gap-2 border-t border-border bg-background px-3" style={{ height: 40 }}>
      <GlyphButton name="back" label={t("上一句")} onPress={() => void step(-1)} />
      <GlyphButton name={playing() ? "pause" : "play"} label={playing() ? t("暂停朗读") : t("继续朗读")} onPress={toggleSpeech} />
      <GlyphButton name="forward" label={t("下一句")} onPress={() => void step(1)} />
      <Text class="flex-1 text-xs text-muted-foreground" style={{ numberOfLines: 1, minWidth: 0 }}>{sentences()[said().index]?.text ?? ""}</Text>
      <If when={own().length > 1}>
        <View style={{ width: 170 }}>
          <Select
            size="small" searchable={own().length > 12} accessibilityLabel={t("朗读的声音")} value={voiceFor(language(), voices(), chosenVoices())}
            items={own().map(({ name }) => ({ value: name, label: name })).filter((item, index, all) => all.findIndex(({ value }) => value === item.value) === index)}
            onChange={({ value }) => {
              chosenVoices.update((chosen) => ({ ...chosen, [language()]: value }));
              restart();
            }}
          />
        </View>
      </If>
      <Button
        size="small" variant="ghost" label={`${rate()}×`} accessibilityLabel={`${t("朗读速度")}：${rate()}×`}
        onPress={() => void Menu.popup(RATES.map((value) => ({
          label: `${value}×`, checked: value === rate(),
          onSelect: () => {
            rate.set(value);
            restart();
          },
        })))}
      />
      <Button
        size="small" variant="ghost" label={sleepName(sleep())} accessibilityLabel={`${t("定时停止")}：${sleepName(sleep())}`}
        onPress={() => void Menu.popup(SLEEP.map((value) => ({ label: sleepName(value), checked: value === sleep(), onSelect: () => setSleep(value) })))}
      />
      <GlyphButton name="close" label={t("停止朗读")} onPress={stopSpeech} />
    </View>
  );
}
