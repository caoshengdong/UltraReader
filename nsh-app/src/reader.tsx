import { openPicture } from "./picture";
import { openSource } from "./info";
import { keyNow } from "./keys";
import { findPaper, openDictionary, webMenu } from "./dictionary";
import { t, tn } from "./i18n";
import { Choices } from "./parts";
import { Clipboard, effect, List, Scroll, signal, Text, untracked, View } from "nsh";
import type { ViewRef } from "nsh";
import { Menu, windowState } from "nsh/desktop";
import { Button, Caption, Icon, IconButton, Input, ListItem, Progress, ResizablePanel, ResizablePanelGroup, toast } from "nsh-omarchy";
import { PageImage, Pdf } from "ultra-reader-native";
import { Beside, besidePage, besideWidth, showBeside } from "./beside";
import { captureFrame, CapturePrompt, capturing, finishCapture, frameBetween } from "./capture";
import { marking, MarkPrompt } from "./marks";
import {
  besideSpace, canGoBack, changePage, documentKind, changeZoom, columnBox, cropBox, currentPage, findColumns, readsColumns, showPart, turnOn, currentSpread, documentVersion, errorText, fitMode,
  goBack, goToPage, pageVersion, keepPosition, outline, drawnColors, paperColor, pageDimensions, pages, pageShift,
  pageIsGround, presenting, readerRefs, readerSize, rotation, screenRotation, scrollOffset, selection, showSidebar, sidebarSize, sidebarTab,
  SPREAD_GAP, spreadIndexOf, spreadPlaces, spreads, toggleCurrentBookmark, viewMode,
  hasSource,
  rightToLeft, spotted,
} from "./store";
import {
  addHighlight, bookmarkOn, HIGHLIGHT_COLORS, HIGHLIGHT_NAMES, HIGHLIGHT_PAINT, HIGHLIGHT_STYLES, highlightColor, highlightStyle,
  highlightsOn, markedPart, notes, removeHighlight, STYLE_NAMES, updateHighlight,
} from "./notes";
import type { HighlightColor, HighlightStyle } from "./notes";
import { citedAt, followLink, LinkPreview, linksOf, linkUnder, PageHints } from "./links";
import type { PageLink, PointedLink } from "./links";
import { DrawBar, drawing, Drawings, drawnUnder, drawTo, finishLine, putNote, toggleDrawing } from "./draw";
import { clearForm, fieldUnder, filledIn, finishField, FormFields, pressField, saveFilledCopy } from "./forms";
import { NotesList } from "./notebook";
import { listenFrom, saidOn } from "./speech";
import { pointRuler, ReadingRuler, rulerOn } from "./autoread";
import { Outline } from "./outline";
import { GestureHud, GesturePointer } from "./gestures";
import { KnowledgeSide } from "./entities";
import { hasKnowledge } from "./knowledge";
import { activeMatch, matches, matchesOn, openSearch, SearchBar, SearchResults, searchQuery } from "./search";
import type { PageInfo, PagePlace, PageRect, SelectedPart, SidebarTab } from "./types";

/** The space above and below the page: `py-4`. */
const PAGE_PADDING = 16;
/** The paper, while a page is being drawn. */

/** The pages a page has to fit beside. An empty place is as wide as its neighbor. */
const FULL_PAGE: PageRect = { x: 0, y: 0, width: 1, height: 1 };
/** The part of the pages that is shown: a column, or all but the white margins. */
const partBox = () => columnBox() ?? cropBox();
/** The same, as the page lies once it is rotated. */
const shownBox = () => toShown(partBox() ?? FULL_PAGE, rotation());
/** A page as large as the part of it that is shown: with its white margins cut off, it is smaller. */
const shownPage = (index: number): PageInfo => {
  // A row of the list may outlive its page for a moment, when the list gets shorter.
  const page = pages()[index] ?? { width: 1, height: 1 };
  const box = partBox();
  return box ? { width: page.width * box.width, height: page.height * box.height } : page;
};
const spreadPages = (index: number) => spreadPlaces(spreads()[spreadIndexOf(index + 1)] ?? [index])
  .map((place) => shownPage(place ?? index));
/** The size a page takes in the reader. */
const pageSize = (index: number) => pageDimensions(shownPage(index), spreadPages(index));
/** The whole page behind that, in points: its size, and where it lies from the top left corner of what is shown. */
function pageFrame(index: number) {
  const size = pageSize(index);
  const box = shownBox();
  const width = Math.round(size.width / box.width);
  const height = Math.round(size.height / box.height);
  return { width, height, left: -Math.round(box.x * width), top: -Math.round(box.y * height) };
}

const pixelRatio = () => windowState()?.scaleFactor ?? 1;

/** Draws a page before it is turned to. The native side keeps the latest pages. */
function preparePage(index: number) {
  const { width, height } = pageFrame(index);
  void Pdf.prepare(index, width, height, rotation(), pixelRatio(), drawnColors()).catch(() => undefined);
}

/** From a place on the shown page to the same place before the page was rotated, 0..1. */
export function toPage(x: number, y: number, angle: number) {
  return angle === 90 ? { x: y, y: 1 - x } : angle === 180 ? { x: 1 - x, y: 1 - y } : angle === 270 ? { x: 1 - y, y: x } : { x, y };
}

/** Where a part of a page is shown once the page is rotated, 0..1. */
export function toShown({ x, y, width, height }: PageRect, angle: number): PageRect {
  if (angle === 90)
    return { x: 1 - y - height, y: x, width: height, height: width };
  if (angle === 180)
    return { x: 1 - x - width, y: 1 - y - height, width, height };
  if (angle === 270)
    return { x: y, y: 1 - x - width, width: height, height: width };
  return { x, y, width, height };
}

