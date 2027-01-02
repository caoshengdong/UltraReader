import { batch, colorScheme, computed, createAnimatedValue, Picker, pixelRatio, safeArea, signal, Storage, untracked, windowSize } from "nsh";
import { toast } from "nsh-omarchy";
import { Pdf } from "ultra-reader-native";
import { language, t, tn } from "./i18n";
import { keepRecord } from "./keep";
import { library, recall, remember } from "./library";
import { moveNotes, notePlaces, openNotes } from "./notes";
import { PAPER } from "./types";
import { base64 } from "./voices";
import type { DocumentInfo, DocumentKind, Located, OutlineItem, PageColors, PageInfo } from "./types";

/** What the app of a phone knows and does. It shares the records and the reading core with the computer's, but none of its windows. */

/** The kinds of files the reader takes in. */
export const FILE_TYPES = ["pdf", "epub", "fb2", "fbz", "mobi", "azw", "azw3", "prc", "txt", "cbz", "cbt", "html", "xhtml", "md", "docx", "odt"];
const SETTINGS_KEY = "phone";
export const FOOTER_HEIGHT = 26;

export interface PhoneBook {
  path: string;
  name: string;
  changed: number;
  id: string;
  title: string;
  author: string;
  cover: string;
}

/** How books are set here. Sizes are in points of the screen. */
export interface PhoneSettings {
  fontSize: number;
  lineHeight: number;
  family: "serif" | "sans";
  /** `auto` is white by day and dark by night. */
  paper: "auto" | "sepia" | "dark";
  /** How the books are sorted. */
  order: "read" | "added" | "title" | "author";
}

export const FONT_SIZES = [14, 15, 16, 17, 18, 19, 20, 22, 24, 27, 30, 34];
export const LINE_HEIGHTS = [1.4, 1.6, 1.85];
export const settings = signal<PhoneSettings>({ fontSize: 19, lineHeight: 1.6, family: "serif", paper: "auto", order: "read" });

/** Which part of the first screen is shown: the books, the notes or the settings. */
export const homeTab = signal(0);
export const books = signal<PhoneBook[]>([]);
export const taking = signal(false);
export const opening = signal("");

export const documentId = signal("");
export const documentTitle = signal("");
export const documentKind = signal<DocumentKind>("pdf");
/** The text of a PDF is set anew for the screen. */
export const asText = signal(false);
export const pages = signal<PageInfo[]>([]);
export const outline = signal<OutlineItem[]>([]);
/** From 0. */
export const page = signal(0);
/** Changes when the pages are other ones. */
export const version = signal(0);
export const rightToLeft = signal(false);
export const barsShown = signal(false);
export type Panel = "" | "contents" | "type" | "search" | "note" | "listen" | "voices" | "knowledge" | "model" | "commons" | "settings" | "look" | "server" | "sync";
export const panel = signal<Panel>("");
let cameBy: Panel = "";
/** Shows a panel that the one shown leads to. `leavePanel` goes back there. */
export function openPanel(next: Panel) {
  cameBy = panel();
  panel.set(next);
}
export function leavePanel() {
  const back = cameBy;
  cameBy = "";
  panel.set(back);
}
/** The page the reader jumped away from, or -1. */
export const cameFrom = signal(-1);
/** Called once another page is read, or the same one in another layout (`anew`). */
export const afterTurn: ((anew: boolean) => void)[] = [];
/** Called before the open book is closed or another one takes its place. */
export const beforeLeaving: (() => void)[] = [];
/** How far the row of pages is moved. */
export const track = createAnimatedValue(0);

let folder = "";
let path = "";
let places: string[] = [];
/** The place that is read. A layout begins its page with it or shortly before it, and the next layout has to look for it again, not for the beginning of that page: else every turn of the screen would lead further back. */
let reading = "";
/** The page of the PDF that each page of its text begins on. */
let origins: number[] = [];

/** The place of a page on the screen: under what the system shows at the top, over the number of the page. */
export const pageArea = computed(() => {
  const { width, height } = windowSize();
  const { top, bottom, left, right } = safeArea();
  return { left, stride: width, width: Math.floor(width - left - right), height: Math.max(200, Math.floor(height - top - Math.max(bottom, 12) - FOOTER_HEIGHT)), top };
});

