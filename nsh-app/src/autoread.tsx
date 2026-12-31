import { t } from "./i18n";
import { effect, keymap, signal, Storage, Text, untracked, View } from "nsh";
import { Caption, IconButton } from "nsh-omarchy";
import { GlyphButton } from "./icons";
import { afterLeaving, autoRead, currentPage, documentId, goToPage, pages, presenting, readerSize, readerWindow, readOn, scrollDocument, scrollOffset,
  hasPart, setViewMode, turnOn, spreadIndexOf, spreads, viewMode,
} from "./store";
import { stopSpeech } from "./speech";
import type { ViewMode } from "./types";

const STORAGE_KEY = "autoread";

/** How long a window full of text takes to read, in seconds. */
export const PACES = [10, 15, 20, 25, 30, 40, 50, 60, 80, 100, 120, 180];
const pace = signal(40);
/** How much of the wait before the next page is over, 0..1. */
const waited = signal(0);

let frame: number | undefined;
let last = 0;
let left = 0;
/** Where the page is, finer than the scroll view tells: the steps are smaller than a pixel. */
let exact = 0;

const atEnd = () => !hasPart(1) && spreadIndexOf(currentPage()) >= spreads().length - 1;

function tick(time: number) {
  frame = undefined;
  if (autoRead() !== "playing")
    return;
  // A window that was hidden for a while does not jump.
  const seconds = Math.min(0.1, Math.max(0, (time - last) / 1000));
  last = time;
  const height = Math.max(1, readerSize().height);
  if (scrollOffset.max - scrollOffset.y > 1) {
    if (Math.abs(exact - scrollOffset.y) > 3)
      exact = scrollOffset.y;
    exact = Math.min(scrollOffset.max, exact + seconds * height / pace());
    scrollDocument(exact - scrollOffset.y);
    left = pace();
    waited.set(0);
  } else if (viewMode() === "single") {
    left -= seconds;
    waited.set(Math.max(0, Math.min(1, 1 - left / pace())));
    if (left <= 0) {
      if (atEnd()) {
        stopAutoRead();
        return;
      }
      turnOn(1);
      exact = 0;
      left = pace();
      waited.set(0);
    }
  } else if (atEnd()) {
    stopAutoRead();
    return;
  }
  frame = requestAnimationFrame(tick);
}

function run() {
  autoRead.set("playing");
  cancelAnimationFrame(frame);
  exact = scrollOffset.y;
  left = pace() * (1 - waited());
  frame = requestAnimationFrame((time) => {
    last = time;
    tick(time);
  });
}

export function stopAutoRead() {
  cancelAnimationFrame(frame);
  frame = undefined;
  autoRead.set("off");
  waited.set(0);
}

/** The key: scrolls and turns the pages by itself, rests, goes on. */
export function toggleAutoRead() {
  if (pages().length === 0)
    return;
  if (autoRead() === "playing") {
    autoRead.set("paused");
    return;
  }
  stopSpeech();
  run();
}

export function changePace(delta: 1 | -1) {
  // Faster is less time.
  const at = PACES.indexOf(pace()) - delta;
  pace.set(PACES[Math.max(0, Math.min(PACES.length - 1, at))]);
  left = Math.min(left, pace());
  save();
}

export function AutoReadBar() {
  const playing = () => autoRead() === "playing";
  keymap.bind("space", toggleAutoRead);
  keymap.bind("plus", () => changePace(1));
  keymap.bind("minus", () => changePace(-1));
  effect(() => {
    currentPage();
    left = untracked(pace);
    queueMicrotask(() => waited.set(0));
  });
  return (
    <View testID="autoread-bar" class="flex-row items-center gap-2 border-t border-border bg-background px-3" style={{ height: 40 }}>
      <View class="absolute bg-primary" style={{ left: 0, top: 0, height: 1, width: `${waited() * 100}%` }} />
      <GlyphButton name={playing() ? "pause" : "play"} label={playing() ? t("暂停自动阅读") : t("继续自动阅读")} onPress={toggleAutoRead} />
      <Text class="flex-1 text-xs text-muted-foreground" style={{ numberOfLines: 1 }}>{t("自动滚动，到页尾时翻页")}</Text>
      <IconButton class="self-center" icon="minus" size="small" label={t("慢一点")} onPress={() => changePace(-1)} />
      <Caption>{t("每屏 {0} 秒", pace())}</Caption>
      <IconButton class="self-center" icon="plus" size="small" label={t("快一点")} onPress={() => changePace(1)} />
      <GlyphButton name="close" label={t("停止自动阅读")} onPress={stopAutoRead} />
    </View>
  );
}

