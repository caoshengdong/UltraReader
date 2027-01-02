import { computed, effect, lifecycle, safeArea, signal, Text, token, View } from "nsh";
import { MenuButton, Slider } from "nsh/base";
import { Speech } from "ultra-reader-native";
import {
  findAgain, listenAt, listenToChapter, pauseSpeech, rate, RATES, readsFrom, said, sentences, setRate, setSleep, sleep, SLEEP, sleepName, speech, startSpeech, step, stopSpeech, toggleSpeech,
} from "./aloud";
import { chaptersOf, headingAt } from "./headings";
import { t } from "./i18n";
import { Glyph } from "./icons";
import type { GlyphName } from "./icons";
import { afterTurn, authorOf, barsShown, beforeLeaving, coverOf, documentId, documentTitle, goTo, openPanel, outline, page, pageArea, pages, panel, paper, paperColor } from "./phone";
import { clearMarks } from "./phone-marks";
import { chosenText } from "./phone-page";
import { Cover } from "./phone-library";
import { Sheet } from "./phone-sheet";
import { PAPER_INK } from "./types";
import { voiceName } from "./voice-choice";

/** Listening to a book on a phone: the bar below the page, the player, and what the lock screen shows. */

const chapters = computed(() => chaptersOf(outline()));
/** The page the reading aloud showed last, or -1. While the reader looks at another one it stays there. */
let shown = -1;

readsFrom({
  id: documentId,
  pageCount: () => pages().length,
  chapters,
  from: () => ({ page: page(), rect: chosenText()?.part.rects[0] }),
  begins: () => { shown = -1; },
  begun: clearMarks,
  show: (index) => {
    if (index !== page() && (shown < 0 || shown === page()))
      goTo(index, lifecycle() === "active");
    if (index === page())
      shown = index;
  },
});

beforeLeaving.push(() => {
  if (speech() !== "off")
    stopSpeech();
  void Speech.show("").catch(() => undefined);
});

// In another layout the sentence that is said is on this page or on one beside it.
afterTurn.push((anew) => {
  if (!anew || speech() === "off")
    return;
  shown = page();
  void findAgain([page(), page() + 1, page() - 1, page() + 2]);
});

const isPlaying = () => speech() === "playing";
/** The reader turned to another page than the one that is read aloud. */
const isAway = () => said().page !== page();
const chapterName = () => chapters()[headingAt(chapters(), said().page)]?.title.trim() ?? "";
const sentence = () => sentences()[said().index]?.text ?? "";

/** The button of the bar: begins at this page, or shows the player. */
export function listenHere() {
  barsShown.set(false);
  if (speech() === "off")
    void startSpeech();
  else
    panel.set("listen");
}

/** Tells the lock screen what is read aloud and does what is asked for there. For the root of the app. */
export function listensToSystem() {
  let told = "";
  let waiting = false;
  effect(() => {
    const what = speech() === "off" ? "" : JSON.stringify({ title: documentTitle(), author: authorOf(), chapter: chapterName(), cover: coverOf(), playing: isPlaying() });
    if (what === told)
      return;
    told = what;
    void Speech.show(what).catch(() => undefined);
    if (what !== "" && !waiting)
      void obeyAll();
  });
  /** A call or another app took the sound while it was reading. */
  let interrupted = false;
  const obey = (what: string) => {
    if (speech() === "off")
      return;
    if (what === "next" || what === "previous")
      return void step(what === "next" ? 1 : -1);
    const plays = isPlaying();
    if (what === "resume" ? interrupted && !plays : what === "play" ? !plays : what === "toggle")
      toggleSpeech();
    else if (what === "pause" || what === "interrupted")
      pauseSpeech();
    interrupted = what === "interrupted" && plays;
  };
  /** Until there is nobody who could ask, as on a computer. */
  async function obeyAll() {
    waiting = true;
    try {
      for (let what = await Speech.asked(); what !== ""; what = await Speech.asked())
        obey(what);
    } catch {
      // It is tried again once the reading rests or goes on.
    }
    waiting = false;
  }
}

function Round(props: { name: GlyphName; label: string; size: number; glyph?: number; color?: string; class?: string; testID?: string; onPress: () => void }) {
  return (
    <View
      role="button" testID={props.testID} accessibilityLabel={props.label} hitSlop={6} class={`items-center justify-center rounded-full active:opacity-50 ${props.class ?? ""}`}
      style={{ width: props.size, height: props.size }} onPress={props.onPress}
    >
      <Glyph name={props.name} size={props.glyph ?? 20} color={props.color} />
    </View>
  );
}

/** The height of what can be pressed in the bar. Below it is the room the system keeps for itself. */
const BAR = 44;

const playName = () => isPlaying() ? t("暂停朗读") : t("继续朗读");