export const paper = (): Exclude<PageColors, "own"> => {
  const chosen = settings().paper;
  return chosen === "auto" ? colorScheme() === "dark" ? "dark" : "original" : chosen;
};
export const paperNumber = () => ({ original: 0, sepia: 1, dark: 2, green: 3, gray: 4, black: 5 })[paper()];
export const paperColor = () => PAPER[paper()];

const typeset = () => {
  const { width, height } = pageArea();
  const { fontSize, lineHeight, family } = settings();
  return JSON.stringify({ pageWidth: width, pageHeight: height, margin: 24, fontSize, lineHeight, family, font: "", justify: true });
};

const errorText = (error: unknown) => tn(error instanceof Error ? error.message : String(error));

export async function loadPhone() {
  try {
    const saved = JSON.parse(await Storage.getItem(SETTINGS_KEY) ?? "{}") as Partial<PhoneSettings>;
    settings.update((now) => ({
      fontSize: FONT_SIZES.includes(saved.fontSize ?? 0) ? saved.fontSize! : now.fontSize,
      lineHeight: LINE_HEIGHTS.includes(saved.lineHeight ?? 0) ? saved.lineHeight! : now.lineHeight,
      family: saved.family === "sans" ? "sans" : "serif",
      paper: saved.paper === "sepia" || saved.paper === "dark" ? saved.paper : "auto",
      order: saved.order === "added" || saved.order === "title" || saved.order === "author" ? saved.order : "read",
    }));
  } catch {
    // Then the usual settings stay.
  }
  await lookThrough();
}

/** Reads which books are there. The folder has another path after each update of the app: only names are kept. */
export async function lookThrough() {
  folder = await Pdf.ownFolder();
  const found = JSON.parse(await Pdf.scan(folder)) as { path: string; name: string; changed: number }[];
  const known = new Map(books().map((book) => [book.path, book]));
  books.set(found.map((file) => {
    const before = known.get(file.path);
    return before?.changed === file.changed ? before : { ...file, id: "", title: file.name, author: "", cover: "" };
  }));
  for (const { path: file, changed } of books().filter(({ id }) => id === "")) {
    const about = await Pdf.cover(file).then((text) => JSON.parse(text) as Partial<PhoneBook>, () => ({} as Partial<PhoneBook>));
    books.update((all) => all.map((book) => book.path === file && book.changed === changed
      ? { ...book, id: about.id ?? "", title: about.title || book.name, author: about.author ?? "", cover: about.cover ?? "" } : book));
  }
}

/** When each book was read last. */
const readTimes = computed(() => new Map(library().map((item) => [item.id, item.readAt])));
const lastRead = ({ id }: PhoneBook) => Math.max(readTimes().get(id) ?? 0, readTimes().get(`${id}~text`) ?? 0);

/** The books, the one read last first. */
export const ordered = computed(() => [...books()].sort((a, b) => lastRead(b) - lastRead(a) || b.changed - a.changed));

/** The books that have the words in their title or author, in the order that was chosen. */
export function chosen(words: string, order: PhoneSettings["order"]) {
  const wanted = words.toLowerCase().split(/\s+/).filter(Boolean);
  const found = ordered().filter(({ title, author, name }) => wanted.every((word) => `${title}\n${author}\n${name}`.toLowerCase().includes(word)));
  const by = (text: (book: PhoneBook) => string) => found.sort((a, b) => Number(text(a) === "") - Number(text(b) === "") || text(a).localeCompare(text(b), language(), { numeric: true }));
  return order === "title" ? by(({ title }) => title) : order === "author" ? by(({ author }) => author)
    : order === "added" ? found.sort((a, b) => b.changed - a.changed) : found;
}

/** Deletes the file of a book. What was read and written about it is kept, for the day it comes back. */
export async function removeBook(book: PhoneBook) {
  try {
    await Pdf.removeBook(folder, book.path);
    books.update((all) => all.filter(({ path: other }) => other !== book.path));
  } catch (error) {
    toast({ id: "remove", title: t("无法删除这本书"), description: errorText(error), kind: "error" });
  }
}

/** How much of a book was read, 0..1, or -1 for one never opened. */
export function progressOf({ id }: PhoneBook) {
  const [own, text] = [recall(id), recall(`${id}~text`)];
  const item = (text?.readAt ?? 0) > (own?.readAt ?? 0) ? text : own;
  return id !== "" && item && item.pageCount > 0 ? item.pageCount === 1 ? 1 : (item.page - 1) / (item.pageCount - 1) : -1;
}

