import { t } from "./i18n";
import { batch, computed, List, Scroll, signal, Text, View } from "nsh";
import { Button, Caption, Dialog, IconButton, toast } from "nsh-omarchy";
import { Pdf } from "ultra-reader-native";
import { errorText } from "./store";

/** A word that was looked up: the book and the sentence it stood in, and how well it is known. */
export interface Looked {
  word: string;
  book: string;
  at: number;
  sentence?: string;
  /** How often in a row it was remembered: the more often, the later it is asked for again. */
  known?: number;
  /** When it is to be asked for again. */
  due?: number;
}
export interface Article { dictionary: string; word: string; text: string }

/** More than these are not kept: those looked up longest ago go. */
export const MOST_WORDS = 3000;
const DAY = 24 * 60 * 60 * 1000;
/** The days until a word is asked for again, by how often in a row it was remembered. */
const STEPS = [0, 1, 3, 7, 16, 35, 80];
/** A forgotten word comes again in the same sitting. */
const SOON = 10 * 60 * 1000;
const MOST_AT_ONCE = 20;

export const lookedUp = signal<Looked[]>([]);
export const wordsOpen = signal(false);

/** When a word is asked for after an answer at `now`. */
export function answered(item: Looked, remembered: boolean, now: number): Looked {
  const known = remembered ? Math.min(STEPS.length - 1, (item.known ?? 0) + 1) : 0;
  return { ...item, known, due: remembered ? now + STEPS[known] * DAY : now + SOON };
}

/** A new word is asked for a day after it was looked up. */
const dueAt = (item: Looked) => item.due ?? item.at + DAY;

/** The words to be asked for now, the longest overdue first. */
export const dueWords = (words: Looked[], now: number) => words.filter((item) => dueAt(item) <= now).sort((a, b) => dueAt(a) - dueAt(b));

/** The words as a table that Anki and spreadsheets read: word, sentence, book. */
export function wordsAsTable(words: Looked[]) {
  const cell = (text: string) => text.replace(/\s+/g, " ").trim();
  return words.map(({ word, sentence, book }) => [word, sentence ?? "", book].map(cell).join("\t")).join("\n") + "\n";
}

const asked = signal<Looked[]>([]);
const shownAnswer = signal(false);
const articles = signal<Article[]>([]);
const total = signal(0);

function endLearning() {
  batch(() => {
    asked.set([]);
    shownAnswer.set(false);
    articles.set([]);
  });
}

