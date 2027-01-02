import { t } from "./i18n";
import { effect, keymap, Scroll, signal, Text, View } from "nsh";
import type { ViewRef } from "nsh";
import { Menu } from "nsh/desktop";
import { Button, Caption, IconButton } from "nsh-omarchy";
import { Cover } from "./bookshelf";
import { chapterAt, chapters } from "./chapters";
import { Glyph, GlyphButton } from "./icons";
import type { GlyphName } from "./icons";
import { Choices, interfaceWidth, TOP_BAR_HEIGHT, WindowButtonsSpace } from "./parts";
import {
  listenAt, listenToChapter, rate, RATES, said, sentences, setRate, setSleep, sleep, SLEEP, sleepName, step,
  stopSpeech, toggleSpeech,
} from "./speech";
import { openSettings } from "./settings-open";
import { documentPath, documentTitle, pages, readerSize, speech, SPEECH_BAR_HEIGHT } from "./store";
import { voiceName } from "./voice-choice";

/** The player over the whole window. */
export const listenOpen = signal(false);

const book = () => ({ path: documentPath(), title: documentTitle(), author: "" });
const chapterName = () => chapters()[chapterAt(said().page)]?.title.trim() ?? "";
const sentence = () => sentences()[said().index]?.text ?? "";
const isPlaying = () => speech() === "playing";

const popRates = () => void Menu.popup(RATES.map((value) => ({ label: `${value}×`, checked: value === rate(), onSelect: () => setRate(value) })));
const popSleep = () => void Menu.popup(SLEEP.map((value) => ({ label: sleepName(value), checked: value === sleep(), onSelect: () => setSleep(value) })));

/** The round button in the middle. */
function PlayButton(props: { size: number }) {
  return (
    <View
      role="button" accessibilityLabel={isPlaying() ? t("暂停朗读") : t("继续朗读")} class="items-center justify-center rounded-full bg-primary hover:opacity-90 active:opacity-75"
      style={{ width: props.size, height: props.size }} onPress={toggleSpeech}
    >
      <Glyph name={isPlaying() ? "pause" : "play"} color="#ffffff" size={Math.round(props.size / 2.2)} />
    </View>
  );
}

/** What is read aloud, below the pages and below the library: a press opens the player. */
export function SpeechBar() {
  const roomy = () => interfaceWidth() >= 820;
  keymap.bind("space", toggleSpeech);
  keymap.bind("alt+down", () => void step(1));
  keymap.bind("alt+up", () => void step(-1));
  return (
    <View testID="speech-bar" class="flex-row items-center gap-3 border-t border-border bg-card px-4" style={{ height: SPEECH_BAR_HEIGHT }}>
      <View
        role="button" accessibilityLabel={t("打开播放页")} class="flex-1 flex-row items-center gap-3" style={{ minWidth: 0 }} onPress={() => listenOpen.set(true)}
      >
        <Cover middle book={book()} box={{ width: 32, height: 46 }} />
        <View class="flex-1" style={{ minWidth: 0 }}>
          <Text class="text-sm text-foreground" style={{ numberOfLines: 1 }}>{sentence()}</Text>
          <Text class="text-xs text-muted-foreground" style={{ numberOfLines: 1 }}>{[documentTitle(), chapterName()].filter(Boolean).join(" · ")}</Text>
        </View>
      </View>
      <View class="flex-row items-center gap-2">
        <GlyphButton name="back" label={t("上一句")} onPress={() => void step(-1)} />
        <PlayButton size={36} />
        <GlyphButton name="forward" label={t("下一句")} onPress={() => void step(1)} />
      </View>
      <View class={`flex-row items-center justify-end gap-1 ${roomy() ? "flex-1" : ""}`}>
        <If when={roomy()}>
          <Button class="self-center" size="small" variant="ghost" label={`${rate()}×`} accessibilityLabel={`${t("朗读速度")}：${rate()}×`} onPress={popRates} />
          <Button class="self-center" size="small" variant="ghost" label={sleepName(sleep())} accessibilityLabel={`${t("定时停止")}：${sleepName(sleep())}`} onPress={popSleep} />
          <Button class="self-center" size="small" variant="ghost" label={voiceName()} accessibilityLabel={`${t("朗读的声音")}：${voiceName()}`} onPress={() => openSettings("voice", () => undefined)} />
        </If>
        <GlyphButton name="close" label={t("停止朗读")} onPress={stopSpeech} />
      </View>
    </View>
  );
}

