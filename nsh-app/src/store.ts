import { batch, computed, createAnimatedValue, reduceMotion, signal } from "nsh";
import { windowState } from "nsh/desktop";
import type { ListRef, ScrollRef } from "nsh";
import { toast } from "nsh-omarchy";
import { Gestures, Pdf } from "ultra-pdf-reader-native";
import { recall } from "./library";
import type { KnownDocument } from "./library";
import type {
  DocumentInfo, FitMode, OutlineItem, PageColors, PageInfo, PageLayout, SidebarTab, TextSelection, ViewMode,
} from "./types";

export const documentTitle = signal("Ultra PDF Reader");
/** The open document's `DocumentInfo.id`, or an empty text. */
export const documentId = signal("");
/** Where the open document's file is. */
export const documentPath = signal("");
export const pages = signal<PageInfo[]>([]);
export const outline = signal<OutlineItem[]>([]);
export const currentPage = signal(1);
export const rotation = signal(0);
export const screenRotation = signal(0);
export const zoom = signal(1);
export const fitMode = signal<FitMode>("auto");
export const viewMode = signal<ViewMode>("single");
export const pageLayout = signal<PageLayout>("single");
export const pageColors = signal<PageColors>("original");
export const showSidebar = signal(true);
export const sidebarTab = signal<SidebarTab>("pages");
export const sidebarSize = signal(180);
/** Opens the last document when the reader starts. */
export const reopenLast = signal(false);
/** How far the page in single-page mode is scrolled, 0..1. It follows once the scrolling ends. */
export const pagePosition = signal(0);
export const readerSize = signal({ width: 900, height: 700 });
export const documentVersion = signal(0);
export const loading = signal(false);
export const documentError = signal("");
export const shortcutsOpen = signal(false);
export const selection = signal<TextSelection | null>(null);
/** The document that waits for its password. */
export const passwordRequest = signal<{ source: DocumentSource; message: string } | null>(null);
/** A web address in the document that the reader pressed. */
export const linkRequest = signal("");

/** The space between two pages side by side. */
export const SPREAD_GAP = 4;
const MIN_ZOOM = 0.5;
const MAX_ZOOM = 4;

interface DocumentSource {
  path: string;
  open: (password: string) => Promise<string>;
}

/** The pages that are shown together, by index. */
export const spreads = computed<number[][]>(() => {
  const count = pages().length;
  const layout = pageLayout();
  if (layout === "single" || count < 2)
    return pages().map((_, index) => [index]);
  const result: number[][] = layout === "cover" ? [[0]] : [];
  for (let index = result.length; index < count; index += 2)
    result.push(index + 1 < count ? [index, index + 1] : [index]);
  return result;
});

export function spreadIndexOf(page: number) {
  const layout = pageLayout();
  if (layout === "single" || pages().length < 2)
    return page - 1;
  return layout === "cover" ? Math.floor(page / 2) : Math.floor((page - 1) / 2);
}

export const currentSpread = () => spreads()[spreadIndexOf(currentPage())] ?? [];

export const readerRefs: { main: ListRef | null; thumbnails: ListRef | null; single: ScrollRef | null } = {
  main: null,
  thumbnails: null,
  single: null,
};
let openGeneration = 0;

/** Horizontal offset of the page in single-page mode, in points: a page being pulled or arriving. */
export const pageShift = createAnimatedValue(0);
/** Where the document is scrolled to, as its scroll view last reported. */
export const scrollOffset = { y: 0, max: 0 };

/** The pages the reader jumped away from, to go back to. */
const history = signal<number[]>([]);
export const canGoBack = () => history().length > 0;

export function errorText(error: unknown) {
  return error instanceof Error ? error.message : String(error).replace(/^Error: /, "");
}

function applyMetadata(metadata: DocumentInfo, source: DocumentSource) {
  const known = recall(metadata.id);
  const page = Math.max(1, Math.min(metadata.pages.length, known?.page ?? 1));
  batch(() => {
    documentId.set(metadata.id);
    documentPath.set(source.path);
    documentTitle.set(metadata.title);
    pages.set(metadata.pages);
    outline.set(metadata.outline);
    currentPage.set(page);
    rotation.set(known?.rotation ?? 0);
    zoom.set(known?.zoom ?? 1);
    pagePosition.set(known?.position ?? 0);
    if (known?.view) {
      fitMode.set(known.view.fitMode);
      viewMode.set(known.view.viewMode);
      pageLayout.set(known.view.pageLayout);
    }
    documentError.set("");
    selection.set(null);
    history.set([]);
    if (sidebarTab() === "search")
      sidebarTab.set("pages");
    documentVersion.update((version) => version + 1);
  });
  scrollOffset.y = 0;
  if (known && known.position > 0)
    restorePosition(known.position, openGeneration);
  if (page > 1) {
    setTimeout(() => readerRefs.thumbnails?.scrollToIndex({ index: page - 1, animated: false }), 50);
    toast({
      id: "resumed", title: `已回到上次读到的第 ${page} 页`,
      action: { label: "从头开始", onAction: () => goToPage(1) },
    });
  }
}