function Mark(props: { rect: PageRect; color: string; testID: string; onMount?: (view: ViewRef) => void }) {
  const shown = () => toShown(props.rect, rotation());
  return (
    <View
      ref={(view) => props.onMount?.(view)} testID={props.testID} class="absolute"
      style={{
        left: `${shown().x * 100}%`, top: `${shown().y * 100}%`,
        width: `${shown().width * 100}%`, height: `${shown().height * 100}%`, backgroundColor: props.color,
        pointerEvents: "none",
      }}
    />
  );
}

/** The pages that are laid out, to tell where they are on the screen. */
const pageViews = new Map<number, ViewRef>();

readerRefs.reveal = (page, spot) => {
  const frame = pageFrame(page);
  const down = toShown({ ...spot, width: 0, height: 0 }, rotation()).y * frame.height;
  const view = readerSize().height;
  if (viewMode() === "single") {
    const top = down + frame.top + PAGE_PADDING;
    if (top < scrollOffset.y || top > scrollOffset.y + view * 0.8) {
      scrollOffset.y = Math.max(0, Math.min(scrollOffset.max, top - view * 0.2));
      readerRefs.single?.scrollTo({ x: 0, y: scrollOffset.y, animated: false });
    }
    return;
  }
  void Promise.all([pageViews.get(page)?.measure(), readerRefs.main?.measure()]).then(([shown, list]) => {
    const top = shown && list ? shown.pagePosition.y - list.pagePosition.y + down : -1;
    if (top < 0 || top > view * 0.8)
      readerRefs.main?.scrollToIndex({ index: spreadIndexOf(page + 1), viewOffset: Math.min(0, view * 0.2 - down - frame.top), animated: true });
  });
};

/** The highlight whose color and note are shown, by its id, or an empty text. */
export const activeHighlight = signal("");
/** The space between the screens of pages below each other: `gap-4`. */
const ROW_GAP = 16;
/** Stands for the start and the end of a page where a selection goes on beyond it. */
const PAGE_START = { x: -1, y: 0 };
const PAGE_END = { x: 2, y: 0 };
const MOST_SELECTED_PAGES = 40;

/** The pages of a screen as they lie beside each other, in points from the screen's top left corner. */
function rowOf(spread: number) {
  const places = spreadPlaces(spreads()[spread] ?? []);
  const sizes = places.map((place) => pageSize(place ?? (spreads()[spread] ?? [0])[0]));
  const height = Math.max(0, ...sizes.map((size) => size.height));
  let x = 0;
  const shown = places.map((place, position) => {
    const size = sizes[position];
    const page = { index: place, x, y: (height - size.height) / 2, ...size };
    x += size.width + SPREAD_GAP;
    return page;
  });
  return { width: Math.max(0, x - SPREAD_GAP), height, pages: shown };
}

/**
 * The place under the pointer, which may have left the page it started on: `position` is in points
 * from that page's top left corner. The screens are centered below each other.
 */
export function placeAt(start: number, position: { x: number; y: number }): PagePlace {
  let spread = spreadIndexOf(start + 1);
  let row = rowOf(spread);
  const own = row.pages.find((page) => page.index === start) ?? { x: 0, y: 0 };
  // The pointer is told from the corner of the whole page, which may lie outside of what is shown.
  const from = pageFrame(start);
  let x = own.x + position.x + from.left;
  let y = own.y + position.y + from.top;
  if (viewMode() !== "single") {
    while (y > row.height + ROW_GAP / 2 && spread + 1 < spreads().length) {
      const next = rowOf(spread + 1);
      y -= row.height + ROW_GAP;
      x += (next.width - row.width) / 2;
      row = next;
      ++spread;
    }
    while (y < -ROW_GAP / 2 && spread > 0) {
      const before = rowOf(spread - 1);
      y += before.height + ROW_GAP;
      x += (before.width - row.width) / 2;
      row = before;
      --spread;
    }
  }
  const candidates = row.pages.filter((page) => page.index !== null);
  const page = candidates.reduce((best, candidate) =>
    Math.abs(x - candidate.x - candidate.width / 2) < Math.abs(x - best.x - best.width / 2) ? candidate : best, candidates[0]);
  if (!page || page.index === null)
    return { page: start, x: 0, y: 0 };
  const share = (value: number, size: number) => Math.max(0, Math.min(1, value / Math.max(1, size)));
  const frame = pageFrame(page.index);
  return {
    page: page.index,
    ...toPage(share(x - page.x - frame.left, frame.width), share(y - page.y - frame.top, frame.height), rotation()),
  };
}

let selectionBusy = false;
let selectionNext: (() => Promise<void>) | undefined;

/** Selects while the pointer moves: only the latest place counts when it is faster than the answer. */
async function select(from: PagePlace, to: PagePlace, word: boolean) {
  const run = async () => {
    const version = documentVersion();
    const [first, last] = from.page <= to.page ? [from, to] : [to, from];
    const parts: SelectedPart[] = [];
    const texts: string[] = [];
    for (let page = first.page; page <= Math.min(last.page, first.page + MOST_SELECTED_PAGES - 1); ++page) {
      const start = page === first.page ? first : PAGE_START;
      const end = page === last.page ? last : PAGE_END;
      const answer = JSON.parse(await Pdf.select(page, start.x, start.y, end.x, end.y, word)) as SelectedPart & { text: string };
      if (answer.text !== "") {
        parts.push({ page, rects: answer.rects, from: answer.from, to: answer.to });
        texts.push(answer.text);
      }
    }
    if (version === documentVersion())
      selection.set(parts.length === 0 ? null : { text: texts.join("\n"), parts });
  };
  selectionNext = run;
  if (selectionBusy)
    return;
  selectionBusy = true;
  try {
    while (selectionNext) {
      const next: () => Promise<void> = selectionNext;
      selectionNext = undefined;
      await next();
    }
  } finally {
    selectionBusy = false;
  }
}

