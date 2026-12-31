import { Input } from "nsh/base";
import { Clipboard, keyboardFrame, safeArea, signal, Text, View, windowSize } from "nsh";
import { Haptics } from "nsh/mobile";
import { toast } from "nsh-omarchy";
import { startSpeech } from "./aloud";
import { t } from "./i18n";
import { Glyph } from "./icons";
import { addHighlight, HIGHLIGHT_COLORS, HIGHLIGHT_NAMES, HIGHLIGHT_PAINT, highlightColor, highlightsOn, notes, removeHighlight, updateHighlight } from "./notes";
import type { Highlight, HighlightColor } from "./notes";
import { afterTurn, page, pageArea, panel } from "./phone";
import { choose, chosenText, holding, inside, placeAt, pointOf } from "./phone-page";
import type { Point } from "./phone-page";
import type { PageRect } from "./types";

/** What a finger does with text on a phone: choosing it, marking it and writing about it. */

/** The highlight whose menu is shown. */
export const marked = signal("");
const markedOne = () => notes().highlights.find(({ id }) => id === marked());

export function clearMarks() {
  chosenText.set(null);
  marked.set("");
}

// On another page or in another layout it is elsewhere.
afterTurn.push(() => marked.set(""));

/** Shows the menu of the highlight at a place of the page. Returns whether there is one. */
export function touchMark(place: Point) {
  const found = highlightsOn(page()).findLast((item) => item.style !== "note" && item.style !== "ink" && item.rects.some((rect) => inside(rect, place, 0.006)));
  if (found)
    marked.set(found.id);
  return found !== undefined;
}

/** The place in the text a rectangle of it starts or ends with. */
const edge = (rect: PageRect, end: boolean): Point => ({ x: end ? rect.x + rect.width - Math.min(0.002, rect.width / 4) : rect.x + Math.min(0.002, rect.width / 4), y: rect.y + rect.height / 2 });
const ends = () => {
  const rects = chosenText()?.part.rects ?? [];
  return rects.length > 0 ? { from: edge(rects[0], false), to: edge(rects[rects.length - 1], true) } : null;
};

/** The word a finger was held on, while the finger stays down. */
let held: { from: Point; to: Point } | null = null;

export async function hold(point: Point) {
  marked.set("");
  chosenText.set(null);
  const place = placeAt(point);
  if (place.x < 0 || place.x > 1 || place.y < 0 || place.y > 1)
    return;
  holding.set(true);
  await choose(place, place, true);
  held = holding() ? ends() : null;
  if (chosenText())
    Haptics.selection();
}
/** The finger goes on after it was held: the text from the word to it is chosen. Returns whether it does that. */
export function holdOn(point: Point) {
  if (!held)
    return false;
  const place = placeAt(point);
  const before = place.y < held.from.y - 0.012 || (Math.abs(place.y - held.from.y) <= 0.012 && place.x < held.from.x);
  void choose(before ? place : held.from, before ? held.to : place);
  return true;
}
export function letGo() {
  held = null;
  if (holding())
    holding.set(false);
}

const KNOB = 11;
/** The knob at an end of the chosen text, which a finger draws to another place. */
function Handle(props: { end: boolean }) {
  let fixed: Point | null = null;
  let away: Point = { x: 0, y: 0 };
  const rect = () => {
    const rects = chosenText()?.part.rects ?? [];
    return rects[props.end ? rects.length - 1 : 0];
  };
  const top = () => pointOf({ x: rect().x + (props.end ? rect().width : 0), y: rect().y });
  const bottom = () => pointOf({ x: rect().x + (props.end ? rect().width : 0), y: rect().y + rect().height });
  return (
    <View
      testID={props.end ? "phone-chosen-end" : "phone-chosen-start"}
      style={{ position: "absolute", left: top().x - 22, top: top().y - 18, width: 44, height: bottom().y - top().y + 36, alignItems: "center" }}
      onStartShouldSetResponder={() => true} onResponderTerminationRequest={() => false}
      onResponderGrant={(event) => {
        const both = ends();
        fixed = both && (props.end ? both.from : both.to);
        const own = both && pointOf(props.end ? both.to : both.from);
        away = own ? { x: own.x - event.pageX, y: own.y - event.pageY } : away;
        return true;
      }}
      onResponderMove={(event) => {
        const place = placeAt({ x: event.pageX + away.x, y: event.pageY + away.y });
        if (fixed)
          void choose(props.end ? fixed : place, props.end ? place : fixed);
      }}
      onResponderRelease={() => { fixed = null; }} onResponderTerminate={() => { fixed = null; }}
    >
      <View style={{ position: "absolute", left: 21, width: 2, top: 18, bottom: 18, backgroundColor: "#0a84ff" }} />
      <View style={{ position: "absolute", left: 22 - KNOB / 2, width: KNOB, height: KNOB, borderRadius: KNOB / 2, backgroundColor: "#0a84ff", ...(props.end ? { bottom: 18 - KNOB } : { top: 18 - KNOB }) }} />
    </View>
  );
}

/** The highlight that is written about. */
export const written = signal("");

function mark(color: HighlightColor) {
  const one = markedOne();
  if (one)
    return updateHighlight(one.id, { color });
  const chosen = chosenText();
  if (!chosen)
    return undefined;
  const added = addHighlight([chosen.part], chosen.text, color, "mark");
  clearMarks();
  return added;
}

function write(item: Highlight | undefined | void) {
  if (!item)
    return;
  written.set(item.id);
  clearMarks();
  panel.set("note");
}

