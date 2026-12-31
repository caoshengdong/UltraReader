import { speech } from "./aloud";
import { t, tn } from "./i18n";
import { colorScheme, batch, computed, createAnimatedValue, reduceMotion, signal, untracked } from "nsh";
import { windowState } from "nsh/desktop";
import type { WindowRef } from "nsh/desktop";
import type { ListRef, ScrollRef } from "nsh";
import { toast } from "nsh-omarchy";
import { Pdf } from "ultra-reader-native";
import { sendCameraTurn } from "./camera-turn";
import { library, recall, remember, renameKnown } from "./library";
import { answersOf, renameAnswers } from "./answers";
import { moveNotes, notePlaces, notes, openNotes, setColumns, setCrop, toggleBookmark, renameNotes } from "./notes";
import type { KnownDocument } from "./library";
import { PAPER } from "./types";
import type {
  DocumentInfo, DocumentKind, FitMode, Located, OutlineItem, OwnColors, PageColors, PageInfo, PageLayout, PageRect, SidebarTab,
  TextSelection, TypesetSettings, ViewMode,
} from "./types";

export const documentTitle = signal("UltraReader");
/** The open document's `DocumentInfo.id`, or an empty text. */
export const documentId = signal("");
/** Where the open document's file is. */
export const documentPath = signal("");
export const documentKind = signal<DocumentKind>("pdf");
/** For a book: the place in its text that each page starts with. */
export const pagePlaces = signal<string[]>([]);
export const TYPESET_DEFAULT: TypesetSettings = { fontSize: 11.5, lineHeight: 1.55, margin: 42, family: "serif", font: "", justify: true, hyphenate: false, characters: null, paragraphGap: null, indent: null, letterSpacing: 0, weight: 0 };
/** What the reader chooses among. */
export const FONT_SIZES = [8, 9, 10, 10.5, 11, 11.5, 12, 13, 14, 15, 16, 18, 20, 22, 24, 28];
export const LINE_HEIGHTS = [1.35, 1.55, 1.8];
export const MARGINS = [28, 42, 60];
export const PARAGRAPH_GAPS = [null, 0, 0.5, 1];
export const INDENTS = [null, 0, 1, 2];
export const LETTER_SPACINGS = [0, 0.03, 0.06, 0.1];
export const WEIGHTS = [0, 0.012, 0.024, 0.04];
/** How books are laid out. */
export const commonTypeset = signal<TypesetSettings>(TYPESET_DEFAULT);
/** How the open book alone is laid out, or `null` while it is as all the others are. */
export const bookTypeset = signal<TypesetSettings | null>(null);
/** How the open book is laid out. */
export const typeset = () => bookTypeset() ?? commonTypeset();

/** What was kept of the book layout, as far as it is one the reader can choose. */
export function knownTypeset(saved: Partial<TypesetSettings> | null): TypesetSettings {
  const one = <T,>(value: unknown, choices: T[], otherwise: T) => choices.find((choice) => choice === value) ?? otherwise;
  return {
    fontSize: one(saved?.fontSize, FONT_SIZES, TYPESET_DEFAULT.fontSize),
    lineHeight: one(saved?.lineHeight, LINE_HEIGHTS, TYPESET_DEFAULT.lineHeight),
    margin: one(saved?.margin, MARGINS, TYPESET_DEFAULT.margin),
    family: one(saved?.family, ["serif", "sans"], TYPESET_DEFAULT.family),
    font: typeof saved?.font === "string" ? saved.font.slice(0, 200) : "",
    paragraphGap: one(saved?.paragraphGap, PARAGRAPH_GAPS, TYPESET_DEFAULT.paragraphGap),
    indent: one(saved?.indent, INDENTS, TYPESET_DEFAULT.indent),
    letterSpacing: one(saved?.letterSpacing, LETTER_SPACINGS, TYPESET_DEFAULT.letterSpacing),
    weight: one(saved?.weight, WEIGHTS, TYPESET_DEFAULT.weight),
    characters: one(saved?.characters, [null, "simplified", "traditional"], TYPESET_DEFAULT.characters),
    hyphenate: one(saved?.hyphenate, [true, false], TYPESET_DEFAULT.hyphenate),
    justify: one(saved?.justify, [true, false], TYPESET_DEFAULT.justify),
  };
}

/** What has to follow a new layout of the open book, such as the places of what a search found. */
export const afterLayout: (() => void)[] = [];
/** What is finished before another document is opened or this one is closed: what is being typed into it. */
export const beforeLeaving: (() => Promise<unknown>)[] = [];
const settle = () => Promise.all(beforeLeaving.map((finish) => finish().catch(() => undefined)));
/** What is put away once another document is shown, or none: what belonged to the pages of the last one. */
export const afterLeaving: (() => void)[] = [];
/** A book is being laid out anew. */
export const typesetting = signal(false);
/** Whether pdfium-rs draws PDFs instead of PDFium. */
export const rustEngine = signal(false);
/** What the reader opens: a PDF, and the books that are laid out on pages here. */
export const FILE_TYPES = ["pdf", "epub", "fb2", "fbz", "zip", "mobi", "azw", "azw3", "prc", "txt", "cbz", "cbt", "html", "htm", "xhtml", "md", "markdown", "docx", "docm", "odt"];
export const pages = signal<PageInfo[]>([]);
export const outline = signal<OutlineItem[]>([]);
/** The outline was made from the headings, as the document brings none. */
export const outlineMade = signal(false);
/** The first page is drawn before the headings are looked for. */
const HEADINGS_DELAY = 600;