/** Selects all the text of the pages that are shown. */
export function selectShownPages() {
  const spread = currentSpread();
  if (spread.length > 0)
    void select({ page: spread[0], ...PAGE_START }, { page: spread.at(-1) ?? spread[0], ...PAGE_END }, false);
}

/** Marks the selected text. */
export function highlightSelection(color: HighlightColor = highlightColor()) {
  const selected = selection();
  if (!selected)
    return;
  const added = addHighlight(selected.parts, selected.text, color);
  selection.set(null);
  if (added && sidebarTab() !== "search" && notes().highlights.length === 1)
    toast({ id: "highlighted", title: t("已高亮"), description: t("点一下高亮可以改颜色、写批注或删除。"), timeout: 2500 });
}

const inside = (rect: PageRect, point: { x: number; y: number }) =>
  point.x >= rect.x && point.x <= rect.x + rect.width && point.y >= rect.y && point.y <= rect.y + rect.height;

export async function copySelection() {
  const text = selection()?.text;
  if (!text)
    return;
  await Clipboard.writeText(text);
  toast({ id: "copied", title: t("已复制"), kind: "success", timeout: 1500 });
}

/** What lies over a page: highlights, matches, the selection, and the pointer that selects text and follows links. */
function PageOverlay(props: { index: () => number; size: () => { width: number; height: number } }) {
  let start: { x: number; y: number } | null = null;
  let dragged = false;
  /** The note that the pointer takes along. */
  let taken = "";
  const pointed = signal<PointedLink | null>(null);
  /** The pointer is over a field of a form. */
  const onField = signal(false);
  const place = (position: { x: number; y: number }): PagePlace => {
    const share = (value: number, size: number) => Math.max(0, Math.min(1, value / Math.max(1, size)));
    return { page: props.index(), ...toPage(share(position.x, props.size().width), share(position.y, props.size().height), rotation()) };
  };
  /** The marks of what was found, and the one that is brought into view: it may be on this page already. */
  const matchViews = new Map<number, ViewRef>();
  /** Brings the active match into view. */
  const revealMatch = (index: number, rect: PageRect) => setTimeout(() => {
    const view = matchViews.get(index);
    if (!view || index !== activeMatch())
      return;
    if (viewMode() === "single") {
      showPart(props.index(), rect);
      view.reveal({ vertical: "nearest", horizontal: "nearest" });
    } else {
      readerRefs.reveal?.(props.index(), rect);
    }
  }, 30);
  effect(() => {
    const index = activeMatch();
    const found = untracked(() => matchesOn(props.index())).find((other) => other.index === index);
    if (found && matchViews.has(index))
      revealMatch(index, found.match.rects[0]);
  });
  /** The page as it lies, however it is turned on the screen. */
  const lying = () => rotation() % 180 === 0 ? props.size() : { width: props.size().height, height: props.size().width };
  const selected = () => selection()?.parts.find((part) => part.page === props.index())?.rects ?? [];
  /** What is seen of the page where its margins are cut off, in points. */
  const seen = () => {
    const box = shownBox();
    const { width, height } = props.size();
    return { left: box.x * width, top: box.y * height, width: box.width * width, height: box.height * height };
  };
  return (
    <View
      ref={(view) => {
        pageViews.set(props.index(), view);
      }}
      testID={`page-text-${props.index() + 1}`} class="absolute" focusable={false}
      style={{ left: 0, top: 0, width: props.size().width, height: props.size().height, cursor: capturing() || drawing() !== "off" ? "crosshair" : pointed() || onField() ? "pointer" : "text" }}
      onMouseEnter={() => void linksOf(props.index())}
      onMouseMove={({ position, pressedButton }) => {
        const point = place(position);
        const link = pressedButton === null && !capturing() && drawing() === "off" ? linkUnder(props.index(), point) : null;
        // The card stays where it opened while the pointer moves along its link.
        if (link !== (pointed()?.link ?? null))
          pointed.set(link && { link, point, at: position });
        linkBelow = link;
        linkPlace = point;
        const over = drawing() === "off" && !capturing() && fieldUnder(props.index(), point) !== undefined;
        if (over !== onField())
          onField.set(over);
      }}
      onMouseLeave={() => {
        onField.set(false);
        pointed.set(null);
        linkBelow = null;
        linkPlace = null;
      }}
      onTouchStart={(event) => {
        // A finger scrolls; only the mouse and the pen select.
        dragged = false;
        start = event.pointerType === "touch" ? null : { x: event.locationX, y: event.locationY };
        if (start && drawing() === "ink") {
          const { x, y } = place(start);
          drawTo(props.index(), x, y);
          return;
        }
        if (start && drawing() === "off" && !capturing() && fieldUnder(props.index(), place(start)))
          start = null;
        const under = start && drawing() === "off" && !capturing() ? drawnUnder(props.index(), place(start), lying()) : undefined;
        taken = under?.style === "note" ? under.id : "";
      }}
      onTouchMove={(event) => {
        if (!start)
          return;
        if (drawing() === "ink") {
          dragged = true;
          const { x, y } = place({ x: event.locationX, y: event.locationY });
          drawTo(props.index(), x, y);
          return;
        }
        if (drawing() === "note")
          return;
        if (capturing()) {
          dragged = true;
          captureFrame.set({ page: props.index(), rect: frameBetween(place(start), place({ x: event.locationX, y: event.locationY })) });
          return;
        }
        const position = { x: event.locationX, y: event.locationY };
        if (!dragged && Math.hypot(position.x - start.x, position.y - start.y) < 4)
          return;
        dragged = true;
        if (taken !== "") {
          const { x, y } = place(position);
          updateHighlight(taken, { rects: [{ x, y, width: 0, height: 0 }] });
          return;
        }
        activeHighlight.set("");
        // The pointer may be over another page by now.
        void select(place(start), placeAt(props.index(), position), false);
      }}
      onTouchEnd={() => {
        start = null;
        taken = "";
        if (drawing() === "ink")
          finishLine();
        else if (capturing())
          void finishCapture();
      }}
      onTouchCancel={() => {
        start = null;
        taken = "";
        finishLine();
      }}
      onPressDown={(event) => {
        if (capturing() || drawing() !== "off")
          return;
        finishField();
        if (fieldUnder(props.index(), place(event.position)))
          return;
        if (event.clickCount === 2) {
          const point = place(event.position);
          void (documentKind() === "book" ? openPicture(props.index(), point) : Promise.resolve(false)).then((opened) => {
            if (!opened)
              void select(point, point, true);
          });
        }
        else if (!dragged)
          selection.set(null);
      }}
      onPress={(event) => {
        if (dragged || capturing() || drawing() === "ink")
          return;
        const point = place(event.position);
        if (drawing() === "note") {
          putNote(props.index(), point.x, point.y);
          return;
        }
        const field = fieldUnder(props.index(), point);
        if (field) {
          pressField(props.index(), field);
          return;
        }
        if (event.clickCount !== 1)
          return;
        const highlight = drawnUnder(props.index(), point, lying())
          ?? highlightsOn(props.index()).find((item) => item.style !== "note" && item.style !== "ink" && item.rects.some((rect) => inside(rect, point)));
        activeHighlight.set(highlight?.id ?? "");
        if (!highlight) {
          void followLink(props.index(), point).then((followed) => {
            // In a presentation a press goes on.
            if (!followed && presenting())
              changePage(1);
          });
        }
      }}
    >
      <If when={captureFrame()?.page === props.index()}>
        <Mark rect={captureFrame()?.rect ?? { x: 0, y: 0, width: 0, height: 0 }} testID="capture-frame" color="#0a84ff40" />
      </If>
      {highlightsOn(props.index()).filter(({ style }) => style !== "note" && style !== "ink").flatMap((item) => item.rects.map((rect) => (
        <Mark
          rect={markedPart(rect, item.style)} testID={item.id === activeHighlight() ? "active-highlight" : "highlight"}
          color={item.style === "mark" ? HIGHLIGHT_PAINT[item.color].mark : HIGHLIGHT_PAINT[item.color].swatch}
        />
      )))}
      {matchesOn(props.index()).flatMap(({ match, index }) => match.rects.map((rect, part) => (
        <Mark
          rect={rect} testID={index === activeMatch() ? "active-match" : "match"}
          color={index === activeMatch() ? "#ff8a0099" : "#ffd60a59"}
          onMount={part === 0 ? (view) => {
            matchViews.set(index, view);
            if (index === activeMatch())
              revealMatch(index, rect);
          } : undefined}
        />
      )))}
      <If when={saidOn(props.index()).length > 0}>
        <View class="absolute" style={{ left: 0, top: 0, right: 0, bottom: 0, pointerEvents: "none" }}>
          {saidOn(props.index()).map((rect) => <Mark rect={rect} testID="said" color="#0ea5e940" />)}
        </View>
      </If>
      <If when={spotted()?.page === props.index()}>
        <View class="absolute" style={{ left: 0, top: 0, right: 0, bottom: 0, pointerEvents: "none" }}>
          {(spotted()?.rects ?? []).map((rect) => <Mark rect={rect} testID="spotted" color="#ff8a0059" />)}
        </View>
      </If>
      <If when={selected().length > 0}>
        <View class="absolute" style={{ left: 0, top: 0, right: 0, bottom: 0, pointerEvents: "none" }}>
          {selected().map((rect) => <Mark rect={rect} testID="selected-text" color="#3b82f659" />)}
        </View>
      </If>
      <Drawings index={props.index} size={props.size} />
      <FormFields index={props.index} place={(rect) => toShown(rect, rotation())} size={props.size} />
      <PageHints index={props.index} place={(rect) => toShown(rect, rotation())} />
      <LinkPreview
        pointed={pointed} index={props.index} shown={seen} pixelRatio={pixelRatio}
        colors={() => drawnColors()} paper={() => paperColor()}
      />
    </View>
  );
}

