import { language, t, tr } from "./i18n";
import { keepRecord } from "./keep";
import { openUrl, Scroll, signal, Storage, Text, View } from "nsh";
import { Menu } from "nsh/desktop";
import { Button, Caption, IconButton, Input, toast } from "nsh-omarchy";
import { Pdf, Words } from "ultra-reader-native";
import { interfaceWidth } from "./parts";
import type { PageRect } from "./types";
import { languageOf } from "./speech";
import { documentTitle, errorText, selection } from "./store";
import { lookedUp, MOST_WORDS, wordsOpen } from "./words";
import type { Article, Looked } from "./words";

const STORAGE_KEY = "dictionaries";
/** A longer selection is a passage, not a word. */
const LONGEST = 80;
const LONGEST_SENTENCE = 400;

interface Dictionary { path: string; name: string; words: number }

export const dictionaryOpen = signal(false);
const dictionaries = signal<Dictionary[]>([]);
const folders = signal<string[]>([]);
/** Where the reader's dictionaries are. */
export const dictionaryFolders = () => folders();
const word = signal("");
const articles = signal<Article[]>([]);
const looking = signal(false);
let turn = 0;

function read(value: unknown): { folders: string[]; words: Looked[] } {
  const saved = value as { folders?: unknown; words?: unknown } | null;
  return {
    folders: Array.isArray(saved?.folders) ? saved.folders.filter((folder): folder is string => typeof folder === "string") : [],
    words: Array.isArray(saved?.words)
      ? (saved.words as (Looked | null)[]).filter((item): item is Looked => typeof item?.word === "string" && typeof item.book === "string" && Number.isFinite(item.at)) : [],
  };
}

/** Takes in the words of a backup that are not here, and its folders where there are none. */
export function joinDictionaries(value: unknown) {
  const saved = read(value);
  const here = new Set(lookedUp().map((item) => item.word.toLowerCase()));
  lookedUp.update((before) => [...before, ...saved.words.filter((item) => !here.has(item.word.toLowerCase()))].sort((a, b) => b.at - a.at).slice(0, MOST_WORDS));
  if (folders().length === 0)
    folders.set(saved.folders);
  save();
}

export async function loadDictionaries() {
  try {
    const saved = read(JSON.parse(await Storage.getItem(STORAGE_KEY) ?? "{}"));
    folders.set(saved.folders);
    lookedUp.set(saved.words);
  } catch {
    // Unreadable settings are none.
  }
}

export const saveWords = () => save();
const save = () => void keepRecord(STORAGE_KEY, { folders: folders(), words: lookedUp() });

/** Finds the dictionaries in the reader's folders. Large ones take a moment, so it is done when they are first needed. */
async function findDictionaries() {
  const found: Dictionary[] = [];
  for (const folder of folders())
    found.push(...JSON.parse(await Words.dictionaries(folder)) as Dictionary[]);
  dictionaries.set(found.filter((item, index) => found.findIndex(({ path }) => path === item.path) === index));
}

export async function addDictionaries() {
  try {
    const folder = await Pdf.pickFolder(t("选择放词典的文件夹"));
    if (folder === "")
      return;
    const found = JSON.parse(await Words.dictionaries(folder)) as Dictionary[];
    if (found.length === 0) {
      toast({ id: "dictionary", title: t("这个文件夹里没有词典"), description: t("支持 StarDict 格式：.ifo、.idx 和 .dict 文件放在一起。"), kind: "warning" });
      return;
    }
    if (!folders().includes(folder))
      folders.update((before) => [...before, folder]);
    save();
    await findDictionaries();
    if (word() !== "")
      await search(word());
  } catch (error) {
    toast({ id: "dictionary", title: t("无法读取文件夹"), description: errorText(error), kind: "error" });
  }
}

export function removeDictionaries(folder: string) {
  folders.update((before) => before.filter((other) => other !== folder));
  save();
  void findDictionaries().then(() => search(word()));
}

