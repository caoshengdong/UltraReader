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

/** How text is marked: with a color over it, a line under it or one through it. */
export const HIGHLIGHT_STYLES = ["mark", "underline", "strike"] as const;
export type HighlightStyle = typeof HIGHLIGHT_STYLES[number];
export const STYLE_NAMES: Record<HighlightStyle, string> = { mark: tr("底色"), underline: tr("下划线"), strike: tr("删除线") };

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
  style: HighlightStyle;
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
/** Likewise how the next text is marked. */
export const highlightStyle = signal<HighlightStyle>("mark");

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
        style: HIGHLIGHT_STYLES.includes(item.style) ? item.style : "mark",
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
export function addHighlight(parts: SelectedPart[], text: string, color: HighlightColor, style: HighlightStyle = highlightStyle()) {
  const now = Date.now();
  const added = parts.filter(({ rects }) => rects.length > 0).map(({ page, rects, from, to }, index): Highlight => ({
    id: `${now.toString(36)}-${index}-${Math.random().toString(36).slice(2, 8)}`,
    // The text is told once, with the first part.
    page, rects, text: index === 0 ? text : "", color, style, note: "", createdAt: now,
    ...(from !== undefined && to !== undefined ? { from, to } : {}),
  }));
  if (added.length === 0)
    return undefined;
  highlightColor.set(color);
  highlightStyle.set(style);
  change({
    ...notes(),
    highlights: [...notes().highlights, ...added].sort((a, b) => a.page - b.page || a.rects[0].y - b.rects[0].y),
  });
  return added[0];
}

export function updateHighlight(id: string, changes: Partial<Pick<Highlight, "color" | "note" | "style">>) {
  if (changes.color)
    highlightColor.set(changes.color);
  if (changes.style)
    highlightStyle.set(changes.style);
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

/** Joins the notes of a backup to those there are. A highlight or bookmark that is here stays as it is. */
export function joinNotes(saved: unknown) {
  if (typeof saved !== "object" || saved === null || Array.isArray(saved))
    return;
  const joined = { ...all };
  for (const [id, value] of Object.entries(saved)) {
    const other = complete(value as Partial<DocumentNotes>);
    const own = joined[id];
    joined[id] = !own ? other : {
      ...own,
      bookmarks: [...own.bookmarks, ...other.bookmarks.filter(({ page }) => !own.bookmarks.some((item) => item.page === page))].sort((a, b) => a.page - b.page),
      highlights: [...own.highlights, ...other.highlights.filter(({ id: name }) => !own.highlights.some((item) => item.id === name))]
        .sort((a, b) => a.page - b.page || (a.rects[0]?.y ?? 0) - (b.rects[0]?.y ?? 0)),
    };
  }
  all = joined;
  notes.set(all[openId] ?? EMPTY);
  void Storage.setItem(STORAGE_KEY, JSON.stringify(all)).catch(() => undefined);
}

/** Every bookmark and highlight under a name that is the same on every computer. The parts a page break cuts
 * a highlight into belong to its first one. */
export function noteItems(): Record<string, unknown> {
  return Object.fromEntries(Object.entries(all).flatMap(([id, { bookmarks, highlights }]) => [
    ...bookmarks.map((item) => [`b:${id}:${item.place ?? item.page}`, { ...item, document: id }] as const),
    ...highlights.filter((item) => !/\+\d+$/.test(item.id)).map((item) => [`h:${id}:${item.id}`, { ...item, document: id }] as const),
  ]));
}

/** Puts and deletes such items. */
export function changeNotes(put: Record<string, unknown>, drop: string[]) {
  const own = noteItems();
  const next = { ...all };
  const without = (key: string) => {
    const item = own[key] as (Partial<Highlight & Bookmark> & { document: string }) | undefined;
    const notes = item && next[item.document];
    if (!notes)
      return;
    next[item.document] = key.startsWith("b:")
      ? { ...notes, bookmarks: notes.bookmarks.filter((other) => `b:${item.document}:${other.place ?? other.page}` !== key) }
      : { ...notes, highlights: notes.highlights.filter(({ id }) => id !== item.id && !id.startsWith(`${item.id}+`)) };
  };
  [...drop, ...Object.keys(put)].forEach(without);
  for (const [key, value] of Object.entries(put)) {
    const { document: id, ...item } = value as { document?: unknown };
    if (typeof id !== "string" || id === "" || !(key.startsWith("b:") || key.startsWith("h:")))
      continue;
    const known = complete(key.startsWith("b:") ? { bookmarks: [item as Bookmark] } : { highlights: [item as Highlight] });
    const notes = next[id] ?? EMPTY;
    next[id] = {
      ...notes,
      bookmarks: [...notes.bookmarks, ...known.bookmarks].sort((a, b) => a.page - b.page),
      highlights: [...notes.highlights, ...known.highlights].sort((a, b) => a.page - b.page || (a.rects[0]?.y ?? 0) - (b.rects[0]?.y ?? 0)),
    };
  }
  all = Object.fromEntries(Object.entries(next).filter(([, { bookmarks, highlights, crop }]) => bookmarks.length + highlights.length > 0 || crop));
  notes.set(all[openId] ?? EMPTY);
  void Storage.setItem(STORAGE_KEY, JSON.stringify(all)).catch(() => undefined);
}

/** The file of a document was written anew: its notes stay with it. */
export function renameNotes(from: string, to: string) {
  if (from === to || !all[from])
    return;
  const { [from]: own, ...others } = all;
  all = { ...others, [to]: own };
  void Storage.setItem(STORAGE_KEY, JSON.stringify(all)).catch(() => undefined);
}

export function setCrop(crop: boolean) {
  change({ ...notes(), crop });
}

/** The part of a rectangle that a mark covers: all of it, or a line at its foot or through its middle. */
export function markedPart(rect: PageRect, style: HighlightStyle): PageRect {
  if (style === "mark")
    return rect;
  const height = Math.min(rect.height, Math.max(0.0012, rect.height * 0.09));
  return { ...rect, y: rect.y + rect.height * (style === "underline" ? 0.95 : 0.55) - height / 2, height };
}

/** What is marked in every document, by its id. */
export const allNotes = () => all;

/** The highlights that have the words, in their text or in what was written about them, and one of the colors. */
export function findNotes(items: DocumentNotes, text: string, colors: readonly HighlightColor[]) {
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  const has = (...texts: string[]) => words.every((word) => texts.some((inside) => inside.toLowerCase().includes(word)));
  return {
    bookmarks: colors.length > 0 ? [] : items.bookmarks.filter((item) => has(item.title)),
    highlights: items.highlights.filter((item) => item.text !== "" && (colors.length === 0 || colors.includes(item.color)) && has(item.text, item.note)),
  };
}

export const EXPORT_FORMATS = [
  { extension: "md", name: "Markdown" }, { extension: "html", name: "HTML" }, { extension: "csv", name: "CSV" }, { extension: "txt", name: tr("纯文本") },
] as const;
export type ExportFormat = typeof EXPORT_FORMATS[number]["extension"];

const plain = (text: string) => text.replace(/\s+/g, " ").trim();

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
      lines.push("", `> ${plain(item.text)}`, "", t("— 第 {0} 页", item.page + 1));
      if (item.note !== "")
        lines.push("", item.note);
    }
  }
  return `${lines.join("\n")}\n`;
}