/** How the text is marked: over it, under it or through it. */
function Styles(props: { chosen: () => HighlightStyle; onPick: (style: HighlightStyle) => void }) {
  return (
    <View class="flex-row items-center gap-1">
      {HIGHLIGHT_STYLES.map((style) => (
        <View
          role="button" accessibilityLabel={t(STYLE_NAMES[style])} accessibilityState={{ selected: props.chosen() === style }}
          class={`items-center justify-center hover:bg-accent ${props.chosen() === style ? "bg-accent" : ""}`}
          style={{ width: 24, height: 24 }} onPress={() => props.onPick(style)}
        >
          <Text class="text-sm text-foreground" style={{
            textDecorationLine: style === "underline" ? "underline" : style === "strike" ? "line-through" : "none",
            backgroundColor: style === "mark" ? HIGHLIGHT_PAINT.yellow.mark : undefined, paddingHorizontal: 3,
          }}>A</Text>
        </View>
      ))}
    </View>
  );
}

function Swatches(props: { chosen?: () => HighlightColor | undefined; label: (name: string) => string; onPick: (color: HighlightColor) => void }) {
  return (
    <View class="flex-row items-center gap-1">
      {HIGHLIGHT_COLORS.map((color) => (
        <View
          role="button" accessibilityLabel={props.label(t(HIGHLIGHT_NAMES[color]))}
          accessibilityState={{ selected: props.chosen?.() === color }}
          class={`items-center justify-center rounded-full border ${props.chosen?.() === color ? "border-foreground" : "border-transparent"} hover:border-muted-foreground`}
          style={{ width: 24, height: 24 }} onPress={() => props.onPick(color)}
        >
          <View class="rounded-full" style={{ width: 16, height: 16, backgroundColor: HIGHLIGHT_PAINT[color].swatch }} />
        </View>
      ))}
    </View>
  );
}

