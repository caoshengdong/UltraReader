import { t, tn } from "./i18n";
import { Sideways } from "./parts";
import { Clipboard, effect, List, Scroll, signal, Text, View } from "nsh";
import type { ViewRef } from "nsh";
import { Menu, windowState } from "nsh/desktop";
import {
  Button, Caption, IconButton, Input, ListItem, Progress, ResizablePanel, ResizablePanelGroup, Tab, Tabs, toast,
} from "nsh-omarchy";
import { PageImage, Pdf } from "ultra-reader-native";
import {
  canGoBack, changePage, changeZoom, cropBox, currentPage, currentSpread, documentTitle, documentVersion, errorText, fitMode,
  goBack, goToPage, jumpToPage, keepPosition, linkRequest, outline, pageColors, pageDimensions, pages, pageShift,
  readerRefs, readerSize, rotation, screenRotation, scrollOffset, selection, showSidebar, sidebarSize, sidebarTab,
  SPREAD_GAP, spreadIndexOf, spreadPlaces, spreads, toggleCurrentBookmark, viewMode,
} from "./store";
import {
  addHighlight, bookmarkOn, HIGHLIGHT_COLORS, HIGHLIGHT_NAMES, HIGHLIGHT_PAINT, highlightColor, highlightsOn, notes,
  notesAsMarkdown, removeHighlight, toggleBookmark, updateHighlight,
} from "./notes";
import type { HighlightColor } from "./notes";
import { GestureHud, GesturePointer } from "./gestures";
import { activeMatch, matches, matchesOn, openSearch, SearchBar, SearchResults, searchQuery } from "./search";
import type { PageColors, PageInfo, PagePlace, PageRect, SelectedPart, SidebarTab } from "./types";

/** The space above and below the page: `py-4`. */
const PAGE_PADDING = 16;
const COLOR_NUMBERS: Record<PageColors, number> = { original: 0, sepia: 1, dark: 2 };
/** The paper, while a page is being drawn. */
const PAPER: Record<PageColors, string> = { original: "#ffffff", sepia: "#f6ecd9", dark: "#18191e" };