const escaped = (text: string) => text.replace(/[&<>"]/g, (sign) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;" })[sign] ?? sign);

function notesAsHtml(title: string) {
  const { bookmarks, highlights } = notes();
  const style = (item: Highlight) => item.style === "mark" ? `background:${HIGHLIGHT_PAINT[item.color].mark}`
    : `text-decoration:${item.style === "underline" ? "underline" : "line-through"} ${HIGHLIGHT_PAINT[item.color].swatch}`;
  const parts = [`<h1>${escaped(title)}</h1>`];
  if (bookmarks.length > 0) {
    parts.push(`<h2>${escaped(t("书签"))}</h2>`, "<ul>",
      ...bookmarks.map((item) => `<li>${escaped(item.title)} <small>${escaped(t("第 {0} 页", item.page + 1))}</small></li>`), "</ul>");
  }
  for (const item of highlights.filter(({ text }) => text !== "")) {
    parts.push(`<blockquote><span style="${style(item)}">${escaped(plain(item.text))}</span> <small>${escaped(t("第 {0} 页", item.page + 1))}</small></blockquote>`);
    if (item.note !== "")
      parts.push(`<p>${escaped(item.note)}</p>`);
  }
  return `<!DOCTYPE html>
<html><head><meta charset="utf-8"><title>${escaped(title)}</title>
<style>body{font:16px/1.6 system-ui,sans-serif;max-width:42em;margin:2em auto;padding:0 1em}blockquote{margin:1.2em 0 .4em;padding-left:1em;border-left:3px solid #ccc}small{color:#777}</style>
</head><body>
${parts.join("\n")}
</body></html>
`;
}

/** A cell of a table. A program for tables would take one that starts with = + - or @ for a formula. */
const cell = (text: string) => `"${(/^[=+\-@\t]/.test(text) ? `'${text}` : text).replace(/"/g, "\"\"")}"`;

function notesAsCsv() {
  const { bookmarks, highlights } = notes();
  const rows = [
    [t("类型"), t("页码"), t("内容"), t("批注"), t("颜色"), t("日期")],
    ...bookmarks.map((item) => [t("书签"), `${item.page + 1}`, item.title, "", "", new Date(item.createdAt).toISOString()]),
    ...highlights.filter(({ text }) => text !== "").map((item) =>
      [t(STYLE_NAMES[item.style]), `${item.page + 1}`, plain(item.text), item.note, t(HIGHLIGHT_NAMES[item.color]), new Date(item.createdAt).toISOString()]),
  ];
  // The mark at the start tells such a program that this is UTF-8.
  return `\uFEFF${rows.map((row) => row.map(cell).join(",")).join("\r\n")}\r\n`;
}

function notesAsText(title: string) {
  const { bookmarks, highlights } = notes();
  return `${[
    title, "",
    ...bookmarks.map((item) => `★ ${item.title} (${item.page + 1})`),
    ...highlights.filter(({ text }) => text !== "").flatMap((item) => ["", `${plain(item.text)} (${item.page + 1})`, ...(item.note === "" ? [] : [`  — ${item.note}`])]),
  ].join("\n")}\n`;
}

/** The bookmarks and highlights as a file of that kind. */
export function notesAs(format: ExportFormat, title: string) {
  return format === "md" ? notesAsMarkdown(title) : format === "html" ? notesAsHtml(title) : format === "csv" ? notesAsCsv() : notesAsText(title);
}