/** Makes an outline for a PDF that brings none. */
async function makeOutline(id: string) {
  await new Promise((done) => setTimeout(done, HEADINGS_DELAY));
  if (documentId() !== id)
    return;
  const made = JSON.parse(await Pdf.headings().catch(() => "[]")) as OutlineItem[];
  if (made.length === 0 || documentId() !== id || outline().length > 0)
    return;
  batch(() => {
    outline.set(made);
    outlineMade.set(true);
  });
}
export const currentPage = signal(1);
export const rotation = signal(0);
export const screenRotation = signal(0);
export const zoom = signal(1);
export const fitMode = signal<FitMode>("auto");
export const viewMode = signal<ViewMode>("single");
export const pageLayout = signal<PageLayout>("single");
export const pageColors = signal<PageColors>("original");
/** How much darker the text of a PDF is made, for pale scans: 0 leaves it as it is. */
export const INKS = [0, 1, 2, 3];
export const ink = signal(0);
export const ownColors = signal<OwnColors>({ paper: "#fbf1c7", ink: "#3c3836" });
const colorNumber = (color: string) => parseInt(color.slice(1), 16);
const COLOR_NUMBER: Record<PageColors, number> = { original: 0, sepia: 1, dark: 2, green: 3, gray: 4, black: 5, own: 7 };
/** The paper and the night the reader likes best: what the key goes through. */
export const likedColors = signal<{ paper: PageColors; night: PageColors }>({ paper: "sepia", night: "dark" });