/** What can be done with the selected text or the pressed highlight, below the page. */
function SelectionBar() {
  const highlight = () => notes().highlights.find((item) => item.id === activeHighlight());
  /** A highlight over several pages is one to the reader. */
  const changeAll = (changes: { color?: HighlightColor; style?: HighlightStyle }) => {
    const createdAt = highlight()?.createdAt;
    for (const item of notes().highlights.filter((other) => other.createdAt === createdAt))
      updateHighlight(item.id, changes);
  };
  /** The first part of a highlight over several pages has its text and its note. */
  const whole = () => notes().highlights.find((item) => item.createdAt === highlight()?.createdAt) ?? highlight();
  return (
    <If when={selection() !== null || highlight() !== undefined}>
      <View class="absolute items-center" style={{ left: 0, right: 0, bottom: 24, pointerEvents: "box-none" }}>
        <If when={highlight() !== undefined} else={
          <View testID="selection-bar" class="flex-row items-center gap-3 rounded-xl border border-border bg-popover px-3 py-2 shadow-lg">
            <Button class="self-center" label={t("复制")} icon="copy" variant="ghost" size="small" onPress={() => void copySelection()} />
            <Button class="self-center" label={t("查词")} icon="search" variant="ghost" size="small" onPress={openDictionary} />
            <IconButton class="self-center" icon="external-link" label={t("到网上查")} onPress={() => void Menu.popup(webMenu(selection()?.text ?? ""))} />
            <Styles chosen={highlightStyle} onPick={(style) => highlightStyle.set(style)} />
            <Swatches label={(name) => t("用{0}高亮", name)} onPick={highlightSelection} />
          </View>
        }>
          <View
            testID="highlight-editor" class="gap-3 rounded-xl border border-border bg-popover p-3 shadow-lg"
            style={{ width: Math.min(420, readerSize().width - 32) }}
          >
            <View class="flex-row items-center gap-2">
              <Swatches chosen={() => highlight()?.color} label={(name) => t("改为{0}", name)} onPick={(color) => changeAll({ color })} />
              <If when={highlight()?.text !== undefined && highlight()?.style !== "note" && highlight()?.style !== "ink"}>
                <Styles chosen={() => highlight()?.style as HighlightStyle} onPick={(style) => changeAll({ style })} />
              </If>
              <View class="flex-1" />
              <Button class="self-center"
                label={t("复制")} icon="copy" variant="ghost" size="small"
                onPress={() => {
                  void Clipboard.writeText(whole()?.text || whole()?.note || "");
                  toast({ id: "copied", title: t("已复制"), kind: "success", timeout: 1500 });
                }}
              />
              <Button class="self-center"
                label={t("删除")} icon="trash" variant="ghost" size="small" accessibilityLabel={highlight()?.style === "note" ? t("删除便签") : highlight()?.style === "ink" ? t("删除手写") : t("删除高亮")}
                onPress={() => {
                  removeHighlight(activeHighlight());
                  activeHighlight.set("");
                }}
              />
              <IconButton class="self-center" icon="x" label={t("关闭")} onPress={() => activeHighlight.set("")} />
            </View>
            <Input
              accessibilityLabel={t("批注")} placeholder={t("写点批注…")} value={whole()?.note ?? ""}
              onChange={({ value }) => {
                const target = whole();
                if (target)
                  updateHighlight(target.id, { note: value });
              }}
              onSubmit={() => activeHighlight.set("")}
            />
          </View>
        </If>
      </View>
    </If>
  );
}

/** The link the pointer is on, and where, for the menu that opens there. */
let linkBelow: PageLink | null = null;
let linkPlace: PagePlace | null = null;