/** What the dictionaries say of a word. */
export async function explain(wanted: string) {
  if (folders().length === 0)
    return [];
  if (dictionaries().length === 0)
    await findDictionaries();
  return JSON.parse(await Words.lookUp(JSON.stringify(dictionaries().map(({ path }) => path)), wanted)) as Article[];
}

async function search(text: string) {
  const mine = ++turn;
  const wanted = text.trim().replace(/\s+/g, " ");
  word.set(wanted);
  if (wanted === "" || folders().length === 0) {
    articles.set([]);
    return;
  }
  looking.set(true);
  try {
    const found = await explain(wanted);
    if (mine === turn)
      articles.set(found);
  } catch {
    if (mine === turn)
      articles.set([]);
  } finally {
    if (mine === turn)
      looking.set(false);
  }
}

/** The sentence the selected word stands in, or an empty text. */
async function sentenceAround(text: string) {
  const part = selection()?.parts[0];
  const at = part?.rects[0];
  if (!part || !at)
    return "";
  const sentences = JSON.parse(await Pdf.sentences(part.page).catch(() => "[]")) as { text: string; rects: PageRect[] }[];
  const [x, y] = [at.x + at.width / 2, at.y + at.height / 2];
  const found = sentences.find((sentence) => sentence.text.includes(text)
    && sentence.rects.some((rect) => x >= rect.x && x <= rect.x + rect.width && y >= rect.y && y <= rect.y + rect.height));
  return (found?.text ?? "").replace(/\s+/g, " ").trim().slice(0, LONGEST_SENTENCE);
}

function remember(text: string, sentence = "") {
  // A word looked up again was forgotten: it starts anew, with the sentence it had if there is none now.
  const before = lookedUp().find((item) => item.word.toLowerCase() === text.toLowerCase());
  const entry: Looked = { word: text, book: documentTitle() || before?.book || "", at: Date.now(), sentence: sentence || before?.sentence || "" };
  lookedUp.update((before) => [entry, ...before.filter((item) => item.word.toLowerCase() !== text.toLowerCase())].slice(0, MOST_WORDS));
  save();
}

export function lookUp(text: string) {
  const wanted = text.trim().replace(/\s+/g, " ").slice(0, LONGEST);
  if (wanted !== "")
    remember(wanted);
  void search(wanted);
}

/** Opens the dictionary at the selected word, or empty. */
export function openDictionary() {
  dictionaryOpen.set(true);
  const text = (selection()?.text ?? "").trim().replace(/\s+/g, " ");
  if (text !== "" && text.length <= LONGEST)
    void sentenceAround(text).then((sentence) => sentence !== "" && remember(text, sentence));
  lookUp(text);
}

export const toggleDictionary = () => dictionaryOpen() && !selection() ? dictionaryOpen.set(false) : openDictionary();

/** The language of the interface as translators call it. */
const spoken = () => ({ "zh-Hans": "zh-CN", "zh-Hant": "zh-TW", "pt-BR": "pt" })[language()] ?? language();

/** Where words can be looked up in the web. They are sent there only when the reader chooses one. */
const SITES: { name: string; address: (words: string, language: string) => string; most: number }[] = [
  { name: tr("维基百科"), address: (text, language) => `https://${language}.wikipedia.org/w/index.php?search=${text}`, most: 200 },
  { name: tr("维基词典"), address: (text, language) => `https://${language}.wiktionary.org/w/index.php?search=${text}`, most: LONGEST },
  { name: tr("Google 翻译"), address: (text) => `https://translate.google.com/?sl=auto&tl=${spoken()}&text=${text}`, most: 1500 },
  { name: tr("DeepL 翻译"), address: (text) => `https://www.deepl.com/translator#auto/${spoken().split("-")[0].toLowerCase()}/${text}`, most: 1500 },
  { name: tr("Google 学术"), address: (text) => `https://scholar.google.com/scholar?q=${text}`, most: 300 },
  { name: tr("网页搜索"), address: (text) => `https://duckduckgo.com/?q=${text}`, most: 300 },
];

export function webAddress(site: number, text: string) {
  // A letter of two halves is not cut in two: there is no address for a half.
  return SITES[site].address(encodeURIComponent([...text.trim().replace(/\s+/g, " ")].slice(0, SITES[site].most).join("")), languageOf(text));
}