/** Takes `#rrggbb` colors for the page of the reader's own. */
export async function setOwnColors(colors: OwnColors) {
  if (![colors.paper, colors.ink].every((color) => /^#[0-9a-f]{6}$/i.test(color)))
    return;
  // The drawing has to know them before a page is asked for in them.
  await Pdf.ownColors(colorNumber(colors.paper), colorNumber(colors.ink));
  ownColors.set(colors);
}

export function setPageColors(colors: PageColors) {
  if (colors === "dark" || colors === "black")
    likedColors.update((liked) => ({ ...liked, night: colors }));
  else if (colors !== "original")
    likedColors.update((liked) => ({ ...liked, paper: colors }));
  pageColors.set(colors);
}

/** The colors of a page as the drawing takes them. */
export const drawnColors = () => COLOR_NUMBER[pageColors()] + (documentKind() === "pdf" ? ink() * 256 : 0)
  // Pages in other colors of the reader's own are other pictures.
  + (pageColors() === "own" ? (colorNumber(ownColors().paper) * 31 + colorNumber(ownColors().ink)) % 1_000_003 * 1024 : 0);
/** The paper of a page before it is drawn. */
export const paperColor = () => {
  const colors = pageColors();
  return colors === "own" ? ownColors().paper : PAPER[colors];
};
/** Whether a page has the ground of the window: a book in its own colors, not a sheet that lies on a desk. */
export const pageIsGround = () => documentKind() === "book" && pages().length > 0 && (pageColors() !== "original" || colorScheme() === "light");
/** Whether the bars fade away while a book is read, until the pointer comes near them. */
export const calmBars = signal(true);
/** Whether the pointer was near the window's top or bottom last. */
export const nearBars = signal(true);
/** Whether the bars are seen. They keep their place, so that nothing moves when they come and go. */
export const barsShown = () => !calmBars() || nearBars() || !pageIsGround();
export const showSidebar = signal(true);
export const sidebarTab = signal<SidebarTab>("pages");
export const sidebarSize = signal(180);
/** The line below the document that tells the chapter and how much is left. */
export const showStatus = signal(true);
/** The minutes to read every day, or 0 for no goal. */
export const GOALS = [0, 10, 20, 30, 45, 60, 90, 120];
export const dailyGoal = signal(0);
/** Opens the last document when the reader starts. */
export const reopenLast = signal(false);
/** How far the page in single-page mode is scrolled, 0..1. It follows once the scrolling ends. */
export const pagePosition = signal(0);
export const readerSize = signal({ width: 900, height: 700 });
export const documentVersion = signal(0);
/** The open PDF has fields to fill in. */
export const hasForm = signal(false);
/** The LaTeX source of the PDF can be opened at the line of a place in it. */
export const hasSource = signal(false);
/** Long words of the book's language can be parted here. */
/** The open book is Chinese. */
export const isChinese = signal(false);
export const canHyphenate = signal(false);
/** The command that opens a source, with `{file}` and `{line}`; empty for an editor that is found. */
export const sourceEditor = signal("");
/** Goes up each time something was filled in: the pages are drawn anew, and the document stays. */
export const formEdits = signal(0);
export const pageVersion = computed(() => documentVersion() + formEdits());
export const loading = signal(false);
export const documentError = signal("");
export const shortcutsOpen = signal(false);
export const selection = signal<TextSelection | null>(null);
/** The document that waits for its password. */
export const passwordRequest = signal<{ source: DocumentSource; message: string } | null>(null);
/** A web address in the document that the reader pressed. */
export const linkRequest = signal("");

/** What is printed on the pages, 0..1 of a page, while the white margins are cut off; else null. */
export const cropBox = signal<PageRect | null>(null);
const CROP_SAMPLES = 16;
let cropGeneration = 0;

/**
 * Finds the margins that all pages have in common, from pages all over the document. One box
 * for all of them keeps the pages the same size, and what is printed in a margin of some page.
 */
export async function findCropBox() {
  const own = ++cropGeneration;
  const count = pages().length;
  if (!notes().crop || count === 0) {
    cropBox.set(null);
    return;
  }
  const samples = [...new Set(Array.from({ length: Math.min(count, CROP_SAMPLES) },
    (_, index) => Math.floor(index * count / Math.min(count, CROP_SAMPLES))))];
  let left = 1, top = 1, right = 0, bottom = 0;
  for (const page of samples) {
    const box = JSON.parse(await Pdf.contentBox(page).catch(() => "null")) as PageRect | null;
    if (own !== cropGeneration)
      return;
    if (!box)
      continue;
    left = Math.min(left, box.x);
    top = Math.min(top, box.y);
    right = Math.max(right, box.x + box.width);
    bottom = Math.max(bottom, box.y + box.height);
  }
  // Margins too thin to matter are left alone.
  const worth = right > left && bottom > top && (right - left < 0.96 || bottom - top < 0.96);
  cropBox.set(worth ? { x: left, y: top, width: right - left, height: bottom - top } : null);
}

/** Cuts the white margins off the pages of this document, or shows them again. */
export function toggleCrop() {
  if (pages().length === 0)
    return;
  setCrop(!notes().crop);
  void findCropBox().then(() => {
    if (notes().crop && cropBox() === null)
      toast({ id: "crop", title: t("这份文档的页边已经很窄"), description: t("没有可以裁掉的白边。"), timeout: 2500 });
  });
}

/** The parts of the pages in the order they are read, 0..1 of a page: each column, and what goes over all of them. */
const columnParts = signal<Record<number, PageRect[]>>({});
/** Which of them is shown. More than there are is the last one. */
const columnPart = signal(0);
let columnGeneration = 0;
/** What is to be seen on a page whose parts are not known yet. */
let columnTarget: { page: number; rect: PageRect } | null = null;

/** The parts of a page as they are read. Where pages are read from the right, so are columns beside each other. */
function partsOn(page: number) {
  const parts = columnParts()[page];
  if (!parts || !rightToLeft())
    return parts;
  const beside = (one: PageRect, next: PageRect) => next.x >= one.x + one.width - 0.01 && next.y < one.y + one.height && one.y < next.y + next.height;
  const runs: PageRect[][] = [];
  for (const [index, part] of parts.entries()) {
    if (index > 0 && beside(parts[index - 1], part))
      runs[runs.length - 1].unshift(part);
    else
      runs.push([part]);
  }
  return runs.flat();
}

function forgetColumns() {
  columnGeneration++;
  columnTarget = null;
  columnParts.set({});
  columnPart.set(0);
}

export const readsColumns = () => notes().columns === true && viewMode() === "single" && pageLayout() === "single" && !presenting() && documentKind() === "pdf";
const partsHere = () => readsColumns() ? partsOn(currentPage() - 1) ?? [] : [];
/** Which part of the page the reader is at, to come back to it: 0 is the first one, or the page as a whole. */
export const partIndex = () => readsColumns() ? Math.min(columnPart(), Math.max(0, (partsOn(currentPage() - 1)?.length ?? 1) - 1)) : 0;
/** The column that is shown instead of the page, or `null`. */
export const columnBox = () => {
  const parts = partsHere();
  return parts[Math.min(columnPart(), parts.length - 1)] ?? null;
};
/** Whether the page has another part to read in this direction. */
export const hasPart = (direction: 1 | -1) => {
  const parts = partsHere();
  const next = Math.min(columnPart(), parts.length - 1) + direction;
  return next >= 0 && next < parts.length;
};

/** Finds the columns of a page and then of those beside it, which come next. */
export async function findColumns(page: number) {
  const own = columnGeneration;
  for (const index of [page, page + 1, page - 1]) {
    if (index < 0 || index >= pages().length || untracked(columnParts)[index])
      continue;
    const parts = JSON.parse(await Pdf.columns(index).catch(() => "[]")) as PageRect[];
    if (own !== columnGeneration)
      return;
    columnParts.set({ ...untracked(columnParts), [index]: parts });
    if (columnTarget?.page === index && index === untracked(currentPage) - 1) {
      const { rect } = columnTarget;
      showPart(index, rect);
      revealSoon(index, rect);
    }
  }
}

/** The words a jump led to, marked for a moment. */
export const spotted = signal<{ page: number; rects: PageRect[] } | null>(null);

/** Shows the column that has this place of a page, or the one next to it. */
export function showPart(page: number, rect: PageRect) {
  if (!readsColumns())
    return;
  const parts = partsOn(page);
  columnTarget = parts ? null : { page, rect };
  if (!parts || parts.length === 0)
    return;
  const [x, y] = [rect.x + rect.width / 2, rect.y + rect.height / 2];
  const away = (part: PageRect) => Math.max(0, part.x - x, x - part.x - part.width) + Math.max(0, part.y - y, y - part.y - part.height);
  columnPart.set(parts.map(away).reduce((best, distance, index, all) => distance < all[best] ? index : best, 0));
}

/** Scrolls to a place on a page once that is laid out. */
export function revealSoon(page: number, spot: { x: number; y: number }, wanted = () => true) {
  setTimeout(() => {
    if (wanted() && currentSpread().includes(page))
      readerRefs.reveal?.(page, spot);
  }, 60);
}

/** Reads the pages of this document column by column, or shows them whole again. */
export function toggleColumns() {
  if (pages().length === 0 || documentKind() !== "pdf" || presenting())
    return;
  const on = !readsColumns();
  if (on) {
    setPageLayout("single");
    setViewMode("single");
  }
  setColumns(on);
}

/** The most a column is enlarged, in points on the screen for each of the page. */
const COLUMN_SCALE = 2.2;

/** The height of the row of tabs, with its border. */
export const TABS_HEIGHT = 33;
/** The height of the line below the document. */
export const STATUS_HEIGHT = 22;
/** Reading aloud, or the pages moving by themselves: whether it goes on, and whether it rests. */
export { speech };
export const autoRead = signal<"off" | "playing" | "paused">("off");
/** The bar with the controls of one of them, below the pages. */
export const BAR_HEIGHT = 40;
/** The height of the one with what is read aloud. */
export const SPEECH_BAR_HEIGHT = 64;
/** The reader's window, for what is not called while a component renders. */
export const readerWindow: { current: WindowRef | null } = { current: null };
export function toggleFullScreen() {
  const win = readerWindow.current;
  win?.setMode(win.state()?.mode === "fullScreen" ? "normal" : "fullScreen");
}
/** Nothing but the pages is shown, over the whole screen. */
export const presenting = signal(false);
/** The space between two pages side by side. */
export const SPREAD_GAP = 4;
const MIN_ZOOM = 0.5;
const MAX_ZOOM = 4;

interface DocumentSource {
  path: string;
  open: (password: string) => Promise<string>;
  /** The page to begin on instead of the one that was read last, from 1. */
  page?: (metadata: DocumentInfo) => number;
}

/** What the id of a PDF ends with while its text is set anew. */
export const AS_TEXT = "~text";
/** For a PDF whose text is set anew: the page of it, from 0, that each page begins on. */
export const textOrigins = signal<number[]>([]);
export const showsText = () => textOrigins().length > 0;
/** The document whatever way it is shown: progress and reading time are kept under this. */
export const plainId = (id = documentId()) => id.endsWith(AS_TEXT) ? id.slice(0, -AS_TEXT.length) : id;

/** A document in a tab. One of them is shown: the native side holds one document at a time. */
export interface OpenDocument {
  id: string;
  path: string;
  title: string;
}

/** The documents in tabs, in the order they were opened. */
export const openDocuments = signal<OpenDocument[]>([]);
/** The tabs that were closed, the last one first. */
const closedTabs = signal<OpenDocument[]>([]);
const MOST_CLOSED = 20;
export const canReopen = () => closedTabs().length > 0;

/** The tabs of the last time, and the one that was shown. */
export const lastTabs = {
  tabs: [] as OpenDocument[],
  shown: "",
  open(tabs: unknown, shown: unknown) {
    const isTab = (tab: OpenDocument | null) => typeof tab?.id === "string" && typeof tab.path === "string" && typeof tab.title === "string" && tab.path !== "";
    lastTabs.tabs = (Array.isArray(tabs) ? tabs : []).filter(isTab).slice(0, 50);
    lastTabs.shown = typeof shown === "string" ? shown : "";
  },
};
/** What the pages are called, where that is not only their number. */
const pageLabels = signal<string[]>([]);
/** The pages follow each other from right to left, as in a manga. */
export const rightToLeft = signal(false);

/** What a page, from 1, is called where that is not its number, or an empty text. */
export const tidyLabel = (page: number) => {
  const label = pageLabels()[page - 1] ?? "";
  return label === `${page}` ? "" : label;
};

/** The page that is called so, from 1, or else the one of that number; `NaN` for neither. */
export function pageNamed(text: string) {
  const name = text.trim().toLowerCase();
  const at = pageLabels().findIndex((label) => label.toLowerCase() === name);
  return name !== "" && at >= 0 ? at + 1 : /^\d+$/.test(name) ? Number(name) : Number.NaN;
}

/** The passwords typed since the reader started, by path, so that going back to a tab does not ask again. Never saved. */
const sessionPasswords = new Map<string, string>();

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

export const readerRefs: { main: ListRef | null; thumbnails: ListRef | null; single: ScrollRef | null;
  /** Scrolls to a place on a page that is shown, unless it is in the window already. */
  reveal?: (page: number, spot: { x: number; y: number }) => void;
} = {
  main: null,
  thumbnails: null,
  single: null,
};
let openGeneration = 0;

/** Horizontal offset of the page in single-page mode, in points: a page being pulled or arriving. */
export const pageShift = createAnimatedValue(0);
/** Where the document is scrolled to, as its scroll view last reported. */
export const scrollOffset = { y: 0, max: 0 };

/** The pages the reader jumped away from, to go back to, and the ones gone back from. */
const history = signal<number[]>([]);
const future = signal<number[]>([]);
export const canGoBack = () => history().length > 0;
export const canGoForward = () => future().length > 0;

export function errorText(error: unknown) {
  return error instanceof Error ? error.message : String(error).replace(/^Error: /, "");
}

function applyMetadata(metadata: DocumentInfo, source: DocumentSource, located: Located | null, ownTypeset: TypesetSettings | null, again = false) {
  const known = recall(metadata.id);
  // A book is found again by its text: its pages are others when it is set in another size.
  const remembered = located && known?.place ? located.page + 1 : known?.page ?? 1;
  const page = Math.max(1, Math.min(metadata.pages.length, source.page?.(metadata) ?? remembered));
  if (located)
    moveNotes(metadata.id, located);
  batch(() => {
    documentId.set(metadata.id);
    // Together with the document, or it would be kept for the one before.
    bookTypeset.set(ownTypeset);
    documentKind.set(metadata.kind ?? "pdf");
    hasForm.set(metadata.form === true);
    hasSource.set(metadata.source === true);
    canHyphenate.set(metadata.hyphens === true);
    isChinese.set(metadata.chinese === true);
    pagePlaces.set(metadata.places ?? []);
    textOrigins.set(metadata.origins ?? []);
    documentPath.set(source.path);
    documentTitle.set(metadata.title);
    pages.set(metadata.pages);
    pageLabels.set(metadata.labels ?? []);
    rightToLeft.set(known?.view?.rightToLeft ?? metadata.rightToLeft ?? false);
    outline.set(metadata.outline);
    outlineMade.set(false);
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
    future.set([]);
    openNotes(metadata.id);
    cropBox.set(null);
    forgetColumns();
    if (known?.part && known.page === page)
      columnPart.set(known.part);
    const tab = { id: metadata.id, path: source.path, title: metadata.title };
    // The same file is the same document, also while its text is set anew, or when it was written anew since its tab was made.
    const same = (other: OpenDocument) => other.path === tab.path || plainId(other.id) === plainId(tab.id);
    const at = openDocuments().findIndex(same);
    openDocuments.set(at < 0 ? [...openDocuments(), tab]
      : openDocuments().map((other, index) => index === at ? tab : other).filter((other) => other === tab || !same(other)));
    closedTabs.set(closedTabs().filter((other) => !same(other)));
    if (sidebarTab() === "search")
      sidebarTab.set("pages");
    documentVersion.update((version) => version + 1);
  });
  scrollOffset.y = 0;
  void findCropBox();
  if (known && known.position > 0)
    restorePosition(known.position, openGeneration);
  // The list stays where the document before this one left it, also where this one starts at its first page.
  setTimeout(() => showThumbnail(false), 50);
  if (page > 1 && !again && !source.page) {
    toast({
      id: "resumed", title: t("已回到上次读到的第 {0} 页", page),
      action: { label: t("从头开始"), onAction: () => goToPage(1) },
    });
  }
  if (metadata.outline.length === 0 && (metadata.kind ?? "pdf") === "pdf")
    void makeOutline(metadata.id);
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
    pagePosition.set(viewMode() === "single" && scrollOffset.max > 0 && columnBox() === null
      ? Math.round(Math.min(1, scrollOffset.y / scrollOffset.max) * 1000) / 1000 : 0);
  }, 250);
}