/** The menu that a secondary click on the pages opens: the system's own. */
async function showPageMenu(at: { x: number; y: number }) {
  const place = linkPlace;
  const cited = place && linkBelow && linkBelow.page >= 0 && documentKind() === "pdf" ? await citedAt(place.page, place) : "";
  const target = linkBelow?.page ?? -1;
  const text = selection()?.text.replace(/\s+/g, " ").trim() ?? "";
  const short = text.length > 14 ? `${text.slice(0, 14)}…` : text;
  void Menu.popup([
    text !== "" && { label: t("复制"), shortcut: keyNow("mod+c") || undefined, onSelect: () => void copySelection() },
    text !== "" && { label: t("高亮"), onSelect: () => highlightSelection() },
    text !== "" && {
      label: t("在文档中搜索“{0}”", short),
      onSelect: () => {
        openSearch();
        searchQuery.set(text.slice(0, 80));
      },
    },
    text !== "" && { label: t("到网上查"), submenu: webMenu(text) },
    text !== "" && { type: "separator" as const },
    place !== null && { label: t("从这里开始朗读"), onSelect: () => void listenFrom(place.page, place) },
    target >= 0 && { label: t("在旁边打开第 {0} 页", target + 1), onSelect: () => showBeside(target + 1) },
    cited !== "" && { label: t("在 Google 学术中找这篇文献"), onSelect: () => findPaper(cited) },
    target < 0 && { label: t("在旁边对照本页"), onSelect: () => showBeside(currentPage()) },
    { label: bookmarkOn(currentPage() - 1) ? t("移除本页书签") : t("为本页添加书签"), onSelect: toggleCurrentBookmark },
    documentKind() !== "book" && { label: t("在页面上贴便签"), shortcut: keyNow("e") || undefined, onSelect: () => toggleDrawing("note") },
    documentKind() !== "book" && { label: t("在页面上手写"), shortcut: keyNow("w") || undefined, onSelect: () => toggleDrawing("ink") },
    place !== null && hasSource() && { label: t("打开这里的 LaTeX 源文件"), onSelect: () => void openSource(place) },
    { label: t("全选本页文字"), onSelect: selectShownPages },
    filledIn() && { label: t("另存为填好的 PDF…"), onSelect: () => void saveFilledCopy() },
    filledIn() && { label: t("清空填写的内容"), onSelect: () => void clearForm() },
    canGoBack() && { label: t("回到跳转前的页面"), onSelect: goBack },
  ], at);
}

function PdfPage(props: { item: () => PageInfo; index: () => number }) {
  const size = () => pageSize(props.index());
  const frame = () => pageFrame(props.index());
  /** What the image shows now, and what failed, by the page they belong to. */
  const wanted = () => `${documentVersion()}:${props.index()}:${rotation()}:${drawnColors()}`;
  const drawn = signal("");
  const failed = signal({ page: "", message: "" });
  return (
    <View
      accessibilityLabel={t("第 {0} 页", props.index() + 1)}
      style={{ width: size().width, height: size().height, backgroundColor: paperColor(), overflow: "hidden" }}
      class={pageIsGround() ? "" : "rounded-sm shadow-lg"}
    >
      <PageImage
        testID={`page-image-${props.index() + 1}`}
        page={props.index()} width={frame().width} height={frame().height} rotation={rotation()}
        pixelRatio={pixelRatio()} colors={drawnColors()} version={pageVersion()}
        // The page before stays while this one is drawn at another size, but not another page.
        style={{
          position: "absolute", left: frame().left, top: frame().top, width: frame().width, height: frame().height,
          opacity: drawn() === wanted() ? 1 : 0,
        }}
        onLoad={() => {
          drawn.set(wanted());
          if (viewMode() !== "single")
            return;
          const spread = spreadIndexOf(props.index() + 1);
          for (const neighbor of [...(spreads()[spread + 1] ?? []), ...(spreads()[spread - 1] ?? [])]) {
            if (pages()[neighbor])
              preparePage(neighbor);
          }
        }}
        onError={({ message }) => failed.set({ page: wanted(), message })}
      />
      <If when={drawn() !== wanted()}>
        <View class="size-full items-center justify-center gap-3" style={{ pointerEvents: "none" }}>
          <If when={failed().page === wanted()} else={<Progress indeterminate />}>
            <Text class="text-sm text-muted-foreground">{tn(errorText(failed().message))}</Text>
          </If>
        </View>
      </If>
      <View class="absolute" style={{ left: frame().left, top: frame().top, width: frame().width, height: frame().height }}>
        <PageOverlay index={props.index} size={frame} />
      </View>
    </View>
  );
}

/** A page, or two beside each other, scrolled sideways when they are wider than the reader. */
function SpreadFrame(props: { spread: () => number[] }) {
  const places = () => spreadPlaces(props.spread());
  const sizes = () => places().map((place) => pageSize(place ?? props.spread()[0]));
  const width = () => sizes().reduce((sum, size) => sum + size.width, SPREAD_GAP * (places().length - 1));
  const height = () => Math.max(...sizes().map((size) => size.height));
  const row = () => (
    <View class="flex-row items-center" style={{ gap: SPREAD_GAP, width: width() }}>
      {places().map((place, position) => place === null
        ? <View style={{ width: sizes()[position].width, height: 1 }} />
        : <PdfPage item={() => pages()[place]} index={() => place} />)}
    </View>
  );
  return (
    <If when={width() > readerSize().width} else={row()}>
      <Scroll
        horizontal testID={`page-scroll-${props.spread()[0] + 1}`}
        style={{ width: readerSize().width, height: height() }}
      >
        {row()}
      </Scroll>
    </If>
  );
}

/** Whether the sidebar is a strip below the page: beside it a narrow or a turned window has no room. */
const sidebarBelow = () => screenRotation() % 180 !== 0 || (windowState()?.contentBounds.size.width ?? 1200) < 820;

/** The box of a small page. In the strip below the page it is lower, so that all of it is seen, its number too. */
const smallPage = () => sidebarBelow() ? { width: 62, height: 80 } : { width: 108, height: 140 };

function Thumbnail(props: { item: () => PageInfo; index: () => number }) {
  const size = () => {
    const turned = rotation() % 180 !== 0;
    const width = turned ? props.item().height : props.item().width;
    const height = turned ? props.item().width : props.item().height;
    const scale = Math.min(smallPage().width / width, smallPage().height / height);
    return { width: Math.round(width * scale), height: Math.round(height * scale) };
  };
  return (
    <ListItem
      selected={currentSpread().includes(props.index())}
      onPress={() => goToPage(props.index() + 1)}
      accessibilityLabel={t("跳到第 {0} 页", props.index() + 1)}
      style={{ width: smallPage().width + 24, height: smallPage().height + (sidebarBelow() ? 30 : 36) }}
    >
      <View class={sidebarBelow() ? "items-center gap-1 p-1" : "items-center gap-2 p-1"}>
        <View class="items-center justify-center" style={smallPage()}>
          <PageImage
            page={props.index()} width={smallPage().width} height={smallPage().height} rotation={rotation()} pixelRatio={pixelRatio()}
            colors={drawnColors()} version={pageVersion()}
            style={{ width: size().width, height: size().height, backgroundColor: paperColor() }}
          />
        </View>
        <Caption>{props.index() + 1}</Caption>
      </View>
    </ListItem>
  );
}

