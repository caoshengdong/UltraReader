import { t, tr } from "./i18n";
import { signal, Storage } from "nsh";
import type { Located, PageRect, SelectedPart } from "./types";

const STORAGE_KEY = "notes";

export const HIGHLIGHT_COLORS = ["yellow", "green", "pink", "blue"] as const;
export type HighlightColor = typeof HIGHLIGHT_COLORS[number];
export const HIGHLIGHT_NAMES: Record<HighlightColor, string> = { yellow: tr("黄色"), green: tr("绿色"), pink: tr("粉色"), blue: tr("蓝色") };
/** Over the page, where the text has to stay readable, and as a swatch. */
export const HIGHLIGHT_PAINT: Record<HighlightColor, { mark: string; swatch: string }> = {
  yellow: { mark: "#ffd60a66", swatch: "#ffd60a" },
  green: { mark: "#30d15866", swatch: "#30d158" },
  pink: { mark: "#ff375f55", swatch: "#ff375f" },
  blue: { mark: "#0a84ff55", swatch: "#0a84ff" },
};

export interface Bookmark {
  /** From 0. */
  page: number;
  title: string;
  createdAt: number;
  /** In a book: the place in the text, which finds the page again when the book is laid out anew. */
  place?: string;
}

/** Marked text. It is kept beside the document, not written into its file. */
export interface Highlight {
  id: string;
  /** From 0. */
  page: number;
  rects: PageRect[];
  text: string;
  color: HighlightColor;
  /** What the reader wrote about it, or an empty text. */
  note: string;
  createdAt: number;
  /** In a book: where the marked text starts and ends, whatever the layout. */
  from?: string;
  to?: string;
}

/** What the reader added to a document. */
export interface DocumentNotes {
  bookmarks: Bookmark[];
  highlights: Highlight[];
  /** The white margins are cut off. */
  crop: boolean;
}

const EMPTY: DocumentNotes = { bookmarks: [], highlights: [], crop: false };
/** By `DocumentInfo.id`. */
let all: Record<string, DocumentNotes> = {};
let openId = "";

/** The notes of the open document. */
export const notes = signal<DocumentNotes>(EMPTY);
/** The color of the next highlight: the one used last. */
export const highlightColor = signal<HighlightColor>("yellow");

const isRect = (rect: PageRect | null) => typeof rect === "object" && rect !== null &&
  [rect.x, rect.y, rect.width, rect.height].every((value) => Number.isFinite(value));

function complete(value: Partial<DocumentNotes> | null): DocumentNotes {
  const bookmarks = Array.isArray(value?.bookmarks) ? value.bookmarks : [];
  const highlights = Array.isArray(value?.highlights) ? value.highlights : [];
  return {
    bookmarks: bookmarks.filter((item) => Number.isInteger(item?.page) && item.page >= 0 && typeof item.title === "string")
      .map((item) => ({
        page: item.page, title: item.title, createdAt: Number(item.createdAt) || 0,
        ...(typeof item.place === "string" ? { place: item.place } : {}),
      })),
    highlights: highlights.filter((item) => typeof item?.id === "string" && Number.isInteger(item.page) && item.page >= 0 &&
      Array.isArray(item.rects) && item.rects.every(isRect) && typeof item.text === "string")
      .map((item) => ({
        id: item.id, page: item.page, rects: item.rects, text: item.text,
        color: HIGHLIGHT_COLORS.includes(item.color) ? item.color : "yellow",
        note: typeof item.note === "string" ? item.note : "", createdAt: Number(item.createdAt) || 0,
        ...(typeof item.from === "string" && typeof item.to === "string" ? { from: item.from, to: item.to } : {}),
      })),
    crop: value?.crop === true,
  };
}

export async function loadNotes() {
  try {
    const saved: unknown = JSON.parse(await Storage.getItem(STORAGE_KEY) ?? "{}");
    if (typeof saved === "object" && saved !== null && !Array.isArray(saved))
      all = Object.fromEntries(Object.entries(saved).map(([id, value]) => [id, complete(value as Partial<DocumentNotes>)]));
  } catch {
    // Unreadable notes are the same as none. They are not overwritten until the reader adds one.
  }
  notes.set(all[openId] ?? EMPTY);
}

/** Shows the notes of the document that was opened. */
export function openNotes(id: string) {
  openId = id;
  notes.set(all[id] ?? EMPTY);
}

function change(next: DocumentNotes) {
  if (openId === "")
    return;
  notes.set(next);
  const empty = next.bookmarks.length === 0 && next.highlights.length === 0 && !next.crop;
  all = { ...all };
  if (empty)
    delete all[openId];
  else
    all[openId] = next;
  void Storage.setItem(STORAGE_KEY, JSON.stringify(all)).catch(() => undefined);
}

export const bookmarkOn = (page: number) => notes().bookmarks.find((item) => item.page === page);