/** Shows the system's picker and copies what is chosen into the folder of the app. */
export async function takeIn() {
  if (taking())
    return;
  taking.set(true);
  try {
    const picked = await Picker.pickFiles({ multiple: true, filters: [{ name: t("电子书和 PDF"), extensions: FILE_TYPES }] });
    for (const { file, name } of picked) {
      const dot = name.lastIndexOf(".");
      if (!file || dot < 1)
        throw new Error("无法读取这个文件");
      await Pdf.keepBook(folder, name.slice(0, dot), name.slice(dot + 1).toLowerCase(), base64(new Uint8Array(await file.arrayBuffer())));
    }
    if (picked.length > 0)
      await lookThrough();
  } catch (error) {
    toast({ id: "take-in", title: t("无法打开文件"), description: errorText(error), kind: "error" });
  } finally {
    taking.set(false);
  }
}

function show(info: DocumentInfo, at: number) {
  batch(() => {
    documentId.set(info.id);
    documentTitle.set(info.title);
    documentKind.set(info.kind ?? "pdf");
    asText.set((info.origins?.length ?? 0) > 0);
    pages.set(info.pages);
    outline.set(info.outline);
    rightToLeft.set(info.rightToLeft === true);
    page.set(Math.max(0, Math.min(info.pages.length - 1, at)));
    version.update((number) => number + 1);
    places = info.places ?? [];
    origins = info.origins ?? [];
    track.set(restOf(page()));
    afterTurn.forEach((then) => then(true));
  });
}

/** The cover of the open book, or an empty text. */
export const coverOf = () => books().find((book) => book.path === path)?.cover ?? "";
export const authorOf = () => books().find((book) => book.path === path)?.author ?? "";

/** The page a place in the text of the open book is on now. The notes of the book are put where their text is. */
export async function pageOf(id: string, place: string) {
  const answer = await Pdf.locate(JSON.stringify({ position: place, ...notePlaces(id) })).catch(() => "");
  if (answer === "")
    return null;
  const located = JSON.parse(answer) as Located;
  moveNotes(id, located);
  return place === "" ? null : located.page;
}

/** Where the pages set anew come to that page of the document: `origins` tells for each of them the page its text begins on. */
export function firstFrom(origins: number[], page: number) {
  const found = origins.findIndex((origin) => origin >= page);
  if (found < 0)
    return origins.length - 1;
  // A short page may begin and end within one that began with the page before it.
  return origins[found] === page ? found : Math.max(0, found - 1);
}

/** Where in a book to begin: a page of the document, or for a note a page and the place in the text it is at. */
export interface Start {
  page: number;
  place?: string;
}

/** Opens a book where it was left, or at `from`. `text` shows a PDF with its text set anew. */
export async function open(book: Pick<PhoneBook, "path">, text?: boolean, from?: Start) {
  if (opening() !== "")
    return;
  opening.set(book.path);
  beforeLeaving.forEach((then) => then());
  try {
    const id = books().find(({ path: other }) => other === book.path)?.id ?? "";
    const wanted = text ?? (recall(`${id}~text`)?.readAt ?? 0) > (recall(id)?.readAt ?? 0);
    const info = JSON.parse(await (wanted ? Pdf.openText : Pdf.open)(book.path, "", typeset())) as DocumentInfo;
    path = book.path;
    const known = recall(info.id);
    const place = from ? from.place ?? "" : known?.place ?? "";
    const found = await pageOf(info.id, place);
    // The pages of a PDF set anew are other ones than those of the document.
    const begins = from && (from.place === undefined && info.origins?.length ? firstFrom(info.origins, from.page) : from.page);
    openNotes(info.id);
    show(info, found ?? begins ?? (known ? known.page - 1 : 0));
    reading = (found !== null && place) || (places[page()] ?? "");
    batch(() => {
      barsShown.set(false);
      cameFrom.set(-1);
    });
    keep();
  } catch (error) {
    toast({ id: "open", title: t("无法打开文件"), description: errorText(error), kind: "error" });
  } finally {
    opening.set("");
  }
}

/** Changes between the pages of a PDF as they are and its text set for the screen, at the same place. */
export function toggleText() {
  panel.set("");
  void open({ path }, !asText(), { page: asText() ? origins[page()] ?? 0 : page() });
}