/**
 * What changes the open document on the native side goes one after the other, each with what
 * it changes here: opening a file while a book is laid out anew would mix up the two.
 */
let turns: Promise<unknown> = Promise.resolve();
function inTurn<T>(work: () => Promise<T>): Promise<T> {
  const turn = turns.then(work, work);
  turns = turn.catch(() => undefined);
  return turn;
}

/** Where a place of the open book and the notes of the book are in its layout. */
async function locate(id: string, position: string) {
  const answer = await Pdf.locate(JSON.stringify({ position, ...notePlaces(id) })).catch(() => "");
  return answer === "" ? null : JSON.parse(answer) as Located;
}

/** Brings notes that came from elsewhere to where their text is in the open book. */
export function settleNotes() {
  return inTurn(async () => {
    const id = documentId();
    const located = id === "" || documentKind() !== "book" ? null : await locate(id, "");
    if (located && id === documentId())
      moveNotes(id, located);
  });
}

/** Goes to a page, or in a book to a place in its text, whatever page that is on in this layout. */
export async function goToPlace(page: number, place = "") {
  const located = place === "" || documentKind() !== "book" ? null : await locate(documentId(), place);
  jumpToPage(located ? located.page + 1 : page);
}

export function openDocument(source: DocumentSource, password = "") {
  const generation = ++openGeneration;
  loading.set(true);
  documentError.set("");
  return inTurn(() => openInTurn(source, password, generation));
}