/** Adds a bookmark to a page, or takes the page's bookmark away. Returns whether the page has one now. */
export function toggleBookmark(page: number, title: string, place = "") {
  const { bookmarks } = notes();
  const had = bookmarks.some((item) => item.page === page);
  const added: Bookmark = { page, title, createdAt: Date.now(), ...(place === "" ? {} : { place }) };
  change({
    ...notes(),
    bookmarks: had ? bookmarks.filter((item) => item.page !== page) : [...bookmarks, added].sort((a, b) => a.page - b.page),
  });
  return !had;
}

export function renameBookmark(page: number, title: string) {
  change({ ...notes(), bookmarks: notes().bookmarks.map((item) => item.page === page ? { ...item, title } : item) });
}

export const highlightsOn = (page: number) => notes().highlights.filter((item) => item.page === page);

/** Marks text. `parts` are its rectangles on each of its pages. Returns the first highlight. */
export function addHighlight(parts: SelectedPart[], text: string, color: HighlightColor) {
  const now = Date.now();
  const added = parts.filter(({ rects }) => rects.length > 0).map(({ page, rects, from, to }, index): Highlight => ({
    id: `${now.toString(36)}-${index}-${Math.random().toString(36).slice(2, 8)}`,
    // The text is told once, with the first part.
    page, rects, text: index === 0 ? text : "", color, note: "", createdAt: now,
    ...(from !== undefined && to !== undefined ? { from, to } : {}),
  }));
  if (added.length === 0)
    return undefined;
  highlightColor.set(color);
  change({
    ...notes(),
    highlights: [...notes().highlights, ...added].sort((a, b) => a.page - b.page || a.rects[0].y - b.rects[0].y),
  });
  return added[0];
}

export function updateHighlight(id: string, changes: Partial<Pick<Highlight, "color" | "note">>) {
  if (changes.color)
    highlightColor.set(changes.color);
  change({ ...notes(), highlights: notes().highlights.map((item) => item.id === id ? { ...item, ...changes } : item) });
}

/** Removes a highlight, with the parts of it on other pages. */
export function removeHighlight(id: string) {
  const target = notes().highlights.find((item) => item.id === id);
  if (target)
    change({ ...notes(), highlights: notes().highlights.filter((item) => item.createdAt !== target.createdAt) });
}

/** The places of a book's notes in its text, for finding them in a new layout. */
export function notePlaces(id: string) {
  const { bookmarks, highlights } = all[id] ?? EMPTY;
  return {
    bookmarks: bookmarks.map((item) => item.place ?? ""),
    highlights: highlights.map((item) => [item.from ?? "", item.to ?? ""]),
  };
}

/**
 * Puts the notes of a book where their text is now. `located` answers `notePlaces(id)`, one
 * entry for each note. A note without a place stays on its page. Nothing is saved: the places
 * are what is kept, and the pages follow from them every time the book is opened.
 */
export function moveNotes(id: string, located: Located) {
  const before = all[id];
  if (!before)
    return;
  const taken = new Set<number>();
  const bookmarks = before.bookmarks
    .map((item, index) => item.place === undefined ? item : { ...item, page: located.bookmarks[index] ?? item.page })
    // Two bookmarks may come to stand on one page: the page keeps one.
    .filter((item) => !taken.has(item.page) && taken.add(item.page))
    .sort((a, b) => a.page - b.page);
  const moved = new Set<string>();
  const highlights = before.highlights.flatMap((item, index): Highlight[] => {
    const parts = (located.highlights[index] ?? []).filter(({ rects }) => rects.length > 0);
    if (item.from === undefined || parts.length === 0)
      return [item];
    // The parts that an earlier layout cut this text into come back as one, and are cut anew.
    const text = `${item.createdAt} ${item.from} ${item.to}`;
    if (moved.has(text))
      return [];
    moved.add(text);
    // The text may now run over a page break: the first part keeps what was written about it.
    return parts.map((part, at) => at === 0 ? { ...item, ...part }
      : { ...item, ...part, id: `${item.id}+${at}`, text: "", note: "" });
  }).sort((a, b) => a.page - b.page || a.rects[0].y - b.rects[0].y);
  all = { ...all, [id]: { ...before, bookmarks, highlights } };
  if (openId === id)
    notes.set(all[id]);
}

export function setCrop(crop: boolean) {
  change({ ...notes(), crop });
}

/** The bookmarks and highlights as Markdown, to paste somewhere else. */
export function notesAsMarkdown(title: string) {
  const { bookmarks, highlights } = notes();
  const lines = [`# ${title}`];
  if (bookmarks.length > 0)
    lines.push("", t("## 书签"), "", ...bookmarks.map((item) => t("- 第 {0} 页：{1}", item.page + 1, item.title)));
  const marked = highlights.filter((item) => item.text !== "");
  if (marked.length > 0) {
    lines.push("", t("## 高亮"));
    for (const item of marked) {
      lines.push("", `> ${item.text.replace(/\s+/g, " ").trim()}`, "", t("— 第 {0} 页", item.page + 1));
      if (item.note !== "")
        lines.push("", item.note);
    }
  }
  return `${lines.join("\n")}\n`;
}
