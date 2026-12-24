import { Clipboard, effect, Image, List, resource, Scroll, Text, View } from "nsh";
import type { ViewRef } from "nsh";
import { windowState } from "nsh/desktop";
import { Caption, ListItem, Progress, ResizablePanel, ResizablePanelGroup, Tab, Tabs, toast } from "nsh-omarchy";
import { Pdf } from "ultra-pdf-reader-native";
import {
  changePage, changeZoom, currentPage, currentSpread, documentVersion, errorText, fitMode, goToPage, jumpToPage,
  keepPosition, linkRequest, outline, pageColors, pageDimensions, pages, pageShift, readerRefs, readerSize, rotation,
  screenRotation, scrollOffset, selection, showSidebar, sidebarSize, sidebarTab, SPREAD_GAP, spreadIndexOf,
  spreadPlaces, spreads, viewMode,
} from "./store";
import { GestureHud, GesturePointer } from "./gestures";
import { activeMatch, matches, matchesOn, SearchBar, SearchResults } from "./search";
import type { PageColors, PageInfo, PageRect, SidebarTab, TextSelection } from "./types";

/** The latest renders, so that turning to a neighboring page or back shows it at once. */
const renders = new Map<string, Promise<string>>();
const RENDER_CACHE_SIZE = 8;
/** The space above and below the page: `py-4`. */
const PAGE_PADDING = 16;
const COLOR_NUMBERS: Record<PageColors, number> = { original: 0, sepia: 1, dark: 2 };
/** The paper, while a page is being drawn. */
const PAPER: Record<PageColors, string> = { original: "#ffffff", sepia: "#f6ecd9", dark: "#18191e" };

/** The pages a page has to fit beside. An empty place is as wide as its neighbor. */
const spreadPages = (index: number) => spreadPlaces(spreads()[spreadIndexOf(index + 1)] ?? [index])
  .map((place) => pages()[place ?? index]);
const pageSize = (index: number) => pageDimensions(pages()[index], spreadPages(index));

function renderPage(index: number) {
  const { width, height } = pageSize(index);
  const ratio = windowState()?.scaleFactor ?? 1;
  const key = `${documentVersion()}:${index}:${width}:${height}:${rotation()}:${ratio}:${pageColors()}`;
  const angle = rotation();
  const colors = COLOR_NUMBERS[pageColors()];
  return {
    key,
    load() {
      const image = renders.get(key) ?? Pdf.render(index, width, height, angle, ratio, colors);
      renders.delete(key);
      renders.set(key, image);
      image.catch(() => renders.delete(key));
      for (const old of renders.keys()) {
        if (renders.size <= RENDER_CACHE_SIZE)
          break;
        renders.delete(old);
      }
      return image;
    },
  };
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
  const top = toShown(rect, rotation()).y * pageSize(page).height;
  if (top > readerSize().height * 0.7)
    readerRefs.main?.scrollToIndex({ index: spreadIndexOf(page + 1), viewOffset: -(top - readerSize().height * 0.3), animated: true });
}

let selectionBusy = false;
let selectionNext: (() => Promise<void>) | undefined;

/** Selects while the pointer moves: only the latest place counts when it is faster than the answer. */
async function select(page: number, from: { x: number; y: number }, to: { x: number; y: number }, word: boolean) {
  const run = async () => {
    const version = documentVersion();
    const answer = JSON.parse(await Pdf.select(page, from.x, from.y, to.x, to.y, word)) as Omit<TextSelection, "page">;
    if (version === documentVersion())
      selection.set(answer.text === "" ? null : { page, ...answer });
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
  toast({ id: "copied", title: "已复制", kind: "success", timeout: 1500 });
}

/** What lies over a page: matches, the selection, and the pointer that selects text and follows links. */
function PageOverlay(props: { index: () => number; size: () => { width: number; height: number } }) {
  let start: { x: number; y: number } | null = null;
  let dragged = false;
  const place = (position: { x: number; y: number }) => {
    const share = (value: number, size: number) => Math.max(0, Math.min(1, value / Math.max(1, size)));
    return toPage(share(position.x, props.size().width), share(position.y, props.size().height), rotation());
  };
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
        void select(props.index(), place(start), place(position), false);
      }}
      onTouchEnd={() => { start = null; }}
      onTouchCancel={() => { start = null; }}
      onPressDown={(event) => {
        if (event.clickCount === 2)
          void select(props.index(), place(event.position), place(event.position), true);
        else if (!dragged)
          selection.set(null);
      }}
      onPress={(event) => {
        if (!dragged && event.clickCount === 1)
          void followLink(props.index(), place(event.position));
      }}
    >
      {matchesOn(props.index()).flatMap(({ match, index }) => match.rects.map((rect, part) => (
        <Mark
          rect={rect} testID={index === activeMatch() ? "active-match" : "match"}
          color={index === activeMatch() ? "#ff8a0099" : "#ffd60a59"}
          onMount={index === activeMatch() && part === 0 ? (view) => {
            setTimeout(() => revealMatch(view, props.index(), rect), 30);
          } : undefined}
        />
      )))}
      <If when={selection()?.page === props.index()}>
        <View class="absolute" style={{ left: 0, top: 0, right: 0, bottom: 0, pointerEvents: "none" }}>
          {(selection()?.rects ?? []).map((rect) => <Mark rect={rect} testID="selected-text" color="#3b82f659" />)}
        </View>
      </If>
    </View>
  );
}