/** A choice of the player: a sign, and what is chosen below it. */
function Setting(props: { glyph?: GlyphName; sign?: string; name: string; value: string; onPress: () => void }) {
  return (
    <View
      role="button" accessibilityLabel={`${props.name}：${props.value}`} class="flex-1 items-center gap-1 rounded-xl py-2 hover:bg-foreground/5 active:bg-foreground/10"
      style={{ minWidth: 0 }} onPress={props.onPress}
    >
      <View class="items-center justify-center" style={{ height: 24 }}>
        {props.glyph ? <Glyph name={props.glyph} size={20} /> : <Text class="text-base font-semibold text-foreground">{props.sign ?? ""}</Text>}
      </View>
      <Text class="px-1 text-xs text-muted-foreground" style={{ numberOfLines: 1 }}>{props.value}</Text>
    </View>
  );
}

function Controls(props: { cover: number }) {
  let width = 1;
  const pointed = signal<number | null>(null);
  const share = () => pages().length < 2 ? 0 : said().page / (pages().length - 1);
  const pageAt = (x: number) => Math.max(0, Math.min(pages().length - 1, Math.round(x / Math.max(1, width) * (pages().length - 1))));
  return (
    <View class="items-center gap-6" style={{ width: 380 }}>
      <Cover book={book()} box={{ width: Math.round(props.cover * 0.69), height: props.cover }} />
      <View class="items-center gap-1 self-stretch">
        <Text class="font-bold text-foreground" style={{ fontSize: 20, lineHeight: 28, numberOfLines: 2, textAlign: "center" }}>{documentTitle()}</Text>
        <Text class="text-sm text-muted-foreground" style={{ numberOfLines: 1, textAlign: "center" }}>{chapterName()}</Text>
      </View>
      <View class="gap-2 self-stretch">
        <View
          testID="listen-progress" accessibilityLabel={t("第 {0} 页，共 {1} 页", said().page + 1, pages().length)} class="justify-center" style={{ height: 16, cursor: "pointer" }}
          onLayout={({ bounds }) => { width = bounds.size.width; }} onMouseMove={({ position }) => pointed.set(pageAt(position.x))} onMouseLeave={() => pointed.set(null)}
          onPress={({ position }) => void listenAt(pageAt(position.x))}
        >
          <View class="rounded-full bg-foreground/10" style={{ height: 5, pointerEvents: "none" }}>
            <View class="rounded-full bg-primary" style={{ height: 5, width: `${share() * 100}%` }} />
          </View>
        </View>
        <View class="flex-row justify-between">
          <Caption>{t("第 {0} 页", (pointed() ?? said().page) + 1)}</Caption>
          <Caption>{`${Math.round((pointed() === null ? share() : (pointed() ?? 0) / Math.max(1, pages().length - 1)) * 100)}%`}</Caption>
        </View>
      </View>
      <View class="flex-row items-center gap-5">
        <GlyphButton name="previous" label={t("上一章")} onPress={() => listenToChapter(-1)} />
        <GlyphButton name="rewind" label={t("上一句")} onPress={() => void step(-1)} />
        <PlayButton size={64} />
        <GlyphButton name="ahead" label={t("下一句")} onPress={() => void step(1)} />
        <GlyphButton name="next" label={t("下一章")} onPress={() => listenToChapter(1)} />
      </View>
      <View class="flex-row gap-2 self-stretch">
        <Setting sign={`${rate()}×`} name={t("朗读速度")} value={t("倍速")} onPress={popRates} />
        <Setting glyph="timer" name={t("定时停止")} value={sleepName(sleep())} onPress={popSleep} />
        <Setting glyph="headphones" name={t("朗读的声音")} value={voiceName()} onPress={() => openSettings("voice", () => undefined)} />
      </View>
    </View>
  );
}