/** Shows the open document anew, as its file is now. While the file cannot be read, it stays as it is. */
export function reloadDocument(tell = true) {
  const path = documentPath();
  const id = documentId();
  if (id === "" || loading())
    return Promise.resolve();
  const generation = ++openGeneration;
  const open = (password: string) => openFile(path, password, showsText());
  return inTurn(() => openInTurn({ path, open }, "", generation, id, tell));
}

/** `before` is the id of the document whose file was written anew. */
async function openInTurn(source: DocumentSource, password: string, generation: number, before = "", tell = true) {
  try {
    await settle();
    const remembered = password === "" ? sessionPasswords.get(source.path) ?? "" : "";
    const metadata = JSON.parse(await source.open(password || remembered)) as DocumentInfo | { locked: "missing" | "wrong" };
    if (before !== "" && !("locked" in metadata)) {
      const [from, to] = [plainId(before), plainId(metadata.id)];
      renameKnown(from, to);
      // The pages and their text have notes of their own.
      renameNotes(from, to);
      renameNotes(from + AS_TEXT, to + AS_TEXT);
      renameAnswers(from, to);
    }
    // The text of a form is printed and saved with what was filled in, too.
    const answers = "locked" in metadata || !metadata.form && !metadata.id.endsWith(AS_TEXT) ? [] : answersOf(plainId(metadata.id));
    if (answers.length > 0)
      await Pdf.fill(JSON.stringify(answers)).catch(() => undefined);
    const own = "locked" in metadata || metadata.kind !== "book" ? undefined : recall(plainId(metadata.id))?.typeset;
    const ownTypeset = own ? knownTypeset(own) : null;
    if (!("locked" in metadata) && metadata.kind === "book") {
      const laidOut = await tellTypeset(ownTypeset ?? commonTypeset());
      if (laidOut)
        Object.assign(metadata, { pages: laidOut.pages, outline: laidOut.outline, places: laidOut.places, origins: laidOut.origins });
    }
    const located = "locked" in metadata || metadata.kind !== "book" ? null
      : await locate(metadata.id, recall(metadata.id)?.place ?? "");
    if (generation !== openGeneration)
      return;
    if ("locked" in metadata) {
      sessionPasswords.delete(source.path);
      passwordRequest.set({ source, message: metadata.locked === "wrong" && password !== "" ? t("密码不正确，请重新输入") : "" });
      return;
    }
    if (password !== "")
      sessionPasswords.set(source.path, password);
    passwordRequest.set(null);
    applyMetadata(metadata, source, located, ownTypeset, before !== "");
    if (before !== "" && tell)
      toast({ id: "reloaded", title: t("文件有更新，已重新载入"), timeout: 2000 });
  } catch (error) {
    if (generation !== openGeneration || before !== "")
      return;
    const message = errorText(error);
    if (pages().length > 0)
      toast({ id: "open-failed", title: t("无法打开文件"), description: tn(message), kind: "error" });
    else
      documentError.set(message);
  } finally {
    if (generation === openGeneration)
      loading.set(false);
  }
}

/** The page of the PDF the reader came from, and the page of its text that was shown for it. */
let cameFrom = { page: 0, shown: 0 };

/** Sets the text of the open PDF anew, like that of a book, or shows its pages again, at the same place. */
export function toggleText() {
  const path = documentPath();
  if (path === "" || !showsText() && documentKind() !== "pdf")
    return Promise.resolve();
  const at = currentPage() - 1;
  if (showsText()) {
    // A page of the text may hold several pages of the PDF.
    const page = cameFrom.shown === at + 1 ? cameFrom.page : (textOrigins()[at] ?? 0) + 1;
    return openDocument({ path, open: (password) => openFile(path, password), page: () => page });
  }
  return openDocument({
    path, open: (password) => openFile(path, password, true),
    page: ({ origins = [] }) => {
      // The page that begins there, or the last one that begins before.
      const found = origins.findIndex((page) => page >= at);
      const shown = found < 0 ? origins.length : origins[found] === at ? found + 1 : Math.max(1, found);
      cameFrom = { page: at + 1, shown };
      return shown;
    },
  });
}