function Thumbnails() {
  return (
    <List
      ref={(node) => readerRefs.thumbnails = node}
      horizontal={sidebarBelow()}
      each={pages()}
      // At the first page the list starts with its margin.
      initialScrollIndex={currentPage() > 1 ? currentPage() - 1 : undefined}
      style={{ flex: 1, minHeight: 0 }}
      estimatedItemSize={sidebarBelow() ? smallPage().width + 36 : smallPage().height + 48}
      keyExtractor={(_, index) => `${documentVersion()}:${index}`}
      contentClass={sidebarBelow() ? "gap-3 px-3 items-center" : "gap-3 p-3 items-center"}
    >
      {(item, index) => <Thumbnail item={item} index={index} />}
    </List>
  );
}

const hasNotes = () => notes().bookmarks.length > 0 || notes().highlights.length > 0;

function Sidebar() {
  const hasTabs = () => outline().length > 0 || matches().length > 0 || hasNotes() || hasKnowledge();
  const shown = (): SidebarTab => sidebarTab() === "outline" && outline().length > 0 ? "outline"
    : sidebarTab() === "notes" && hasNotes() ? "notes"
    : sidebarTab() === "knowledge" && hasKnowledge() ? "knowledge"
    : sidebarTab() === "search" && matches().length > 0 ? "search" : "pages";
  return (
    <View class="flex-1" style={{ minHeight: 0 }}>
      <If when={hasTabs()}>
        <View class="border-b border-border p-2">
          <Choices
            tabs small label={t("侧栏内容")} value={shown()} onChange={(value) => sidebarTab.set(value)}
            items={[
              { value: "pages" as SidebarTab, label: t("页面") },
              ...(outline().length > 0 ? [{ value: "outline" as const, label: t("目录") }] : []),
              ...(hasNotes() ? [{ value: "notes" as const, label: t("笔记") }] : []),
              ...(hasKnowledge() ? [{ value: "knowledge" as const, label: t("知识") }] : []),
              ...(matches().length > 0 ? [{ value: "search" as const, label: t("结果") }] : []),
            ]}
          />
        </View>
      </If>
      <If when={shown() === "outline"}><Outline /></If>
      <If when={shown() === "notes"}><NotesList /></If>
      <If when={shown() === "knowledge"}><KnowledgeSide /></If>
      <If when={shown() === "search"}><SearchResults /></If>
      <If when={shown() === "pages"}><Thumbnails /></If>
    </View>
  );
}

let pinched = 0;

/** Zooms in steps of 10 %: every step draws the pages anew. */
function zoomWithPinch(delta: number, phase: "start" | "move" | "end") {
  pinched = phase === "start" ? 0 : pinched + delta;
  if (Math.abs(pinched) >= 0.1) {
    changeZoom(Math.sign(pinched) * 0.1);
    pinched = 0;
  }
}

/** Turns the page when the wheel goes on past its end. A swipe turns one page, however long it rolls on. */
const wheel = { distance: 0, waiting: false, timer: undefined as ReturnType<typeof setTimeout> | undefined };
const WHEEL_DISTANCE = 60;
const WHEEL_PAUSE = 180;

function turnWithWheel(delta: number) {
  clearTimeout(wheel.timer);
  wheel.timer = setTimeout(() => {
    wheel.waiting = false;
    wheel.distance = 0;
  }, WHEEL_PAUSE);
  const atEnd = delta > 0 ? scrollOffset.y >= scrollOffset.max - 1 : scrollOffset.y <= 1;
  if (!atEnd) {
    // The page still scrolls: turning needs a new swipe.
    wheel.waiting = true;
    return;
  }
  if (wheel.waiting || viewMode() !== "single")
    return;
  wheel.distance = Math.sign(delta) === Math.sign(wheel.distance) ? wheel.distance + delta : delta;
  if (Math.abs(wheel.distance) >= WHEEL_DISTANCE) {
    wheel.waiting = true;
    turnOn(delta > 0 ? 1 : -1);
  }
}

function SinglePage() {
  effect(() => {
    if (readsColumns() && pages().length > 0)
      void findColumns(currentPage() - 1);
  });
  // The scroll view tells its range only once it moved.
  effect(() => {
    const spread = currentSpread();
    const height = Math.max(0, ...spread.map((index) => pageSize(index).height));
    scrollOffset.max = Math.max(0, height + 2 * PAGE_PADDING - readerSize().height);
  });
  const centerPage = () => presenting() || columnBox() === null && (fitMode() === "page" || (fitMode() === "auto" && showSidebar() && besideSpace() === 0));
  return (
    <Scroll
      ref={(node) => readerRefs.single = node}
      testID="single-page-viewport"
      style={{ flex: 1, minHeight: 0 }}
      contentClass={`grow items-center ${centerPage() ? "justify-center" : "justify-start"} py-4`}
      smoothWheel
      onScroll={({ offset, contentSize, size }) => {
        scrollOffset.y = offset.y;
        scrollOffset.max = Math.max(0, contentSize.height - size.height);
        keepPosition();
      }}
    >
      <View style={{ transform: [{ translateX: pageShift }] }}>
        <SpreadFrame spread={currentSpread} />
      </View>
    </Scroll>
  );
}