/** What is said on this page, as the words of a song go by: a press goes on from there. */
function Script() {
  const rows = new Map<number, ViewRef>();
  effect(() => {
    const { index } = said();
    sentences();
    setTimeout(() => rows.get(index)?.reveal(), 60);
  });
  return (
    <Scroll style={{ flex: 1, minHeight: 0 }} contentStyle={{ paddingVertical: 40, gap: 4 }} testID="script">
      {sentences().map((item, index) => {
          const now = () => said().index === index;
          return (
            <View
              role="button" accessibilityLabel={item.text} class="rounded-xl px-4 py-2 hover:bg-foreground/5" onPress={() => void listenAt(said().page, index)}
              ref={(node: ViewRef) => { rows.set(index, node); }}
            >
              <Text class={now() ? "font-semibold text-foreground" : "text-muted-foreground"} style={{ fontSize: now() ? 20 : 17, lineHeight: 30 }}>{item.text}</Text>
            </View>
          );
        })}
    </Scroll>
  );
}

function ChapterList() {
  return (
    <Scroll style={{ flex: 1, minHeight: 0 }} contentStyle={{ paddingVertical: 16 }}>
      {chapters().map((chapter, index) => {
        const here = () => chapterAt(said().page) === index;
        return (
          <View
            role="button" accessibilityLabel={chapter.title} accessibilityState={{ selected: here() }} class="flex-row items-center gap-3 rounded-lg px-4 hover:bg-foreground/5"
            style={{ height: 40 }} onPress={() => void listenAt(chapter.page)}
          >
            <Text class={`flex-1 text-sm ${here() ? "font-semibold text-primary" : "text-foreground"}`} style={{ numberOfLines: 1 }}>{chapter.title.trim()}</Text>
            <Caption>{`${chapter.page + 1}`}</Caption>
          </View>
        );
      })}
    </Scroll>
  );
}

/** The player: the book, what is being said, and all there is to choose. */
export function ListenPage() {
  const beside = signal<"script" | "chapters">("script");
  const wide = () => interfaceWidth() >= 900;
  return (
    <View testID="listen" class="flex-1 bg-background">
      <View desktop={{ windowDrag: true }} class="flex-row items-center px-3" style={{ height: TOP_BAR_HEIGHT }}>
        <WindowButtonsSpace side="left" />
        <IconButton class="self-center" icon="chevron-down" label={t("收起播放页")} onPress={() => listenOpen.set(false)} />
        <View class="flex-1" />
        <GlyphButton name="close" label={t("停止朗读")} onPress={stopSpeech} />
        <WindowButtonsSpace side="right" />
      </View>
      <View class="flex-1 flex-row justify-center gap-12 px-8 pb-6" style={{ minHeight: 0 }}>
        <View class="items-center justify-center"><Controls cover={Math.max(120, Math.min(300, readerSize().height - 400))} /></View>
        <If when={wide()}>
          <View class="flex-1" style={{ maxWidth: 620, minHeight: 0 }}>
            <If when={chapters().length > 1}>
              <View class="flex-row justify-center"><Choices
                label={t("播放页内容")} value={beside()} onChange={(value) => beside.set(value)}
                items={[{ value: "script", label: t("文稿") }, { value: "chapters", label: t("目录") }]}
              /></View>
            </If>
            <If when={beside() === "script"} else={<ChapterList />}><Script /></If>
          </View>
        </If>
      </View>
    </View>
  );
}