export function openPdfPath(path: string) {
  return openDocument({ path, open: (password) => openFile(path, password) });
}

/** Opens several files, each in a tab, and shows the first one. */
export async function openPaths(paths: string[]) {
  const files = paths.filter((path) => path !== "");
  for (const path of files.slice(1))
    await openPdfPath(path);
  if (files[0])
    await openPdfPath(files[0]);
}

/** Shows the document of another tab. Its place and layout come back as they were left. */
export function switchDocument(id: string) {
  const target = openDocuments().find((item) => item.id === id);
  if (target && id !== documentId())
    void openPdfPath(target.path);
}

/** To the tab after or before the shown one, around the ends. */
export function cycleDocument(delta: number) {
  const list = openDocuments();
  const at = list.findIndex((item) => item.id === documentId());
  if (at >= 0 && list.length > 1)
    switchDocument(list[(at + delta + list.length) % list.length].id);
}

/** Closes a tab, the shown one by default. The tab beside it takes its place. */
export function closeDocument(id = documentId()) {
  const list = openDocuments();
  const at = list.findIndex((item) => item.id === id);
  if (at < 0)
    return;
  const rest = list.filter((item) => item.id !== id);
  closedTabs.set([{ ...list[at], id: plainId(id) }, ...closedTabs()].slice(0, MOST_CLOSED));
  openDocuments.set(rest);
  if (id !== documentId())
    return;
  void showInstead(id, rest[Math.min(at, rest.length - 1)]);
}

let reopening: Promise<unknown> = Promise.resolve();

/** Opens the tab again that was closed last. Asked several times, it opens that many, one after the other. */
export function reopenClosed() {
  const reopened = reopening.then(async () => {
    const [last, ...rest] = closedTabs();
    if (!last)
      return;
    closedTabs.set(rest);
    await openKnown(last);
  });
  reopening = reopened.catch(() => undefined);
  return reopened;
}

/** Opens the tabs of the last time again, those whose files are still there. Only the shown one is read. */
export async function openLastTabs() {
  const there = await Promise.all(lastTabs.tabs.map(({ path }) => Pdf.exists(path).catch(() => false)));
  const tabs = lastTabs.tabs.filter((_, index) => there[index]);
  // Something else was opened meanwhile.
  if (tabs.length === 0 || loading() || pages().length > 0)
    return tabs.length > 0;
  openDocuments.set(tabs);
  const shown = tabs.find(({ id }) => id === lastTabs.shown) ?? tabs[0];
  await openPdfPath(shown.path);
  if (documentId() === "" && passwordRequest() === null && !loading()) {
    openDocuments.set(tabs.filter((tab) => tab !== shown));
    await showInstead("", openDocuments()[0]);
  }
  return true;
}

/** Shows another tab in place of a closed one. One that cannot be opened goes too, and the next is tried. */
async function showInstead(closed: string, next: OpenDocument | undefined) {
  while (next) {
    const { id } = next;
    await openPdfPath(next.path);
    // It is shown, or the reader is asked for its password, or opened something else meanwhile.
    if (documentId() !== closed || passwordRequest() !== null || loading())
      return;
    openDocuments.update((list) => list.filter((item) => item.id !== id));
    next = openDocuments()[0];
  }
  closeLast();
}

/** The reader gives no password. The tab that was to be shown in place of a closed one is given up as well. */
export function refusePassword() {
  const path = passwordRequest()?.source.path;
  passwordRequest.set(null);
  const id = documentId();
  // At the start the tabs of the last time are there before any of them is shown.
  if (id === "" ? openDocuments().length === 0 : openDocuments().some((item) => item.id === id))
    return;
  openDocuments.update((list) => list.filter((item) => item.path !== path));
  void showInstead(id, openDocuments()[0]);
}

function closeLast() {
  const left = settle();
  ++openGeneration;
  batch(() => {
    pages.set([]);
    outline.set([]);
    documentId.set("");
    bookTypeset.set(null);
    documentKind.set("pdf");
    pagePlaces.set([]);
    textOrigins.set([]);
    documentPath.set("");
    documentTitle.set("UltraReader");
    documentError.set("");
    loading.set(false);
    selection.set(null);
    history.set([]);
    future.set([]);
    openNotes("");
    cropBox.set(null);
    forgetColumns();
    documentVersion.update((version) => version + 1);
  });
  void inTurn(async () => {
    await left;
    await Pdf.close();
  }).catch(() => undefined);
}

/**
 * Sets how books are laid out. The open book is laid out anew, and stays at the words the
 * reader was at; its bookmarks and highlights go where their text is now.
 */
/** Tells the native side which engine to use, and draws the open PDF anew. */
export function applyEngine() {
  return inTurn(async () => {
    await Pdf.engine(rustEngine() ? 1 : 0);
    documentVersion.update((version) => version + 1);
  }).catch(() => undefined);
}

export function setRustEngine(on: boolean) {
  if (on === rustEngine())
    return;
  rustEngine.set(on);
  void applyEngine();
}

export function setTypeset(changes: Partial<TypesetSettings>) {
  (bookTypeset() ? bookTypeset : commonTypeset).set({ ...typeset(), ...changes });
  keepBookTypeset();
  return applyTypeset();
}

/** Lays the open book out in a way of its own from now on, or as all the others are. */
export function setOwnTypeset(on: boolean) {
  bookTypeset.set(on ? { ...typeset() } : null);
  keepBookTypeset();
  return applyTypeset();
}

function keepBookTypeset() {
  const known = recall(plainId());
  if (known)
    void remember({ ...known, typeset: bookTypeset() ?? undefined });
}