function PageList() {
  scrollOffset.max = Number.MAX_SAFE_INTEGER;
  return (
    <List
      ref={(node) => readerRefs.main = node}
      each={spreads()}
      initialScrollIndex={Math.max(0, spreadIndexOf(currentPage()))}
      style={{ flex: 1, minHeight: 0 }}
      estimatedItemSize={720}
      keyExtractor={(spread) => `${documentVersion()}:${spread.join("-")}`}
      contentClass="gap-4 py-4 items-center"
      smoothWheel
      onScroll={({ offset, contentSize, size }) => {
        scrollOffset.y = offset.y;
        scrollOffset.max = Math.max(0, contentSize.height - size.height);
      }}
      maintainVisibleContentPosition={{ autoscrollToBottomThreshold: 0.1 }}
      // The page that fills most of the window is the current one, not one whose last line is still seen.
      viewabilityConfig={{ viewAreaCoverageThreshold: Math.min(0.4, 0.55 * pageSize(currentPage() - 1).height / Math.max(1, readerSize().height)) }}
      onViewableItemsChange={({ viewableItems }) => {
        const spread = spreads()[viewableItems[0]?.index ?? -1];
        if (spread && !spread.includes(currentPage() - 1))
          queueMicrotask(() => currentPage.set(spread[0] + 1));
      }}
    >
      {(spread) => <SpreadFrame spread={spread} />}
    </List>
  );
}

/** An arrow at a side of the page that shows under the pointer: the page can be turned with the mouse alone. */
function TurnButton(props: { direction: 1 | -1 }) {
  const near = signal(false);
  const last = () => props.direction > 0 ? spreadIndexOf(currentPage()) >= spreads().length - 1 : spreadIndexOf(currentPage()) <= 0;
  const left = () => (props.direction < 0) !== rightToLeft();
  return (
    <If when={viewMode() === "single" && !presenting() && !last() && readerSize().width > 560}>
      <View
        testID={props.direction > 0 ? "turn-next" : "turn-previous"} class="absolute items-center justify-center" focusable={false}
        style={{ [left() ? "left" : "right"]: 0, top: "50%", marginTop: -60, width: 52, height: 120, opacity: near() ? 1 : 0, transitionProperty: "opacity", transitionDuration: 160 }}
        onMouseMove={() => near.set(true)} onMouseLeave={() => near.set(false)} onPressDown={() => undefined} onPress={() => changePage(props.direction)}
      >
        <View class="items-center justify-center rounded-full bg-foreground/10 active:bg-foreground/20" style={{ width: 36, height: 36 }}>
          <Icon name={left() ? "chevron-left" : "chevron-right"} size={20} class="text-foreground" />
        </View>
      </View>
    </If>
  );
}

export function Reader() {
  const bottomThumbnails = sidebarBelow;
  return (
    <ResizablePanelGroup layout={bottomThumbnails() ? "vertical" : "horizontal"} onResize={({ sizes }) => {
      // Only the width beside the document is kept. Below it the sidebar has a height.
      if (sizes.length > 1 && showSidebar() && !presenting() && !bottomThumbnails())
        queueMicrotask(() => sidebarSize.set(sizes[0]));
    }}>
      {/* The sidebar leads, as in the readers people know; below a narrow or turned window it follows. */}
      <If when={showSidebar() && !presenting() && !bottomThumbnails()}>
        <ResizablePanel size={sidebarSize()} minSize={140} maxSize={300}>
          <Sidebar />
        </ResizablePanel>
      </If>
      <ResizablePanel minSize={320}>
        <View
          class={`flex-1 ${pageIsGround() ? "bg-background" : "bg-muted"}`} style={{ minHeight: 0, minWidth: 0 }}
          onLayout={({ bounds }) => queueMicrotask(() => readerSize.set({ width: bounds.size.width, height: bounds.size.height }))}
          onWheel={({ delta, deltaMode, modifiers }) => {
            const distance = delta.y * (deltaMode === "lines" ? 40 : 1);
            if (modifiers.control || modifiers.platform)
              changeZoom(-Math.sign(distance) * 0.1);
            else if (Math.abs(delta.y) > Math.abs(delta.x))
              turnWithWheel(distance);
          }}
          onPinch={({ delta, phase }) => zoomWithPinch(delta, phase)}
          onMouseMove={({ position }) => pointRuler(position.y)}
          onContextMenu={({ pagePosition }) => void showPageMenu(pagePosition)}
        >
          <If when={viewMode() === "single"} else={<PageList />}><SinglePage /></If>
          <TurnButton direction={-1} />
          <TurnButton direction={1} />
          <If when={rulerOn()}><ReadingRuler /></If>
          <GesturePointer />
          <GestureHud />
          <SelectionBar />
          <SearchBar />
          <If when={marking() !== "off"}><MarkPrompt /></If>
          <If when={capturing()}><CapturePrompt /></If>
          <If when={drawing() !== "off"}><DrawBar /></If>
        </View>
      </ResizablePanel>
      <If when={besidePage() > 0 && !presenting()}>
        <ResizablePanel size={bottomThumbnails() ? Math.round(readerSize().height / 2) : besideWidth(showSidebar() ? sidebarSize() : 0)} minSize={240}>
          <Beside stacked={bottomThumbnails} />
        </ResizablePanel>
      </If>
      <If when={showSidebar() && !presenting() && bottomThumbnails()}>
        <ResizablePanel size={180} minSize={168} maxSize={260}>
          <Sidebar />
        </ResizablePanel>
      </If>
    </ResizablePanelGroup>
  );
}