async function copy() {
  const text = chosenText()?.text ?? markedOne()?.text ?? "";
  clearMarks();
  if (text === "")
    return;
  await Clipboard.writeText(text);
  toast({ id: "copied", title: t("已复制"), kind: "success", timeout: 1500 });
}

const MENU_HEIGHT = 52;
/** Narrower where the screen is. */
const colorWidth = () => windowSize().width < 370 ? 30 : 38;
const iconWidth = () => windowSize().width < 370 ? 40 : 45;

/** What can be done with the chosen text or a highlight, beside it. */
function MarkMenu() {
  const rects = () => chosenText()?.part.rects ?? markedOne()?.rects ?? [];
  const width = () => 16 + HIGHLIGHT_COLORS.length * colorWidth() + 3 * iconWidth();
  const at = () => {
    const [first, last] = [rects()[0], rects()[rects().length - 1]];
    const [above, below] = [pointOf(first).y, pointOf({ x: last.x, y: last.y + last.height }).y];
    const [least, most] = [safeArea().top + 4, windowSize().height - safeArea().bottom - MENU_HEIGHT - 8];
    const middle = rects().reduce((sum, rect) => sum + pointOf({ x: rect.x + rect.width / 2, y: 0 }).x, 0) / rects().length;
    // Above the text, or below it where that would be off the screen; over the end of a text that fills the page.
    const top = above - MENU_HEIGHT - 22 >= least ? above - MENU_HEIGHT - 22 : Math.min(most, below + 26);
    return { top: Math.max(least, Math.min(most, top)), left: Math.max(safeArea().left + 8, Math.min(windowSize().width - safeArea().right - width() - 8, middle - width() / 2)) };
  };
  const icon = (name: "note" | "copy" | "trash" | "headphones", label: string, act: () => void) => (
    <View role="button" accessibilityLabel={label} class="items-center justify-center active:opacity-50" style={{ width: iconWidth(), height: MENU_HEIGHT }} onPress={act}><Glyph name={name} size={20} /></View>
  );
  return (
    <View testID="phone-mark-menu" class="absolute flex-row items-center rounded-2xl border border-border bg-popover px-2 shadow-lg" style={{ ...at(), width: width(), height: MENU_HEIGHT }}>
      {HIGHLIGHT_COLORS.map((color) => (
        <View
          role="button" accessibilityLabel={t("用{0}高亮", t(HIGHLIGHT_NAMES[color]))} accessibilityState={{ selected: markedOne()?.color === color }}
          class="items-center justify-center active:opacity-50" style={{ width: colorWidth(), height: MENU_HEIGHT }} onPress={() => { mark(color); marked.set(""); }}
        >
          <View class={`items-center justify-center rounded-full border-2 ${markedOne()?.color === color ? "border-foreground" : "border-transparent"}`} style={{ width: 30, height: 30 }}>
            <View class="rounded-full" style={{ width: 22, height: 22, backgroundColor: HIGHLIGHT_PAINT[color].swatch }} />
          </View>
        </View>
      ))}
      {icon("note", t("批注"), () => write(markedOne() ?? mark(highlightColor())))}
      {icon("copy", t("复制"), () => void copy())}
      <If when={markedOne() === undefined}>{icon("headphones", t("从这里朗读"), () => void startSpeech())}</If>
      <If when={markedOne() !== undefined}>{icon("trash", t("删除高亮"), () => { removeHighlight(marked()); marked.set(""); })}</If>
    </View>
  );
}

/** What lies over the pages while text is chosen or a highlight was touched. */
export function Marks() {
  return (
    <>
      <If when={(chosenText()?.part.rects.length ?? 0) > 0}><Handle end={false} /><Handle end /></If>
      <If when={(chosenText()?.part.rects ?? markedOne()?.rects ?? []).length > 0}><MarkMenu /></If>
    </>
  );
}

/** Where a note is written, over the keyboard. What is written is kept at once. */
export function NotePanel() {
  const item = () => notes().highlights.find(({ id }) => id === written());
  const room = () => Math.max(96, Math.min(180, pageArea().height - keyboardFrame().height - 190));
  const done = () => panel.set("");
  return (
    <View class="absolute inset-0 justify-end">
      <View class="absolute inset-0 bg-black/30" accessibilityLabel={t("完成")} onPress={done} />
      <View testID="phone-note-panel" class="gap-3 rounded-t-3xl bg-background px-5 pt-5" style={{ paddingBottom: Math.max(safeArea().bottom, keyboardFrame().height) + 12 }}>
        <View class="flex-row items-center justify-between">
          <Text class="text-lg font-semibold text-foreground">{t("批注")}</Text>
          <View role="button" hitSlop={12} class="active:opacity-50" onPress={done}><Text class="text-base font-semibold text-primary">{t("完成")}</Text></View>
        </View>
        <View class="flex-row gap-3">
          <View class="rounded-full" style={{ width: 4, backgroundColor: HIGHLIGHT_PAINT[item()?.color ?? "yellow"].swatch }} />
          <Text class="flex-1 text-sm text-muted-foreground" style={{ numberOfLines: 2 }}>{item()?.text ?? ""}</Text>
        </View>
        <Input
          class="rounded-xl bg-muted p-3 text-base text-foreground" style={{ height: room() }} multiline autoFocus placeholder={t("写点批注…")} accessibilityLabel={t("批注")}
          value={item()?.note ?? ""} onChange={({ value }) => updateHighlight(written(), { note: value })}
        />
      </View>
    </View>
  );
}
