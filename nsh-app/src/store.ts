import { createAnimatedValue, Picker, reduceMotion, signal } from "nsh";
import { windowState } from "nsh/desktop";
import type { ListRef, ScrollRef } from "nsh";
import { Gestures, Pdf } from "ultra-pdf-reader-native";
import type { DocumentInfo, FitMode, PageInfo } from "./types";

export const documentTitle = signal("Ultra PDF Reader");
export const pages = signal<PageInfo[]>([]);
export const currentPage = signal(1);
export const rotation = signal(0);
export const screenRotation = signal(0);
export const zoom = signal(1);
export const fitMode = signal<FitMode>("auto");
export const viewMode = signal<"continuous" | "single">("single");
export const showSidebar = signal(true);
export const sidebarSize = signal(180);
export const readerSize = signal({ width: 900, height: 700 });
export const documentVersion = signal(0);
export const loading = signal(false);
export const documentError = signal("");
export const shortcutsOpen = signal(false);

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

function applyMetadata(metadata: DocumentInfo) {
  documentTitle.set(metadata.title);
  pages.set(metadata.pages);
  currentPage.set(1);
  rotation.set(0);
  zoom.set(1);
  fitMode.set("auto");
  documentError.set("");
  documentVersion.update((version) => version + 1);
}

export async function openPdfPath(path: string) {
  const generation = ++openGeneration;
  loading.set(true);
  documentError.set("");
  try {
    const metadata = JSON.parse(await Pdf.open(path)) as DocumentInfo;
    if (generation === openGeneration)
      applyMetadata(metadata);
    return metadata;
  } catch (error) {
    if (generation === openGeneration) {
      pages.set([]);
      documentError.set(String(error));
    }
    throw error;
  } finally {
    if (generation === openGeneration)
      loading.set(false);
  }
}

export async function pickPdf() {
  const [picked] = await Picker.pickFiles({
    filters: [{ name: "PDF 文档", extensions: ["pdf"] }],
  });
  if (!picked?.file)
    return;
  const generation = ++openGeneration;
  loading.set(true);
  try {
    const bytes = new Uint8Array(await picked.file.arrayBuffer());
    const metadata = JSON.parse(await Pdf.openBase64(Buffer.from(bytes).toString("base64"))) as DocumentInfo;
    if (generation === openGeneration) {
      applyMetadata(metadata);
      documentTitle.set(picked.name);
    }
  } catch (error) {
    if (generation === openGeneration)
      documentError.set(String(error));
  } finally {
    if (generation === openGeneration)
      loading.set(false);
  }
}

export function goToPage(page: number) {
  if (!pages().length || !Number.isFinite(page))
    return;
  const target = Math.max(1, Math.min(pages().length, Math.round(page)));
  const direction = Math.sign(target - currentPage());
  currentPage.set(target);
  if (viewMode() === "single" && direction !== 0 && !reduceMotion()) {
    pageShift.set(direction * 48);
    void pageShift.timing(0, { duration: 180, easing: "easeOut" });
  } else {
    pageShift.set(0);
  }
  if (viewMode() === "single")
    scrollOffset.y = 0;
  readerRefs.single?.scrollTo({ x: 0, y: 0, animated: false });
  readerRefs.main?.scrollToIndex({ index: target - 1, animated: true });
  readerRefs.thumbnails?.scrollToIndex({ index: target - 1, animated: true });
}

export function changePage(delta: number) {
  goToPage(currentPage() + delta);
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
  zoom.set(Math.max(0.5, Math.min(4, Math.round((zoom() + delta) * 100) / 100)));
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
  viewMode.set("single");
  Gestures.rotation(angle);
}

export function resetScreenRotation() {
  screenRotation.set(0);
  Gestures.rotation(0);
}

export function pageDimensions(page: PageInfo) {
  const contentRotated = rotation() % 180 !== 0;
  const width = contentRotated ? page.height : page.width;
  const height = contentRotated ? page.width : page.height;
  const bounds = windowState()?.contentBounds.size;
  const screenRotated = screenRotation() % 180 !== 0;
  const viewport = bounds ?? readerSize();
  const viewportWidth = screenRotated ? viewport.height : viewport.width;
  const viewportHeight = screenRotated ? viewport.width : viewport.height;
  const bottomThumbnails = screenRotated || (bounds?.width ?? 1200) < 820;
  const previewVisible = showSidebar();
  const availableWidth = Math.max(1, viewportWidth - 48 -
    (previewVisible && !bottomThumbnails ? sidebarSize() : 0));
  const availableHeight = Math.max(1, viewportHeight - 48 -
    (bounds ? 56 : 0) - (previewVisible && bottomThumbnails ? 180 : 0));
  const horizontal = availableWidth / width;
  const vertical = availableHeight / height;
  const scale = (fitMode() === "width" ? horizontal
    : fitMode() === "height" ? vertical
    : fitMode() === "page" ? Math.min(horizontal, vertical)
    : previewVisible ? Math.min(horizontal, vertical)
    : Math.max(horizontal, vertical)) * zoom();
  return { width: Math.round(width * scale), height: Math.round(height * scale) };
}
