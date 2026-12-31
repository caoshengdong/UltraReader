import { keepRecord } from "./keep";
import { t, tr } from "./i18n";
import { signal, Storage } from "nsh";
import type { Located, PageRect, SelectedPart } from "./types";

const STORAGE_KEY = "notes";

export const HIGHLIGHT_COLORS = ["yellow", "green", "pink", "blue"] as const;
/** Black is for the pen alone. */
export type HighlightColor = typeof HIGHLIGHT_COLORS[number] | "black";
export const HIGHLIGHT_NAMES: Record<HighlightColor, string> = { yellow: tr("黄色"), green: tr("绿色"), pink: tr("粉色"), blue: tr("蓝色"), black: tr("黑色") };
/** Over the page, where the text has to stay readable, and as a swatch. */
export const HIGHLIGHT_PAINT: Record<HighlightColor, { mark: string; swatch: string }> = {
  yellow: { mark: "#ffd60a66", swatch: "#ffd60a" },
  green: { mark: "#30d15866", swatch: "#30d158" },
  pink: { mark: "#ff375f55", swatch: "#ff375f" },
  blue: { mark: "#0a84ff55", swatch: "#0a84ff" },
  black: { mark: "#1c1c1e40", swatch: "#1c1c1e" },
};

/** How text is marked: with a color over it, a line under it or one through it. */
export const HIGHLIGHT_STYLES = ["mark", "underline", "strike"] as const;
export type HighlightStyle = typeof HIGHLIGHT_STYLES[number];
/** Or no text is: a note lies on the page, or something is drawn there. Only where pages stay as they are. */
export type MarkStyle = HighlightStyle | "note" | "ink";
export const STYLE_NAMES: Record<MarkStyle, string> = { mark: tr("底色"), underline: tr("下划线"), strike: tr("删除线"), note: tr("便签"), ink: tr("手写") };
const onText = (style: MarkStyle): style is HighlightStyle => style !== "note" && style !== "ink";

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
  style: MarkStyle;
  /** What the reader wrote about it, or an empty text. */
  note: string;
  createdAt: number;
  /** In a book: where the marked text starts and ends, whatever the layout. */
  from?: string;
  to?: string;
  /** What was drawn: the places of each line on the page, x and y in turn, in shares of its size. */
  lines?: number[][];
  /** How broad it was drawn, in shares of the width of the page. */
  width?: number;
}