/** Looks a work up that a document cites. */
export const findPaper = (words: string) => void openUrl(webAddress(SITES.findIndex(({ name }) => name === "Google 学术"), words));

/** What a menu offers for some words: every site that takes as many. */
export const webMenu = (text: string) => SITES.map(({ name, most }, site) => ({ name, most, site }))
  .filter(({ most }) => text.trim().length <= most || most >= 1000)
  .map(({ name, site }) => ({ label: t(name), onSelect: () => void openUrl(webAddress(site, text)) }));

const showSites = () => void Menu.popup(webMenu(word()));

const showFolders = () => void Menu.popup([
  { label: t("添加词典文件夹…"), onSelect: () => void addDictionaries() },
  ...(folders().length > 0 ? [{ type: "separator" as const }] : []),
  ...folders().map((folder) => ({ label: t("不再使用 {0}", folder), onSelect: () => removeDictionaries(folder) })),
]);

/** A card with what the reader's dictionaries say of a word. */
export function DictionaryCard() {
  return (
    <View
      testID="dictionary" class="absolute gap-3 rounded-xl border border-border bg-popover p-4 shadow-lg"
      style={{ top: 16, right: 16, width: Math.min(380, interfaceWidth() - 32), maxHeight: "80%" }}
    >
      <View class="flex-row items-center gap-2">
        <View class="flex-1">
          <Input
            accessibilityLabel={t("要查的词")} placeholder={t("输入要查的词")} value={word()}
            onChange={({ value }) => void search(value)} onSubmit={({ value }) => lookUp(value)}
          />
        </View>
        <IconButton class="self-center" icon="settings" label={t("词典设置")} onPress={showFolders} />
        <IconButton class="self-center" icon="x" label={t("关闭词典")} onPress={() => dictionaryOpen.set(false)} />
      </View>
      <Scroll style={{ flexShrink: 1, minHeight: 0 }} contentClass="gap-4">
        {articles().map((article, index) => (
          <View class="gap-1">
            <If when={index === 0 || articles()[index - 1].dictionary !== article.dictionary}><Caption>{article.dictionary}</Caption></If>
            <Text class="text-sm font-semibold text-foreground">{article.word}</Text>
            <Text class="text-sm text-foreground" style={{ lineHeight: 21 }}>{article.text}</Text>
          </View>
        ))}
        <If when={word() !== "" && articles().length === 0 && folders().length > 0 && !looking()}>
          <Caption>{t("词典里没有这个词")}</Caption>
        </If>
        <If when={folders().length === 0}>
          <View class="gap-3">
            <Caption>{t("还没有词典。把 StarDict 格式的词典放进一个文件夹，再添加进来，就能离线查词。")}</Caption>
            <Button class="self-start" label={t("添加词典文件夹…")} icon="folder" size="small" onPress={() => void addDictionaries()} />
          </View>
        </If>
        <If when={word() === "" && lookedUp().length > 0}>
          <View class="gap-1">
            <View class="flex-row items-center justify-between">
              <Caption>{t("查过的词")}</Caption>
              <Button class="self-center" label={t("生词本")} size="small" variant="ghost" onPress={() => wordsOpen.set(true)} />
            </View>
            {lookedUp().slice(0, 50).map((item) => (
              <View
                role="button" accessibilityLabel={t("再查 {0}", item.word)} class="flex-row items-center gap-3 px-2 py-1 hover:bg-accent"
                onPress={() => lookUp(item.word)}
              >
                <Text class="text-sm text-foreground" style={{ numberOfLines: 1, flexShrink: 0, maxWidth: "50%" }}>{item.word}</Text>
                <Text class="text-xs text-muted-foreground" style={{ numberOfLines: 1, flexShrink: 1 }}>{item.book}</Text>
              </View>
            ))}
          </View>
        </If>
      </Scroll>
      <If when={word() !== ""}>
        <Button class="self-start" label={t("上网查…")} icon="external-link" size="small" variant="ghost" onPress={showSites} />
      </If>
    </View>
  );
}