export async function close() {
  beforeLeaving.forEach((then) => then());
  keep();
  batch(() => {
    documentId.set("");
    pages.set([]);
    barsShown.set(false);
    panel.set("");
    cameFrom.set(-1);
  });
  openNotes("");
  await Pdf.close().catch(() => undefined);
}

let keeping: ReturnType<typeof setTimeout> | undefined;
/** Remembers where the reader is. */
export function keep() {
  clearTimeout(keeping);
  if (documentId() === "")
    return;
  const now = Date.now();
  void remember({
    ...recall(documentId()), id: documentId(), title: documentTitle(), path: "", page: page() + 1, pageCount: pages().length,
    zoom: 1, rotation: 0, position: 0, readAt: now, placeAt: now, place: reading || undefined,
  });
}

/** Where the row of pages stands while a page is shown. */
export const restOf = (index: number) => (rightToLeft() ? 1 : -1) * index * pageArea().stride;

export function goTo(index: number, animated = false) {
  const next = Math.max(0, Math.min(pages().length - 1, index));
  if (next !== page())
    batch(() => {
      reading = places[next] ?? "";
      page.set(next);
      afterTurn.forEach((then) => then(false));
    });
  if (animated)
    void track.spring(restOf(next), { stiffness: 320, damping: 36 });
  else
    track.set(restOf(next));
  clearTimeout(keeping);
  keeping = setTimeout(keep, 800);
}

/** Goes to a page that does not follow this one. There is a way back. */
export function jump(index: number) {
  const from = page();
  goTo(index);
  if (page() !== from)
    cameFrom.set(from);
}

export function jumpBack() {
  const back = cameFrom();
  cameFrom.set(-1);
  if (back >= 0)
    goTo(back);
}

/** What the page that is read is called: the heading it is under, or its number. */
export function pageTitle(index = page()) {
  const heading = outline().filter((item) => item.page >= 0 && item.page <= index).at(-1);
  return heading?.title.trim() || t("第 {0} 页", index + 1);
}
/** The page of the PDF that a page of its text begins on. */
export const originOf = (index: number) => origins[index] ?? index;
export const placeOf = (index: number) => places[index] ?? "";

export const turn = (direction: 1 | -1) => goTo(page() + direction, true);

/** A drag of the pages ended: far or fast enough, it turns the page. */
export function settle(moved: number, velocity: number) {
  const ahead = (rightToLeft() ? 1 : -1) * moved;
  const speed = (rightToLeft() ? 1 : -1) * velocity;
  const turned = ahead > 0 && speed > -80 && (ahead > pageArea().stride * 0.3 || speed > 350) ? 1
    : ahead < 0 && speed < 80 && (ahead < -pageArea().stride * 0.3 || speed < -350) ? -1 : 0;
  goTo(page() + turned, true);
}

let laying = false;
let layAgain = false;
/** Lays the open book out anew, for other settings or another size of the screen, and stays at its place. */
export async function layOut() {
  if (untracked(documentId) === "" || (untracked(documentKind) === "pdf" && !untracked(asText)))
    return track.set(untracked(() => restOf(page())));
  if (laying) {
    layAgain = true;
    return;
  }
  laying = true;
  try {
    do {
      layAgain = false;
      const place = reading;
      const answer = await Pdf.typeset(untracked(typeset));
      const id = documentId();
      if (answer !== "" && id !== "") {
        const found = await pageOf(id, place);
        if (id !== documentId())
          return;
        cameFrom.set(-1);
        // The answer tells of the layout alone: it is still the same book.
        show({
          ...JSON.parse(answer) as DocumentInfo, id, title: documentTitle(), kind: documentKind(), rightToLeft: rightToLeft(),
        }, found ?? 0);
      }
    } while (layAgain);
  } catch (error) {
    toast({ id: "typeset", title: t("无法重新排版"), description: errorText(error), kind: "error" });
  } finally {
    laying = false;
  }
}

export function change(changes: Partial<PhoneSettings>) {
  settings.set({ ...settings(), ...changes });
  void keepRecord(SETTINGS_KEY, settings());
  if ("fontSize" in changes || "lineHeight" in changes || "family" in changes)
    void layOut();
}

export { pixelRatio };