/** The words the reader looked up, to be learned: each comes back later the better it is known. */
export function WordsDialog(props: { explain: (word: string) => Promise<Article[]>; save: () => void; onLookUp: (word: string) => void }) {
  const now = () => Date.now();
  const due = computed(() => wordsOpen() ? dueWords(lookedUp(), now()) : []);
  const learning = () => asked().length > 0;
  const word = () => asked()[0];
  const learn = (words: Looked[]) => {
    const some = words.slice(0, MOST_AT_ONCE);
    batch(() => {
      total.set(some.length);
      asked.set(some);
      shownAnswer.set(false);
      articles.set([]);
    });
  };
  const show = async () => {
    shownAnswer.set(true);
    const wanted = word()?.word ?? "";
    const found = await props.explain(wanted).catch(() => []);
    if (word()?.word === wanted)
      articles.set(found);
  };
  const answer = (remembered: boolean) => {
    const item = word();
    if (!item)
      return;
    const next = answered(item, remembered, now());
    batch(() => {
      lookedUp.update((before) => before.map((other) => other.word === item.word ? next : other));
      // A forgotten one is asked for once more at the end.
      asked.update((before) => [...before.slice(1), ...(remembered ? [] : [next])]);
      shownAnswer.set(false);
      articles.set([]);
    });
    props.save();
    if (!learning())
      toast({ id: "words", title: t("这一轮学完了"), kind: "success", timeout: 2500 });
  };
  const remove = (item: Looked) => {
    const before = lookedUp();
    lookedUp.set(before.filter((other) => other !== item));
    props.save();
    toast({
      id: "words", title: t("已移除“{0}”", item.word),
      action: { label: t("撤销"), onAction: () => { lookedUp.set(before); props.save(); } },
    });
  };
  const exportWords = async () => {
    try {
      const path = await Pdf.save(t("导出生词"), `${t("生词本")}.txt`, t("文本"), "txt", wordsAsTable(lookedUp()));
      if (path !== "")
        toast({ id: "words", title: t("生词已导出"), description: path, kind: "success", timeout: 2500 });
    } catch (error) {
      toast({ id: "words", title: t("无法导出生词"), description: errorText(error), kind: "error" });
    }
  };
  return (
    <Dialog
      title={t("生词本")} description={learning() ? t("还剩 {0} 个", asked().length) : t("查过的词会留在这里，隔几天再来问你，记得越牢隔得越久。")}
      open={wordsOpen()} onOpenChange={({ open }) => {
        wordsOpen.set(open);
        endLearning();
      }}
      footer={learning() ? (shownAnswer() ? [
        <Button label={t("忘了")} onPress={() => answer(false)} />,
        <Button label={t("记得")} variant="primary" onPress={() => answer(true)} />,
      ] : [
        <Button label={t("先不学了")} variant="ghost" onPress={endLearning} />,
        <Button label={t("看释义")} variant="primary" onPress={() => void show()} />,
      ]) : [
        <Button label={t("导出…")} variant="ghost" disabled={lookedUp().length === 0} onPress={() => void exportWords()} />,
        <Button label={due().length > 0 ? t("学习 {0} 个", Math.min(MOST_AT_ONCE, due().length)) : t("全部再学一遍")} variant="primary" disabled={lookedUp().length === 0}
          onPress={() => learn(due().length > 0 ? due() : lookedUp())} />,
      ]}
    >
      <If when={learning()} else={
        <If when={lookedUp().length > 0} else={<Caption>{t("还没有生词。阅读时选中一个词，按 D 查词，它就会记在这里。")}</Caption>}>
          <List
            testID="words" each={lookedUp()} style={{ height: 320 }} estimatedItemSize={52} keyExtractor={(item) => item.word}
          >
            {(item) => (
              <View class="flex-row items-center gap-2 px-2 hover:bg-accent" style={{ height: 52 }}>
                <View role="button" accessibilityLabel={t("再查 {0}", item().word)} class="flex-1" style={{ minWidth: 0 }} onPress={() => props.onLookUp(item().word)}>
                  <Text class="text-sm text-foreground" style={{ numberOfLines: 1 }}>{item().word}</Text>
                  <Text class="text-xs text-muted-foreground" style={{ numberOfLines: 1 }}>{item().sentence || item().book}</Text>
                </View>
                <View class="flex-row gap-1" accessibilityLabel={t("记住了 {0} 次", item().known ?? 0)}>
                  {STEPS.slice(1).map((_, step) => (
                    <View class={step < (item().known ?? 0) ? "bg-primary" : "bg-accent"} style={{ width: 5, height: 5 }} />
                  ))}
                </View>
                <IconButton class="self-center" icon="x" size="small" label={t("移除 {0}", item().word)} onPress={() => remove(item())} />
              </View>
            )}
          </List>
        </If>
      }>
        <View testID="word-card" class="gap-3" style={{ height: 320 }}>
          <View class="bg-accent" style={{ height: 3 }}>
            <View class="bg-primary" style={{ height: 3, width: `${Math.max(0, 1 - asked().length / Math.max(1, total())) * 100}%` }} />
          </View>
          <Text class="text-2xl font-semibold text-foreground">{word()?.word ?? ""}</Text>
          <If when={(word()?.sentence ?? "") !== ""}>
            <Text class="text-sm text-muted-foreground" style={{ lineHeight: 21, numberOfLines: 4 }}>{word()?.sentence ?? ""}</Text>
          </If>
          <Caption>{word()?.book ?? ""}</Caption>
          <If when={shownAnswer()}>
            <Scroll style={{ flexShrink: 1, minHeight: 0 }} contentClass="gap-3">
              {articles().map((article) => <Text class="text-sm text-foreground" style={{ lineHeight: 21 }}>{article.text}</Text>)}
              <If when={articles().length === 0}><Caption>{t("词典里没有这个词")}</Caption></If>
            </Scroll>
          </If>
        </View>
      </If>
    </Dialog>
  );
}