/** The pages a page has to fit beside. An empty place is as wide as its neighbor. */
const FULL_PAGE: PageRect = { x: 0, y: 0, width: 1, height: 1 };
/** The part of every page that is shown, as the page lies once it is rotated. */
const shownBox = () => toShown(cropBox() ?? FULL_PAGE, rotation());
/** A page as large as the part of it that is shown: with its white margins cut off, it is smaller. */
const shownPage = (index: number): PageInfo => {
  const page = pages()[index];
  const box = cropBox();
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
  void Pdf.prepare(index, width, height, rotation(), pixelRatio(), COLOR_NUMBERS[pageColors()]).catch(() => undefined);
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

/** Brings the active match into view, in the page and in the list of all pages. */
function revealMatch(view: ViewRef, page: number, rect: PageRect) {
  if (viewMode() === "single") {
    view.reveal({ vertical: "nearest", horizontal: "nearest" });
    return;
  }
  const frame = pageFrame(page);
  const top = toShown(rect, rotation()).y * frame.height + frame.top;
  if (top > readerSize().height * 0.7)
    readerRefs.main?.scrollToIndex({ index: spreadIndexOf(page + 1), viewOffset: -(top - readerSize().height * 0.3), animated: true });
}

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

async function followLink(page: number, point: { x: number; y: number }) {
  const link = JSON.parse(await Pdf.link(page, point.x, point.y)) as { page: number; address: string } | null;
  if (!link)
    return;
  if (link.page >= 0)
    jumpToPage(link.page + 1);
  else if (/^(https?|mailto):/i.test(link.address))
    linkRequest.set(link.address);
}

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
  const place = (position: { x: number; y: number }): PagePlace => {
    const share = (value: number, size: number) => Math.max(0, Math.min(1, value / Math.max(1, size)));
    return { page: props.index(), ...toPage(share(position.x, props.size().width), share(position.y, props.size().height), rotation()) };
  };
  const selected = () => selection()?.parts.find((part) => part.page === props.index())?.rects ?? [];
  return (
    <View
      testID={`page-text-${props.index() + 1}`} class="absolute" focusable={false}
      style={{ left: 0, top: 0, width: props.size().width, height: props.size().height, cursor: "text" }}
      onTouchStart={(event) => {
        // A finger scrolls; only the mouse and the pen select.
        dragged = false;
        start = event.pointerType === "touch" ? null : { x: event.locationX, y: event.locationY };
      }}
      onTouchMove={(event) => {
        if (!start)
          return;
        const position = { x: event.locationX, y: event.locationY };
        if (!dragged && Math.hypot(position.x - start.x, position.y - start.y) < 4)
          return;
        dragged = true;
        activeHighlight.set("");
        // The pointer may be over another page by now.
        void select(place(start), placeAt(props.index(), position), false);
      }}
      onTouchEnd={() => { start = null; }}
      onTouchCancel={() => { start = null; }}
      onPressDown={(event) => {
        if (event.clickCount === 2)
          void select(place(event.position), place(event.position), true);
        else if (!dragged)
          selection.set(null);
      }}
      onPress={(event) => {
        if (dragged || event.clickCount !== 1)
          return;
        const point = place(event.position);
        const highlight = highlightsOn(props.index()).find((item) => item.rects.some((rect) => inside(rect, point)));
        activeHighlight.set(highlight?.id ?? "");
        if (!highlight)
          void followLink(props.index(), point);
      }}
    >
      {highlightsOn(props.index()).flatMap((item) => item.rects.map((rect) => (
        <Mark
          rect={rect} testID={item.id === activeHighlight() ? "active-highlight" : "highlight"}
          color={HIGHLIGHT_PAINT[item.color].mark}
        />
      )))}
      {matchesOn(props.index()).flatMap(({ match, index }) => match.rects.map((rect, part) => (
        <Mark
          rect={rect} testID={index === activeMatch() ? "active-match" : "match"}
          color={index === activeMatch() ? "#ff8a0099" : "#ffd60a59"}
          onMount={index === activeMatch() && part === 0 ? (view) => {
            setTimeout(() => revealMatch(view, props.index(), rect), 30);
          } : undefined}
        />
      )))}
      <If when={selected().length > 0}>
        <View class="absolute" style={{ left: 0, top: 0, right: 0, bottom: 0, pointerEvents: "none" }}>
          {selected().map((rect) => <Mark rect={rect} testID="selected-text" color="#3b82f659" />)}
        </View>
      </If>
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
  /** The first part of a highlight over several pages has its text and its note. */
  const whole = () => notes().highlights.find((item) => item.createdAt === highlight()?.createdAt) ?? highlight();
  return (
    <If when={selection() !== null || highlight() !== undefined}>
      <View class="absolute items-center" style={{ left: 0, right: 0, bottom: 24, pointerEvents: "box-none" }}>
        <If when={highlight() !== undefined} else={
          <View testID="selection-bar" class="flex-row items-center gap-3 border border-border bg-background px-3 py-2 shadow-lg">
            <Button label={t("复制")} icon="copy" variant="ghost" size="small" onPress={() => void copySelection()} />
            <Swatches label={(name) => t("用{0}高亮", name)} onPick={highlightSelection} />
          </View>
        }>
          <View
            testID="highlight-editor" class="gap-3 border border-border bg-background p-3 shadow-lg"
            style={{ width: Math.min(420, readerSize().width - 32) }}
          >
            <View class="flex-row items-center gap-2">
              <Swatches
                chosen={() => highlight()?.color} label={(name) => t("改为{0}", name)}
                onPick={(color) => {
                  const createdAt = highlight()?.createdAt;
                  for (const item of notes().highlights.filter((other) => other.createdAt === createdAt))
                    updateHighlight(item.id, { color });
                }}
              />
              <View class="flex-1" />
              <Button
                label={t("复制")} icon="copy" variant="ghost" size="small"
                onPress={() => {
                  void Clipboard.writeText(whole()?.text ?? "");
                  toast({ id: "copied", title: t("已复制"), kind: "success", timeout: 1500 });
                }}
              />
              <Button
                label={t("删除")} icon="trash" variant="ghost" size="small" accessibilityLabel={t("删除高亮")}
                onPress={() => {
                  removeHighlight(activeHighlight());
                  activeHighlight.set("");
                }}
              />
              <IconButton icon="x" label={t("关闭")} onPress={() => activeHighlight.set("")} />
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

/** The menu that a secondary click on the pages opens: the system's own. */
function showPageMenu(at: { x: number; y: number }) {
  const text = selection()?.text.replace(/\s+/g, " ").trim() ?? "";
  const short = text.length > 14 ? `${text.slice(0, 14)}…` : text;
  void Menu.popup([
    text !== "" && { label: t("复制"), shortcut: "mod+c", onSelect: () => void copySelection() },
    text !== "" && { label: t("高亮"), onSelect: () => highlightSelection() },
    text !== "" && {
      label: t("在文档中搜索“{0}”", short),
      onSelect: () => {
        openSearch();
        searchQuery.set(text.slice(0, 80));
      },
    },
    text !== "" && { type: "separator" as const },
    { label: bookmarkOn(currentPage() - 1) ? t("移除本页书签") : t("为本页添加书签"), onSelect: toggleCurrentBookmark },
    { label: t("全选本页文字"), onSelect: selectShownPages },
    canGoBack() && { label: t("回到跳转前的页面"), onSelect: goBack },
  ], at);
}

function PdfPage(props: { item: () => PageInfo; index: () => number }) {
  const size = () => pageSize(props.index());
  const frame = () => pageFrame(props.index());
  /** What the image shows now, and what failed, by the page they belong to. */
  const wanted = () => `${documentVersion()}:${props.index()}:${rotation()}:${pageColors()}`;
  const drawn = signal("");
  const failed = signal({ page: "", message: "" });
  return (
    <View
      accessibilityLabel={t("第 {0} 页", props.index() + 1)}
      style={{ width: size().width, height: size().height, backgroundColor: PAPER[pageColors()], overflow: "hidden" }}
      class="shadow-md"
    >
      <PageImage
        testID={`page-image-${props.index() + 1}`}
        page={props.index()} width={frame().width} height={frame().height} rotation={rotation()}
        pixelRatio={pixelRatio()} colors={COLOR_NUMBERS[pageColors()]} version={documentVersion()}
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

function Thumbnail(props: { item: () => PageInfo; index: () => number }) {
  const size = () => {
    const turned = rotation() % 180 !== 0;
    const width = turned ? props.item().height : props.item().width;
    const height = turned ? props.item().width : props.item().height;
    const scale = Math.min(108 / width, 140 / height);
    return { width: Math.round(width * scale), height: Math.round(height * scale) };
  };
  return (
    <ListItem
      selected={currentSpread().includes(props.index())}
      onPress={() => goToPage(props.index() + 1)}
      accessibilityLabel={t("跳到第 {0} 页", props.index() + 1)}
      style={{ width: 132, height: 176 }}
    >
      <View class="items-center gap-2 p-1">
        <View class="h-[140px] w-[108px] items-center justify-center">
          <PageImage
            page={props.index()} width={108} height={140} rotation={rotation()} pixelRatio={pixelRatio()}
            colors={COLOR_NUMBERS[pageColors()]} version={documentVersion()}
            style={{ width: size().width, height: size().height, backgroundColor: PAPER[pageColors()] }}
          />
        </View>
        <Caption>{props.index() + 1}</Caption>
      </View>
    </ListItem>
  );
}

function Thumbnails() {
  const bottom = () => screenRotation() % 180 !== 0 || (windowState()?.contentBounds.size.width ?? 1200) < 820;
  return (
    <List
      ref={(node) => readerRefs.thumbnails = node}
      horizontal={bottom()}
      each={pages()}
      initialScrollIndex={Math.max(0, currentPage() - 1)}
      style={{ flex: 1, minHeight: 0 }}
      estimatedItemSize={188}
      keyExtractor={(_, index) => `${documentVersion()}:${index}`}
      contentClass="gap-3 p-3 items-center"
    >
      {(item, index) => <Thumbnail item={item} index={index} />}
    </List>
  );
}

function Outline() {
  /** The last heading at or before the current page. */
  const here = () => outline().reduce((last, item, index) =>
    item.page >= 0 && item.page < currentPage() && item.page >= (outline()[last]?.page ?? -1) ? index : last, -1);
  return (
    <List
      each={outline()} style={{ flex: 1, minHeight: 0 }} estimatedItemSize={30} contentClass="p-2"
      keyExtractor={(_, index) => `${documentVersion()}:${index}`}
    >
      {(item, index) => (
        <ListItem
          selected={here() === index()} disabled={item().page < 0}
          accessibilityLabel={t("目录：{0}", item().title)} onPress={() => jumpToPage(item().page + 1)}
        >
          <Text
            class="flex-1 text-xs text-foreground"
            style={{ numberOfLines: 1, paddingLeft: Math.min(item().depth, 6) * 12 }}
          >
            {item().title || t("（无标题）")}
          </Text>
          <Caption>{item().page >= 0 ? `${item().page + 1}` : ""}</Caption>
        </ListItem>
      )}
    </List>
  );
}

/** The reader's bookmarks and highlights. */
function Notes() {
  const rows = () => [
    ...notes().bookmarks.map((bookmark) => ({ bookmark, highlight: undefined })),
    ...notes().highlights.filter((item) => item.text !== "").map((highlight) => ({ bookmark: undefined, highlight })),
  ];
  return (
    <View class="flex-1" style={{ minHeight: 0 }}>
      <List
        each={rows()} style={{ flex: 1, minHeight: 0 }} estimatedItemSize={44} contentClass="p-2 gap-1"
        keyExtractor={(row) => row.bookmark ? `bookmark:${row.bookmark.page}` : `highlight:${row.highlight?.id}`}
      >
        {(row) => (
          <If when={row().bookmark} else={
            <ListItem
              accessibilityLabel={t("高亮：{0}", row().highlight?.text ?? "")}
              selected={row().highlight?.id === activeHighlight()}
              onPress={() => {
                jumpToPage((row().highlight?.page ?? 0) + 1);
                activeHighlight.set(row().highlight?.id ?? "");
              }}
            >
              <View class="self-stretch rounded-full" style={{ width: 3, backgroundColor: HIGHLIGHT_PAINT[row().highlight?.color ?? "yellow"].swatch }} />
              <View class="flex-1 gap-1" style={{ minWidth: 0 }}>
                <Text class="text-xs text-foreground" style={{ numberOfLines: 2 }}>{row().highlight?.text.replace(/\s+/g, " ") ?? ""}</Text>
                <If when={(row().highlight?.note ?? "") !== ""}>
                  <Text class="text-xs text-muted-foreground" style={{ numberOfLines: 2 }}>{row().highlight?.note ?? ""}</Text>
                </If>
              </View>
              <Caption>{`${(row().highlight?.page ?? 0) + 1}`}</Caption>
            </ListItem>
          }>
            <ListItem
              accessibilityLabel={t("书签：{0}", row().bookmark?.title ?? "")}
              selected={currentSpread().includes(row().bookmark?.page ?? -1)}
              onPress={() => jumpToPage((row().bookmark?.page ?? 0) + 1)}
            >
              <Text class="flex-1 text-xs text-foreground" style={{ numberOfLines: 1 }}>{`★ ${row().bookmark?.title ?? ""}`}</Text>
              <Caption>{`${(row().bookmark?.page ?? 0) + 1}`}</Caption>
              <IconButton
                icon="x" label={t("移除第 {0} 页的书签", (row().bookmark?.page ?? 0) + 1)}
                onPress={() => toggleBookmark(row().bookmark?.page ?? -1, "")}
              />
            </ListItem>
          </If>
        )}
      </List>
      <View class="border-t border-border p-2">
        <Button
          label={t("复制全部笔记")} icon="copy" variant="ghost" size="small"
          onPress={() => {
            void Clipboard.writeText(notesAsMarkdown(documentTitle()));
            toast({ id: "copied", title: t("笔记已复制"), description: t("Markdown 格式，可以粘贴到别处。"), kind: "success", timeout: 2000 });
          }}
        />
      </View>
    </View>
  );
}

const hasNotes = () => notes().bookmarks.length > 0 || notes().highlights.length > 0;

function Sidebar() {
  const hasTabs = () => outline().length > 0 || matches().length > 0 || hasNotes();
  const shown = (): SidebarTab => sidebarTab() === "outline" && outline().length > 0 ? "outline"
    : sidebarTab() === "notes" && hasNotes() ? "notes"
    : sidebarTab() === "search" && matches().length > 0 ? "search" : "pages";
  return (
    <View class="flex-1" style={{ minHeight: 0 }}>
      <If when={hasTabs()}>
        <View class="border-b border-border p-2">
          <Sideways>
          <Tabs
            variant="segmented" size="small" accessibilityLabel={t("侧栏内容")} value={shown()}
            onChange={({ value }) => sidebarTab.set(value as SidebarTab)}
          >
            <Tab value="pages" label={t("页面")} />
            {outline().length > 0 ? <Tab value="outline" label={t("目录")} /> : null}
            {hasNotes() ? <Tab value="notes" label={t("笔记")} /> : null}
            {matches().length > 0 ? <Tab value="search" label={t("结果")} /> : null}
          </Tabs>
          </Sideways>
        </View>
      </If>
      <If when={shown() === "outline"}><Outline /></If>
      <If when={shown() === "notes"}><Notes /></If>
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
    changePage(Math.sign(delta));
  }
}

function DocumentPages() {
  if (viewMode() === "single") {
    // The scroll view tells its range only once it moved.
    effect(() => {
      const spread = currentSpread();
      const height = Math.max(0, ...spread.map((index) => pageSize(index).height));
      scrollOffset.max = Math.max(0, height + 2 * PAGE_PADDING - readerSize().height);
    });
    const centerPage = () => fitMode() === "page" || (fitMode() === "auto" && showSidebar());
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

export function Reader() {
  const bottomThumbnails = () => screenRotation() % 180 !== 0 || (windowState()?.contentBounds.size.width ?? 1200) < 820;
  return (
    <ResizablePanelGroup layout={bottomThumbnails() ? "vertical" : "horizontal"} onResize={({ sizes }) => {
      // Only the width beside the document is kept. Below it the sidebar has a height.
      if (sizes.length > 1 && !bottomThumbnails())
        queueMicrotask(() => sidebarSize.set(sizes[0]));
    }}>
      {/* The sidebar leads, as in the readers people know; below a narrow or turned window it follows. */}
      <If when={showSidebar() && !bottomThumbnails()}>
        <ResizablePanel size={sidebarSize()} minSize={140} maxSize={300}>
          <Sidebar />
        </ResizablePanel>
      </If>
      <ResizablePanel minSize={320}>
        <View
          class="flex-1 bg-muted" style={{ minHeight: 0 }}
          onLayout={({ bounds }) => queueMicrotask(() => readerSize.set({ width: bounds.size.width, height: bounds.size.height }))}
          onWheel={({ delta, deltaMode, modifiers }) => {
            const distance = delta.y * (deltaMode === "lines" ? 40 : 1);
            if (modifiers.control || modifiers.platform)
              changeZoom(-Math.sign(distance) * 0.1);
            else if (Math.abs(delta.y) > Math.abs(delta.x))
              turnWithWheel(distance);
          }}
          onPinch={({ delta, phase }) => zoomWithPinch(delta, phase)}
          onContextMenu={({ pagePosition }) => showPageMenu(pagePosition)}
        >
          <DocumentPages />
          <GesturePointer />
          <GestureHud />
          <SelectionBar />
          <SearchBar />
        </View>
      </ResizablePanel>
      <If when={showSidebar() && bottomThumbnails()}>
        <ResizablePanel size={180} minSize={120} maxSize={260}>
          <Sidebar />
        </ResizablePanel>
      </If>
    </ResizablePanelGroup>
  );
}