/** The settings the native side was told last, as JSON. */
let toldTypeset = "";

/** Tells the native side how the open book is laid out. Returns its new layout, or `null` where that did not change. */
async function tellTypeset(settings: TypesetSettings) {
  const wanted = JSON.stringify(settings);
  if (wanted === toldTypeset)
    return null;
  const answer = await Pdf.typeset(wanted);
  toldTypeset = wanted;
  return answer === "" ? null : JSON.parse(answer) as DocumentInfo;
}

/** Opens a file. A book is laid out at once as it was read before, or as all the others are. */
async function openFile(path: string, password: string, asText = false) {
  const own = library().find((item) => item.path === path)?.typeset;
  const wanted = JSON.stringify(own ? knownTypeset(own) : commonTypeset());
  try {
    const answer = await (asText ? Pdf.openText(path, password, wanted) : Pdf.open(path, password, wanted));
    toldTypeset = wanted;
    return answer;
  } catch (error) {
    // Then the document that stays open is laid out in another way.
    toldTypeset = "";
    throw error;
  }
}

let typesetWaits = false;

/** Tells the typesetter the settings. Changes that come while it works are laid out once, at the end. */
export async function applyTypeset() {
  if (typesetting()) {
    typesetWaits = true;
    return;
  }
  typesetting.set(true);
  try {
    do {
      typesetWaits = false;
      await inTurn(async () => {
        const id = documentId();
        const position = pagePlaces()[currentPage() - 1] ?? "";
        const laidOut = await tellTypeset(typeset());
        if (!laidOut || id === "")
          return;
        const located = await locate(id, position);
        if (located)
          moveNotes(id, located);
        batch(() => {
          pages.set(laidOut.pages);
          outline.set(laidOut.outline);
          pagePlaces.set(laidOut.places ?? []);
          textOrigins.set(laidOut.origins ?? []);
          currentPage.set(Math.max(1, Math.min(laidOut.pages.length, (located?.page ?? 0) + 1)));
          pagePosition.set(0);
          selection.set(null);
          history.set([]);
          future.set([]);
          documentVersion.update((version) => version + 1);
        });
        scrollOffset.y = 0;
        afterLayout.forEach((follow) => follow());
        // The margins are part of the layout.
        void findCropBox();
        setTimeout(() => showThumbnail(false), 50);
      });
    } while (typesetWaits);
  } catch (error) {
    toast({ id: "typeset-failed", title: t("无法重新排版"), description: tn(errorText(error)), kind: "error" });
  } finally {
    typesetting.set(false);
  }
}

/** Opens the books and PDFs among dropped files. */
export function openDropped(uris: string[]) {
  const kinds = new RegExp(`^file:.*\\.(${FILE_TYPES.join("|")})$`, "i");
  const files = uris.filter((candidate) => kinds.test(candidate));
  if (files.length > 0)
    void openPaths(files.map((uri) => decodeURIComponent(uri.replace(/^file:\/\/[^/]*/, ""))));
  else
    toast({ id: "open-failed", title: t("请拖入电子书或 PDF 文件"), kind: "warning" });
}

export async function pickPdf() {
  try {
    const path = await Pdf.pick(t("打开文件"), t("电子书和 PDF"));
    if (path !== "")
      await openPdfPath(path);
  } catch (error) {
    toast({ id: "open-failed", title: t("无法显示文件选择窗口"), description: tn(errorText(error)), kind: "error" });
  }
}

/** Opens a document that was read before. */
export async function openKnown({ path, title }: Pick<KnownDocument, "path" | "title">) {
  if (await Pdf.exists(path))
    return openPdfPath(path);
  toast({
    id: "open-failed", title: t("找不到“{0}”", title),
    description: t("文件可能已移动或删除。重新选择后，会回到上次读到的位置。"), kind: "warning",
    action: { label: t("重新选择…"), onAction: () => void pickPdf() },
  });
}

/** Brings the small picture of the current page to the middle of the sidebar. */
function showThumbnail(animated: boolean) {
  if (currentPage() <= pages().length)
    readerRefs.thumbnails?.scrollToIndex({ index: currentPage() - 1, viewPosition: 0.5, animated });
}

export function goToPage(page: number) {
  if (!pages().length || !Number.isFinite(page))
    return;
  const target = Math.max(1, Math.min(pages().length, Math.round(page)));
  const spread = spreadIndexOf(target);
  const way = spread - spreadIndexOf(currentPage());
  const direction = Math.sign(way);
  // To slide past a hundred pages would mean to draw them all.
  const animated = Math.abs(way) <= 3 && !reduceMotion();
  if (target !== currentPage()) {
    columnPart.set(0);
    columnTarget = null;
  }
  currentPage.set(target);
  showThumbnail(animated);
  if (direction === 0) {
    pageShift.set(0);
    return;
  }
  selection.set(null);
  if (viewMode() === "single") {
    if (reduceMotion()) {
      pageShift.set(0);
    } else {
      pageShift.set((rightToLeft() ? -direction : direction) * 48);
      void pageShift.timing(0, { duration: 180, easing: "easeOut" });
    }
    scrollOffset.y = 0;
    clearTimeout(positionTimer);
    pagePosition.set(0);
    readerRefs.single?.scrollTo({ x: 0, y: 0, animated: false });
  } else {
    readerRefs.main?.scrollToIndex({ index: spread, animated });
  }
}

/** Goes to a page somewhere else in the document, and remembers the way back. */
export function jumpToPage(page: number) {
  const from = currentPage();
  goToPage(page);
  if (currentPage() !== from) {
    history.set([...history().slice(-49), from]);
    future.set([]);
  }
}

/** Goes to a place on a page (0..1), remembers the way back, and brings the place into the window. */
export function jumpToSpot(page: number, spot?: { x: number; y: number }) {
  jumpToPage(page + 1);
  if (!spot)
    return;
  showPart(page, { ...spot, width: 0, height: 0.01 });
  revealSoon(page, spot);
}