/** What is read aloud: the foot of the screen from side to side, from the end of the page down. */
export function ListenBar() {
  const ink = () => PAPER_INK[paper()];
  // The signs of the buttons, not the room around them, begin and end where the lines of a book do.
  const side = 7;
  return (
    <View
      testID="phone-listen-bar" class="absolute inset-x-0 bottom-0 flex-row items-start"
      style={{ top: pageArea().top + pageArea().height, paddingLeft: safeArea().left + side, paddingRight: safeArea().right + side, backgroundColor: paperColor() }}
    >
      <View style={{ position: "absolute", top: 0, left: 0, right: 0, height: 0.5, backgroundColor: ink(), opacity: 0.25, pointerEvents: "none" }} />
      <Round name={isPlaying() ? "pause" : "play"} label={playName()} size={BAR} color={ink()} onPress={toggleSpeech} />
      <If when={!isAway()} else={
        <View role="button" testID="phone-listen-return" class="flex-1 items-center justify-center active:opacity-50" style={{ height: BAR }} onPress={() => { shown = said().page; goTo(said().page); }}>
          <Text class="text-sm font-medium text-primary" style={{ numberOfLines: 1 }}>{t("回到正在朗读的第 {0} 页", said().page + 1)}</Text>
        </View>
      }>
        <View role="button" accessibilityLabel={t("打开播放页")} class="flex-1 justify-center px-1 active:opacity-50" style={{ height: BAR }} onPress={() => panel.set("listen")}>
          <Text style={{ fontSize: 14, color: ink(), opacity: 0.75, numberOfLines: 1 }}>{sentence()}</Text>
        </View>
      </If>
      <Round name="close" label={t("停止朗读")} size={BAR} glyph={18} color={ink()} onPress={stopSpeech} />
    </View>
  );
}

function Setting(props: { sign?: string; glyph?: GlyphName; value: string }) {
  return (
    <View class="items-center gap-1 rounded-2xl bg-muted px-2 py-3" style={{ pointerEvents: "none" }}>
      <View class="items-center justify-center" style={{ height: 24 }}>
        {props.glyph ? <Glyph name={props.glyph} size={20} /> : <Text class="text-base font-semibold text-foreground">{props.sign ?? ""}</Text>}
      </View>
      <Text class="text-xs text-muted-foreground" style={{ numberOfLines: 1 }}>{props.value}</Text>
    </View>
  );
}

/** The player: where the reading is, and how it is read. */
export function ListenPanel() {
  const drawn = signal(-1);
  const at = () => drawn() < 0 ? said().page : drawn();
  effect(() => {
    if (speech() === "off")
      queueMicrotask(() => panel.set(""));
  });
  return (
    <Sheet title={t("朗读")} testID="phone-listen-panel">
      <View class="gap-5 px-5 pb-3 pt-1">
        <View class="flex-row items-center gap-4">
          <If when={coverOf() !== ""}>
            <Cover book={{ path: "", name: "", changed: 0, id: "", title: documentTitle(), author: authorOf(), cover: coverOf() }} width={64} />
          </If>
          <View class="flex-1 gap-1">
            <Text class="text-lg font-semibold text-foreground" style={{ numberOfLines: 2 }}>{documentTitle()}</Text>
            <Text class="text-sm text-muted-foreground" style={{ numberOfLines: 1 }}>{chapterName() || authorOf()}</Text>
          </View>
        </View>
        <Text testID="phone-listen-sentence" class="text-base text-foreground" style={{ height: 72, lineHeight: 24, numberOfLines: 3 }}>{sentence()}</Text>
        <View class="gap-1">
          <Slider
            testID="phone-listen-progress" accessibilityLabel={t("第 {0} 页，共 {1} 页", at() + 1, pages().length)} min={0} max={Math.max(1, pages().length - 1)} value={at()}
            trackClass="h-8 justify-center" indicatorClass="h-1 rounded-full bg-foreground/10" rangeClass="rounded-full bg-primary" thumbClass="size-4 rounded-full bg-primary"
            onChange={({ value }) => drawn.set(value as number)}
            onChangeEnd={({ value }) => { drawn.set(-1); shown = page(); void listenAt(value as number); }}
          />
          <View class="flex-row justify-between">
            <Text class="text-xs text-muted-foreground">{t("第 {0} 页", at() + 1)}</Text>
            <Text class="text-xs text-muted-foreground">{`${Math.round(at() / Math.max(1, pages().length - 1) * 100)}%`}</Text>
          </View>
        </View>
        <View class="flex-row items-center justify-between px-2">
          <Round name="previous" label={t("上一章")} size={44} glyph={22} onPress={() => listenToChapter(-1)} />
          <Round name="rewind" label={t("上一句")} size={44} glyph={24} onPress={() => void step(-1)} />
          <Round name={isPlaying() ? "pause" : "play"} testID="phone-listen-play" label={playName()} size={68} glyph={30} color={token("primary-foreground")} class="bg-primary" onPress={toggleSpeech} />
          <Round name="ahead" label={t("下一句")} size={44} glyph={24} onPress={() => void step(1)} />
          <Round name="next" label={t("下一章")} size={44} glyph={22} onPress={() => listenToChapter(1)} />
        </View>
        <View class="flex-row gap-3">
          <MenuButton
            class="flex-1" accessibilityLabel={`${t("朗读速度")}: ${rate()}×`} title={t("朗读速度")}
            items={RATES.map((value) => ({ id: `${value}`, label: `${value}×`, checked: value === rate() }))} onSelect={({ id }) => setRate(Number(id))}
          ><Setting sign={`${rate()}×`} value={t("倍速")} /></MenuButton>
          <MenuButton
            class="flex-1" accessibilityLabel={`${t("定时停止")}: ${sleepName(sleep())}`} title={t("定时停止")}
            items={SLEEP.map((value) => ({ id: value, label: sleepName(value), checked: value === sleep() }))} onSelect={({ id }) => setSleep(id as (typeof SLEEP)[number])}
          ><Setting glyph="timer" value={sleepName(sleep())} /></MenuButton>
          <View role="button" testID="phone-listen-voice" accessibilityLabel={`${t("朗读的声音")}: ${voiceName()}`} class="flex-1 active:opacity-60" onPress={() => openPanel("voices")}>
            <Setting glyph="headphones" value={voiceName()} />
          </View>
        </View>
      </View>
    </Sheet>
  );
}