/** The heights of the ruler, in points. */
const RULERS = [32, 56, 96];
export const rulerOn = signal(false);
const ruler = signal(RULERS[1]);
/** The middle of the ruler, in points from the top of the pages. */
const rulerAt = signal(200);

export const toggleRuler = () => rulerOn.update((on) => !on);

export function pointRuler(y: number) {
  if (rulerOn())
    rulerAt.set(y);
}

/** Moves the ruler by its height. At the end of the window the page goes on. */
function stepRuler(delta: 1 | -1) {
  const next = rulerAt() + delta * ruler();
  const half = ruler() / 2;
  if (next + half > readerSize().height || next - half < 0) {
    readOn(delta, 0.8);
    rulerAt.set(delta > 0 ? half + 24 : readerSize().height - half - 24);
  } else {
    rulerAt.set(next);
  }
}

/** Leaves the line that is read bright, and darkens the page above and below it. */
export function ReadingRuler() {
  keymap.bind("down", () => stepRuler(1), { repeat: true });
  keymap.bind("up", () => stepRuler(-1), { repeat: true });
  keymap.bind("shift+u", () => {
    ruler.set(RULERS[(RULERS.indexOf(ruler()) + 1) % RULERS.length]);
    save();
  });
  const top = () => Math.max(0, rulerAt() - ruler() / 2);
  return (
    <View testID="ruler" class="absolute" style={{ left: 0, top: 0, right: 0, bottom: 0, pointerEvents: "none" }}>
      <View style={{ height: top(), backgroundColor: "#00000059" }} />
      <View class="border-t border-b border-primary" style={{ height: ruler() }} />
      <View class="flex-1" style={{ backgroundColor: "#00000059" }} />
    </View>
  );
}

let before: { mode: "normal" | "maximized" | "fullScreen"; view: ViewMode } | null = null;

afterLeaving.push(() => {
  if (autoRead() !== "off")
    stopAutoRead();
  if (!presenting())
    return;
  if (pages().length === 0) {
    togglePresentation();
    return;
  }
  // The next document has a view of its own to come back to.
  if (before)
    before = { ...before, view: viewMode() };
  setViewMode("single");
});

/** Shows nothing but the pages, over the whole screen. */
export function togglePresentation() {
  const win = readerWindow.current;
  if (presenting()) {
    const page = currentPage();
    presenting.set(false);
    if (before) {
      if (before.mode !== "fullScreen")
        win?.setMode(before.mode === "maximized" ? "maximized" : "normal");
      setViewMode(before.view);
      goToPage(page);
    }
    before = null;
    return;
  }
  if (pages().length === 0)
    return;
  const mode = win?.state()?.mode;
  before = { mode: mode === "fullScreen" || mode === "maximized" ? mode : "normal", view: viewMode() };
  setViewMode("single");
  presenting.set(true);
  win?.setMode("fullScreen");
}

function save() {
  void Storage.setItem(STORAGE_KEY, JSON.stringify({ pace: pace(), ruler: ruler() })).catch(() => undefined);
}

export async function loadAutoRead() {
  try {
    const saved = JSON.parse(await Storage.getItem(STORAGE_KEY) ?? "{}");
    if (PACES.includes(saved?.pace))
      pace.set(saved.pace);
    if (RULERS.includes(saved?.ruler))
      ruler.set(saved.ruler);
  } catch {
    // The usual pace does.
  }
}