/** Scrolls the page to where it was, as soon as it is laid out. */
function restorePosition(position: number, generation: number, attempts = 20) {
  setTimeout(() => {
    if (generation !== openGeneration || viewMode() !== "single")
      return;
    if (readerRefs.single && scrollOffset.max > 0) {
      scrollOffset.y = position * scrollOffset.max;
      readerRefs.single.scrollTo({ x: 0, y: scrollOffset.y, animated: false });
    } else if (attempts > 1) {
      restorePosition(position, generation, attempts - 1);
    }
  }, 50);
}

let positionTimer: ReturnType<typeof setTimeout> | undefined;

/** Notes where the page is once it stands still. */
export function keepPosition() {
  clearTimeout(positionTimer);
  positionTimer = setTimeout(() => {
    pagePosition.set(viewMode() === "single" && scrollOffset.max > 0
      ? Math.round(Math.min(1, scrollOffset.y / scrollOffset.max) * 1000) / 1000 : 0);
  }, 250);
}

export async function openDocument(source: DocumentSource, password = "") {
  const generation = ++openGeneration;
  loading.set(true);
  documentError.set("");
  try {
    const metadata = JSON.parse(await source.open(password)) as DocumentInfo;
    if (generation !== openGeneration)
      return;
    passwordRequest.set(null);
    applyMetadata(metadata, source);
  } catch (error) {
    if (generation !== openGeneration)
      return;
    const message = errorText(error);
    if (message.includes("密码"))
      passwordRequest.set({ source, message: password ? message : "" });
    else if (pages().length > 0)
      toast({ id: "open-failed", title: "无法打开 PDF", description: message, kind: "error" });
    else
      documentError.set(message);
  } finally {
    if (generation === openGeneration)
      loading.set(false);
  }
}

export function openPdfPath(path: string) {
  return openDocument({ path, open: (password) => Pdf.open(path, password) });
}

/** Opens the first PDF among dropped files. */
export function openDropped(uris: string[]) {
  const uri = uris.find((candidate) => /^file:.*\.pdf$/i.test(candidate));
  if (uri)
    void openPdfPath(decodeURIComponent(uri.replace(/^file:\/\/[^/]*/, "")));
  else
    toast({ id: "open-failed", title: "请拖入 PDF 文件", kind: "warning" });
}

export async function pickPdf() {
  try {
    const path = await Pdf.pick();
    if (path !== "")
      await openPdfPath(path);
  } catch (error) {
    toast({ id: "open-failed", title: "无法显示文件选择窗口", description: errorText(error), kind: "error" });
  }
}

/** Opens a document that was read before. */
export async function openKnown({ path, title }: KnownDocument) {
  if (await Pdf.exists(path))
    return openPdfPath(path);
  toast({
    id: "open-failed", title: `找不到“${title}”`,
    description: "文件可能已移动或删除。重新选择后，会回到上次读到的位置。", kind: "warning",
    action: { label: "重新选择…", onAction: () => void pickPdf() },
  });
}

export function goToPage(page: number) {
  if (!pages().length || !Number.isFinite(page))
    return;
  const target = Math.max(1, Math.min(pages().length, Math.round(page)));
  const spread = spreadIndexOf(target);
  const direction = Math.sign(spread - spreadIndexOf(currentPage()));
  currentPage.set(target);
  readerRefs.thumbnails?.scrollToIndex({ index: target - 1, viewPosition: 0.5, animated: true });
  if (direction === 0) {
    pageShift.set(0);
    return;
  }
  selection.set(null);
  if (viewMode() === "single") {
    if (reduceMotion()) {
      pageShift.set(0);
    } else {
      pageShift.set(direction * 48);
      void pageShift.timing(0, { duration: 180, easing: "easeOut" });
    }
    scrollOffset.y = 0;
    clearTimeout(positionTimer);
    pagePosition.set(0);
    readerRefs.single?.scrollTo({ x: 0, y: 0, animated: false });
  } else {
    readerRefs.main?.scrollToIndex({ index: spread, animated: true });
  }
}

/** Goes to a page somewhere else in the document, and remembers the way back. */
export function jumpToPage(page: number) {
  const from = currentPage();
  goToPage(page);
  if (currentPage() !== from)
    history.set([...history().slice(-49), from]);
}

export function goBack() {
  const last = history().at(-1);
  if (last === undefined)
    return;
  history.set(history().slice(0, -1));
  goToPage(last);
}

/** Turns `delta` screens: two pages at a time where two are shown. */
export function changePage(delta: number) {
  const target = Math.max(0, Math.min(spreads().length - 1, spreadIndexOf(currentPage()) + delta));
  const spread = spreads()[target];
  if (spread && target !== spreadIndexOf(currentPage()))
    goToPage(spread[0] + 1);
}