function PdfPage(props: { item: () => PageInfo; index: () => number }) {
  const dimensions = () => pageSize(props.index());
  const image = resource(() => renderPage(props.index()).key, async () => {
    const index = props.index();
    const page = await renderPage(index).load();
    if (viewMode() === "single") {
      const spread = spreadIndexOf(index + 1);
      for (const neighbor of [...(spreads()[spread + 1] ?? []), ...(spreads()[spread - 1] ?? [])]) {
        if (pages()[neighbor])
          void renderPage(neighbor).load().catch(() => undefined);
      }
    }
    return page;
  });
  const imageSize = resource(image, async (src) => src ? Image.getSize(src) : { width: 1, height: 1 });
  const displaySize = () => {
    const source = imageSize();
    const bounds = dimensions();
    if (!source || source.width <= 1 || source.height <= 1)
      return bounds;
    const scale = Math.min(bounds.width / source.width, bounds.height / source.height);
    return { width: Math.round(source.width * scale), height: Math.round(source.height * scale) };
  };

  return (
    <View
      accessibilityLabel={`第 ${props.index() + 1} 页`}
      style={{ width: displaySize().width, height: displaySize().height, backgroundColor: PAPER[pageColors()] }}
      class="shadow-md"
    >
      <If when={image()} else={
        <View class="size-full items-center justify-center gap-3">
          <If when={image.error()} else={<Progress indeterminate />}>
            <Text class="text-sm text-muted-foreground">{errorText(image.error())}</Text>
          </If>
        </View>
      }>
        <Image
          src={image()}
          fadeDuration={120}
          style={{ width: displaySize().width, height: displaySize().height, objectFit: "contain" }}
        />
        <PageOverlay index={props.index} size={displaySize} />
      </If>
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
  const key = () => `thumb:${documentVersion()}:${props.index()}:${rotation()}:${pageColors()}`;
  const image = resource(key, () => Pdf.render(props.index(), 108, 140, rotation(), 1, COLOR_NUMBERS[pageColors()]));
  const imageSize = resource(image, async (src) => src ? Image.getSize(src) : { width: 108, height: 140 });
  const displaySize = () => {
    const source = imageSize();
    if (!source)
      return { width: 108, height: 140 };
    const scale = Math.min(108 / source.width, 140 / source.height);
    return { width: Math.round(source.width * scale), height: Math.round(source.height * scale) };
  };
  return (
    <ListItem
      selected={currentSpread().includes(props.index())}
      onPress={() => goToPage(props.index() + 1)}
      accessibilityLabel={`跳到第 ${props.index() + 1} 页`}
      style={{ width: 132, height: 176 }}
    >
      <View class="items-center gap-2 p-1">
        <View class="h-[140px] w-[108px] items-center justify-center">
          <If when={image()} else={<Progress indeterminate />}>
            <Image src={image()} fadeDuration={100} style={{ width: displaySize().width, height: displaySize().height, objectFit: "contain" }} />
          </If>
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
          accessibilityLabel={`目录：${item().title}`} onPress={() => jumpToPage(item().page + 1)}
        >
          <Text
            class="flex-1 text-xs text-foreground"
            style={{ numberOfLines: 1, paddingLeft: Math.min(item().depth, 6) * 12 }}
          >
            {item().title || "（无标题）"}
          </Text>
          <Caption>{item().page >= 0 ? `${item().page + 1}` : ""}</Caption>
        </ListItem>
      )}
    </List>
  );
}

function Sidebar() {
  const hasTabs = () => outline().length > 0 || matches().length > 0;
  const shown = (): SidebarTab => sidebarTab() === "outline" && outline().length > 0 ? "outline"
    : sidebarTab() === "search" && matches().length > 0 ? "search" : "pages";
  return (
    <View class="flex-1" style={{ minHeight: 0 }}>
      <If when={hasTabs()}>
        <View class="border-b border-border p-2">
          <Tabs
            variant="segmented" size="small" accessibilityLabel="侧栏内容" value={shown()}
            onChange={({ value }) => sidebarTab.set(value as SidebarTab)}
          >
            <Tab value="pages" label="页面" />
            {outline().length > 0 ? <Tab value="outline" label="目录" /> : null}
            {matches().length > 0 ? <Tab value="search" label="结果" /> : null}
          </Tabs>
        </View>
      </If>
      <If when={shown() === "outline"}><Outline /></If>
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
        queueMicrotask(() => sidebarSize.set(sizes[1]));
    }}>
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
        >
          <DocumentPages />
          <GesturePointer />
          <GestureHud />
          <SearchBar />
        </View>
      </ResizablePanel>
      <If when={showSidebar()}>
        <ResizablePanel size={bottomThumbnails() ? 180 : sidebarSize()} minSize={bottomThumbnails() ? 120 : 140} maxSize={bottomThumbnails() ? 260 : 300}>
          <Sidebar />
        </ResizablePanel>
      </If>
    </ResizablePanelGroup>
  );
}