/** What the reader added to a document. */
export interface DocumentNotes {
  bookmarks: Bookmark[];
  highlights: Highlight[];
  /** The white margins are cut off. */
  crop: boolean;
  /** Its pages are read column by column. */
  columns?: boolean;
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

const isLine = (line: unknown) => Array.isArray(line) && line.length >= 2 && line.length % 2 === 0 && line.every((value) => Number.isFinite(value));
const isRect = (rect: PageRect | null) => typeof rect === "object" && rect !== null &&
  [rect.x, rect.y, rect.width, rect.height].every((value) => Number.isFinite(value));

/** A time a date can be made of, or 0. */
const time = (value: unknown) => typeof value === "number" && value > 0 && value < 8e15 ? value : 0;

function complete(value: Partial<DocumentNotes> | null): DocumentNotes {
  const bookmarks = Array.isArray(value?.bookmarks) ? value.bookmarks : [];
  const highlights = Array.isArray(value?.highlights) ? value.highlights : [];
  return {
    bookmarks: bookmarks.filter((item) => Number.isInteger(item?.page) && item.page >= 0 && typeof item.title === "string")
      .map((item) => ({
        page: item.page, title: item.title, createdAt: time(item.createdAt),
        ...(typeof item.place === "string" ? { place: item.place } : {}),
      })),
    highlights: highlights.filter((item) => typeof item?.id === "string" && Number.isInteger(item.page) && item.page >= 0 &&
      Array.isArray(item.rects) && item.rects.every(isRect) && typeof item.text === "string" &&
      (item.style !== "ink" || Array.isArray(item.lines) && item.lines.length > 0 && item.lines.every(isLine)) && (item.style !== "note" || item.rects.length > 0))
      .map((item) => ({
        id: item.id, page: item.page, rects: item.rects, text: item.text,
        color: item.color in HIGHLIGHT_PAINT ? item.color : "yellow",
        style: item.style in STYLE_NAMES ? item.style : "mark",
        note: typeof item.note === "string" ? item.note : "", createdAt: time(item.createdAt),
        ...(typeof item.from === "string" && typeof item.to === "string" ? { from: item.from, to: item.to } : {}),
        ...(item.style === "ink" ? { lines: item.lines, width: Number(item.width) || 0.002 } : {}),
      })),
    crop: value?.crop === true,
    ...(value?.columns === true ? { columns: true } : {}),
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
  const empty = next.bookmarks.length === 0 && next.highlights.length === 0 && !next.crop && !next.columns;
  all = { ...all };
  if (empty)
    delete all[openId];
  else
    all[openId] = next;
  void keepRecord(STORAGE_KEY, all);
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

/** What tells a bookmark from the others of its document. */
export const bookmarkKey = (item: Bookmark) => item.place ?? `${item.page}`;

export function renameBookmark(key: string, title: string) {
  change({ ...notes(), bookmarks: notes().bookmarks.map((item) => bookmarkKey(item) === key ? { ...item, title } : item) });
}

export function removeBookmark(key: string) {
  change({ ...notes(), bookmarks: notes().bookmarks.filter((item) => bookmarkKey(item) !== key) });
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

/** Adds what is no marked text: a note on the page or a drawing. Returns its name. */
export function addMark(mark: Pick<Highlight, "page" | "rects" | "color" | "style" | "lines" | "width">) {
  const now = Date.now();
  const id = `${now.toString(36)}-0-${Math.random().toString(36).slice(2, 8)}`;
  change({
    ...notes(),
    highlights: [...notes().highlights, { ...mark, id, text: "", note: "", createdAt: now }].sort((a, b) => a.page - b.page || a.rects[0].y - b.rects[0].y),
  });
  return id;
}

export function updateHighlight(id: string, changes: Partial<Pick<Highlight, "color" | "note" | "style" | "lines" | "rects">>) {
  const marksText = notes().highlights.some((item) => item.id === id && onText(item.style));
  if (changes.color && marksText)
    highlightColor.set(changes.color);
  if (changes.style && onText(changes.style))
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
  // Two bookmarks may come to stand on one page. Both stay: in another layout they are apart again.
  const bookmarks = before.bookmarks
    .map((item, index) => item.place === undefined ? item : { ...item, page: located.bookmarks[index] ?? item.page })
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

function joined(own: DocumentNotes, other: DocumentNotes): DocumentNotes {
  const [marked, lit] = [new Set(own.bookmarks.map(bookmarkKey)), new Set(own.highlights.map(({ id }) => id))];
  return {
    ...own,
    bookmarks: [...own.bookmarks, ...other.bookmarks.filter((item) => !marked.has(bookmarkKey(item)))].sort((a, b) => a.page - b.page),
    highlights: [...own.highlights, ...other.highlights.filter(({ id }) => !lit.has(id))]
      .sort((a, b) => a.page - b.page || (a.rects[0]?.y ?? 0) - (b.rects[0]?.y ?? 0)),
  };
}

/** Joins the notes of a backup to those there are. A highlight or bookmark that is here stays as it is. */
export function joinNotes(saved: unknown) {
  if (typeof saved !== "object" || saved === null || Array.isArray(saved))
    return;
  const next = { ...all };
  for (const [id, value] of Object.entries(saved)) {
    const other = complete(value as Partial<DocumentNotes>);
    next[id] = next[id] ? joined(next[id], other) : other;
  }
  all = next;
  notes.set(all[openId] ?? EMPTY);
  void keepRecord(STORAGE_KEY, all);
}

/** Every bookmark and highlight under a name that is the same on every computer. The parts a page break cuts
 * a highlight into belong to its first one. */
export function noteItems(): Record<string, unknown> {
  return Object.fromEntries(Object.entries(all).flatMap(([id, { bookmarks, highlights }]) => [
    ...bookmarks.map((item) => [`b:${id}:${bookmarkKey(item)}`, { ...item, document: id }] as const),
    ...highlights.filter((item) => !/\+\d+$/.test(item.id)).map((item) => [`h:${id}:${item.id}`, { ...item, document: id }] as const),
  ]));
}

/** Whether an item that came from outside is one that can be kept. */
export function isNoteItem(key: string, item: unknown) {
  const id = (item as { document?: unknown } | null)?.document;
  if (typeof id !== "string" || id === "")
    return false;
  const { bookmarks, highlights } = complete(key.startsWith("b:") ? { bookmarks: [item as Bookmark] } : { highlights: [item as Highlight] });
  // Under another name it could not be found again.
  return bookmarks.some((own) => key === `b:${id}:${bookmarkKey(own)}`) || highlights.some((own) => key === `h:${id}:${own.id}`);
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
      ? { ...notes, bookmarks: notes.bookmarks.filter((other) => `b:${item.document}:${bookmarkKey(other)}` !== key) }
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
  all = Object.fromEntries(Object.entries(next).filter(([, { bookmarks, highlights, crop, columns }]) => bookmarks.length + highlights.length > 0 || crop || columns));
  notes.set(all[openId] ?? EMPTY);
  void keepRecord(STORAGE_KEY, all);
}

/** The file of a document was written anew: its notes stay with it. */
export function renameNotes(from: string, to: string) {
  if (from === to || !all[from])
    return;
  const { [from]: own, ...others } = all;
  all = { ...others, [to]: others[to] ? joined(own, others[to]) : own };
  void keepRecord(STORAGE_KEY, all);
}

export function setCrop(crop: boolean) {
  change({ ...notes(), crop });
}

export function setColumns(columns: boolean) {
  change({ ...notes(), columns });
}

/** The part of a rectangle that a mark covers: all of it, or a line at its foot or through its middle. */
export function markedPart(rect: PageRect, style: MarkStyle): PageRect {
  if (style !== "underline" && style !== "strike")
    return rect;
  const height = Math.min(rect.height, Math.max(0.0012, rect.height * 0.09));
  return { ...rect, y: rect.y + rect.height * (style === "underline" ? 0.95 : 0.55) - height / 2, height };
}

/** What is marked in every document, by its id. */
export const allNotes = () => all;

/** Whether this is a mark of its own, and not the part of one that goes on over a page break. */
export const isWhole = (item: Highlight) => item.text !== "" || !onText(item.style);
/** What a mark is called: its text, or what it is. */
export const nameOf = (item: Highlight) => item.text !== "" ? item.text : onText(item.style) ? "" : t(STYLE_NAMES[item.style]);

/** The highlights that have the words, in their text or in what was written about them, and one of the colors. */
export function findNotes(items: DocumentNotes, text: string, colors: readonly HighlightColor[]) {
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  const has = (...texts: string[]) => words.every((word) => texts.some((inside) => inside.toLowerCase().includes(word)));
  return {
    bookmarks: colors.length > 0 ? [] : items.bookmarks.filter((item) => has(item.title)),
    highlights: items.highlights.filter((item) => isWhole(item) && (colors.length === 0 || colors.includes(item.color)) && has(nameOf(item), item.note)),
  };
}

export const EXPORT_FORMATS = [
  { extension: "md", name: "Markdown" }, { extension: "html", name: "HTML" }, { extension: "csv", name: "CSV" }, { extension: "txt", name: tr("纯文本") },
] as const;
export type ExportFormat = typeof EXPORT_FORMATS[number]["extension"];

/** A drawing says nothing in words unless something was written about it. */
const told = (item: Highlight) => isWhole(item) && (item.style !== "ink" || item.note !== "");
const plain = (text: string) => text.replace(/\s+/g, " ").trim();

/** The bookmarks and highlights as Markdown, to paste somewhere else. */
export function notesAsMarkdown(title: string) {
  const { bookmarks, highlights } = notes();
  const lines = [`# ${title}`];
  if (bookmarks.length > 0)
    lines.push("", t("## 书签"), "", ...bookmarks.map((item) => t("- 第 {0} 页：{1}", item.page + 1, item.title)));
  const marked = highlights.filter(told);
  if (marked.length > 0) {
    lines.push("", t("## 高亮"));
    for (const item of marked) {
      lines.push("", `> ${plain(nameOf(item))}`, "", t("— 第 {0} 页", item.page + 1));
      if (item.note !== "")
        lines.push("", item.note);
    }
  }
  return `${lines.join("\n")}\n`;
}

const escaped = (text: string) => text.replace(/[&<>"]/g, (sign) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "\"": "&quot;" })[sign] ?? sign);

function notesAsHtml(title: string) {
  const { bookmarks, highlights } = notes();
  const style = (item: Highlight) => item.style !== "underline" && item.style !== "strike" ? `background:${HIGHLIGHT_PAINT[item.color].mark}`
    : `text-decoration:${item.style === "underline" ? "underline" : "line-through"} ${HIGHLIGHT_PAINT[item.color].swatch}`;
  const parts = [`<h1>${escaped(title)}</h1>`];
  if (bookmarks.length > 0) {
    parts.push(`<h2>${escaped(t("书签"))}</h2>`, "<ul>",
      ...bookmarks.map((item) => `<li>${escaped(item.title)} <small>${escaped(t("第 {0} 页", item.page + 1))}</small></li>`), "</ul>");
  }
  for (const item of highlights.filter(told)) {
    parts.push(`<blockquote><span style="${style(item)}">${escaped(plain(nameOf(item)))}</span> <small>${escaped(t("第 {0} 页", item.page + 1))}</small></blockquote>`);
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
    ...highlights.filter(told).map((item) =>
      [t(STYLE_NAMES[item.style]), `${item.page + 1}`, plain(nameOf(item)), item.note, t(HIGHLIGHT_NAMES[item.color]), new Date(item.createdAt).toISOString()]),
  ];
  // The mark at the start tells such a program that this is UTF-8.
  return `\uFEFF${rows.map((row) => row.map(cell).join(",")).join("\r\n")}\r\n`;
}

function notesAsText(title: string) {
  const { bookmarks, highlights } = notes();
  return `${[
    title, "",
    ...bookmarks.map((item) => `★ ${item.title} (${item.page + 1})`),
    ...highlights.filter(told).flatMap((item) => ["", `${plain(nameOf(item))} (${item.page + 1})`, ...(item.note === "" ? [] : [`  — ${item.note}`])]),
  ].join("\n")}\n`;
}

/** The bookmarks and highlights as a file of that kind. */
export function notesAs(format: ExportFormat, title: string) {
  return format === "md" ? notesAsMarkdown(title) : format === "html" ? notesAsHtml(title) : format === "csv" ? notesAsCsv() : notesAsText(title);
}