export function goBack() {
  const last = history().at(-1);
  if (last === undefined)
    return;
  history.set(history().slice(0, -1));
  future.set([...future(), currentPage()]);
  goToPage(last);
}

/** To the page that `goBack` left. */
export function goForward() {
  const next = future().at(-1);
  if (next === undefined)
    return;
  future.set(future().slice(0, -1));
  history.set([...history(), currentPage()]);
  goToPage(next);
}

/** What a bookmark of a page is called: the heading the page is under, or its number. */
export function bookmarkTitle(page: number) {
  const heading = outline().filter((item) => item.page >= 0 && item.page <= page).at(-1);
  return heading?.title.trim() || t("第 {0} 页", page + 1);
}

export function toggleCurrentBookmark() {
  if (pages().length === 0)
    return;
  const page = currentPage() - 1;
  const added = toggleBookmark(page, bookmarkTitle(page), pagePlaces()[page] ?? "");
  toast({ id: "bookmark", title: added ? t("已为第 {0} 页添加书签", page + 1) : t("已移除第 {0} 页的书签", page + 1), timeout: 1500 });
}

/** Turns `delta` screens: two pages at a time where two are shown. */
export function changePage(delta: number) {
  const target = Math.max(0, Math.min(spreads().length - 1, spreadIndexOf(currentPage()) + delta));
  const spread = spreads()[target];
  if (spread && target !== spreadIndexOf(currentPage()))
    goToPage(spread[0] + 1);
}

/** Goes to the next column where pages are read by columns, else to the next page. Tells whether there was one. */
export function turnOn(direction: 1 | -1) {
  if (hasPart(direction)) {
    columnPart.set(Math.min(columnPart(), partsHere().length - 1) + direction);
    scrollOffset.y = 0;
    readerRefs.single?.scrollTo({ x: 0, y: 0, animated: false });
    return true;
  }
  const before = currentPage();
  changePage(direction);
  if (currentPage() === before)
    return false;
  // Back is to the last column of the page before.
  if (direction < 0 && readsColumns())
    columnPart.set(Number.MAX_SAFE_INTEGER);
  return true;
}

/** Turns to the page that lies on this side of the shown one: 1 is the right. */
export const turnToSide = (side: 1 | -1) => changePage(rightToLeft() ? -side : side);

/** Reads on: scrolls while there is more of the page, then turns it. `share` is of the window's height. */
export function readOn(direction: 1 | -1, share = 0.9) {
  const room = direction > 0 ? scrollOffset.max - scrollOffset.y : scrollOffset.y;
  if (room > 1)
    scrollDocument(direction * readerSize().height * share);
  else if (viewMode() === "single")
    turnOn(direction);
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
  sendCameraTurn(angle);
}

export function resetScreenRotation() {
  screenRotation.set(0);
  sendCameraTurn(0);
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
  const { paper, night } = likedColors();
  pageColors.update((colors) => colors === "original" ? paper : colors === "dark" || colors === "black" ? "original" : night);
}

/** The places of a spread: a page alone beside an empty place, as in a book, is `null` there. */
export function spreadPlaces(spread: number[]): (number | null)[] {
  const places = spread.length !== 1 || pageLayout() === "single" || pages().length < 2 ? spread
    : spread[0] === 0 ? [null, 0] : [spread[0], null];
  return rightToLeft() ? [...places].reverse() : places;
}

/** How much larger than the window a page may be to still be shown whole. */
const WHOLE_PAGE = 1.15;

/** The size of a page on the screen. `spread` holds the pages that have to fit beside each other. */
/** The width, or below a narrow window the height, that a second view of the document takes. */
export const besideSpace = signal(0);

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
  const previewVisible = showSidebar() && !presenting();
  const bar = speech() !== "off" ? SPEECH_BAR_HEIGHT : autoRead() !== "off" ? BAR_HEIGHT : 0;
  if (presenting()) {
    const scale = Math.min((viewportWidth - gaps) / spreadWidth, (viewportHeight - 32 - bar) / spreadHeight);
    return { width: Math.round(width * scale), height: Math.round(height * scale) };
  }
  const availableWidth = Math.max(1, viewportWidth - 48 - gaps -
    (bottomThumbnails ? 0 : besideSpace()) - (previewVisible && !bottomThumbnails ? sidebarSize() : 0));
  const availableHeight = Math.max(1, viewportHeight - 48 -
    (bounds ? 56 : 0) - (openDocuments().length > 1 ? TABS_HEIGHT : 0) - (showStatus() ? STATUS_HEIGHT : 0) - bar - (bottomThumbnails ? besideSpace() : 0) - (previewVisible && bottomThumbnails ? 180 : 0));
  const horizontal = availableWidth / spreadWidth;
  if (columnBox()) {
    // A narrow column in a wide window would have letters for a poster.
    const scale = Math.min(horizontal, COLUMN_SCALE) * zoom();
    return { width: Math.round(width * scale), height: Math.round(height * scale) };
  }
  const vertical = availableHeight / spreadHeight;
  // Half a window is too narrow for more than the width of a page.
  const beside = fitMode() === "auto" && besideSpace() > 0;
  const scale = (fitMode() === "width" || beside ? horizontal
    : fitMode() === "height" ? vertical
    : fitMode() === "page" ? Math.min(horizontal, vertical)
    // The page of a book is made for the window: it is seen whole, as the page of a book in the hand is.
    : documentKind() === "book" ? Math.min(horizontal, vertical)
    // Without the thumbnails a page takes the width, unless it then lacks only a strip of its height.
    : previewVisible || Math.max(horizontal, vertical) <= Math.min(horizontal, vertical) * WHOLE_PAGE ? Math.min(horizontal, vertical)
    : Math.max(horizontal, vertical)) * zoom();
  return { width: Math.round(width * scale), height: Math.round(height * scale) };
}