/** Reads on: scrolls while there is more of the page, then turns it. `share` is of the window's height. */
export function readOn(direction: 1 | -1, share = 0.9) {
  const room = direction > 0 ? scrollOffset.max - scrollOffset.y : scrollOffset.y;
  if (room > 1)
    scrollDocument(direction * readerSize().height * share);
  else if (viewMode() === "single")
    changePage(direction);
}

/** Moves the page with a hand that pulls it: 1 is far enough to turn to the next page. */
export function pullPage(progress: number) {
  if (viewMode() === "single")
    pageShift.set(-progress * 90);
}

/** Puts a pulled page back. */
export function releasePage() {
  if (reduceMotion())
    pageShift.set(0);
  else
    void pageShift.spring(0, { stiffness: 260, damping: 26 });
}

export function scrollDocument(distance: number) {
  scrollOffset.y = Math.max(0, Math.min(scrollOffset.max, scrollOffset.y + distance));
  if (viewMode() === "single")
    readerRefs.single?.scrollTo({ y: scrollOffset.y, animated: false });
  else
    readerRefs.main?.scrollToOffset({ offset: scrollOffset.y, animated: false });
}

export function changeZoom(delta: number) {
  zoom.set(Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, Math.round((zoom() + delta) * 100) / 100)));
}

export function cycleFitMode() {
  fitMode.update((mode) => mode === "auto" ? "width" : mode === "width" ? "height" : mode === "height" ? "page" : "auto");
}

export function rotateClockwise() {
  rotation.update((angle) => (angle + 90) % 360);
}

export function rotateCounterclockwise() {
  rotation.update((angle) => (angle + 270) % 360);
}

export function rotateScreen(delta = 90) {
  const angle = (screenRotation() + delta + 360) % 360;
  screenRotation.set(angle);
  setViewMode("single");
  Gestures.rotation(angle);
}

export function resetScreenRotation() {
  screenRotation.set(0);
  Gestures.rotation(0);
}

/** Keeps the reader's place when the pages are arranged anew. */
function rearrange(change: () => void) {
  change();
  scrollOffset.y = 0;
  const page = currentPage();
  setTimeout(() => {
    currentPage.set(page);
    readerRefs.main?.scrollToIndex({ index: spreadIndexOf(page), animated: false });
  }, 0);
}

export const setPageLayout = (layout: PageLayout) => rearrange(() => pageLayout.set(layout));
export const setViewMode = (mode: ViewMode) => rearrange(() => viewMode.set(mode));

export function cyclePageColors() {
  pageColors.update((colors) => colors === "original" ? "sepia" : colors === "sepia" ? "dark" : "original");
}

/** The places of a spread: a page alone beside an empty place, as in a book, is `null` there. */
export function spreadPlaces(spread: number[]): (number | null)[] {
  if (spread.length !== 1 || pageLayout() === "single" || pages().length < 2)
    return spread;
  return spread[0] === 0 ? [null, 0] : [spread[0], null];
}

/** The size of a page on the screen. `spread` holds the pages that have to fit beside each other. */
export function pageDimensions(page: PageInfo, spread: PageInfo[] = [page]) {
  const contentRotated = rotation() % 180 !== 0;
  const turned = (item: PageInfo) => contentRotated ? { width: item.height, height: item.width } : item;
  const { width, height } = turned(page);
  const gaps = SPREAD_GAP * (spread.length - 1);
  const spreadWidth = spread.reduce((sum, item) => sum + turned(item).width, 0);
  const spreadHeight = Math.max(...spread.map((item) => turned(item).height));
  const bounds = windowState()?.contentBounds.size;
  const screenRotated = screenRotation() % 180 !== 0;
  const viewport = bounds ?? readerSize();
  const viewportWidth = screenRotated ? viewport.height : viewport.width;
  const viewportHeight = screenRotated ? viewport.width : viewport.height;
  const bottomThumbnails = screenRotated || (bounds?.width ?? 1200) < 820;
  const previewVisible = showSidebar();
  const availableWidth = Math.max(1, viewportWidth - 48 - gaps -
    (previewVisible && !bottomThumbnails ? sidebarSize() : 0));
  const availableHeight = Math.max(1, viewportHeight - 48 -
    (bounds ? 56 : 0) - (previewVisible && bottomThumbnails ? 180 : 0));
  const horizontal = availableWidth / spreadWidth;
  const vertical = availableHeight / spreadHeight;
  const scale = (fitMode() === "width" ? horizontal
    : fitMode() === "height" ? vertical
    : fitMode() === "page" ? Math.min(horizontal, vertical)
    : previewVisible ? Math.min(horizontal, vertical)
    : Math.max(horizontal, vertical)) * zoom();
  return { width: Math.round(width * scale), height: Math.round(height * scale) };
}
