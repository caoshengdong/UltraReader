import { signal, Storage } from "nsh";
import { keepRecord } from "./keep";
import type { FitMode, PageLayout, TypesetSettings, ViewMode } from "./types";

const STORAGE_KEY = "library";
const MAX_DOCUMENTS = 2000;
const FORGOTTEN_KEY = "forgotten";
const MOST_FORGOTTEN = 1000;

/** What is remembered of a document. */
export interface KnownDocument {
  id: string;
  title: string;
  /** Empty when the system did not tell where the file is. */
  path: string;
  page: number;
  pageCount: number;
  zoom: number;
  rotation: number;
  /** How far the page was scrolled, 0..1. */
  position: number;
  /** When it was read last, in milliseconds, or 0 when that is not known. */
  readAt: number;
  /** When the reader turned to this page. Opening a document does not count: on another computer the reader may be further on. */
  placeAt?: number;
  /** In a book: the place in the text the page starts with, which finds it again in another layout. */
  place?: string;
  /** Where pages are read by columns: which part of the page, from 0. */
  part?: number;
  /** How its pages were shown. A document kept by an older version has none. */
  view?: { fitMode: FitMode; viewMode: ViewMode; pageLayout: PageLayout; rightToLeft?: boolean };
  /** How this book alone is laid out, where that is not as all the others are. */
  typeset?: Partial<TypesetSettings>;
}

export const FIT_MODES: FitMode[] = ["auto", "page", "width", "height"];
export const VIEW_MODES: ViewMode[] = ["continuous", "single"];
export const PAGE_LAYOUTS: PageLayout[] = ["single", "double", "cover"];

/** The latest first. */
export const library = signal<KnownDocument[]>([]);
/** The documents that can be opened again without choosing their file. */
export const recentDocuments = (most = 8) => library().filter(({ path }) => path !== "").slice(0, most);

function isKnownDocument(value: unknown): value is KnownDocument {
  const item = value as KnownDocument | null;
  return typeof item === "object" && item !== null && typeof item.id === "string" && item.id !== "" &&
    typeof item.title === "string" && typeof item.path === "string" &&
    [item.page, item.pageCount, item.zoom, item.rotation].every((number) => Number.isFinite(number)) &&
    item.zoom >= 0.5 && item.zoom <= 4 && [0, 90, 180, 270].includes(item.rotation);
}

/** Fills in what an older version did not keep. */
function complete(item: KnownDocument): KnownDocument {
  const { view } = item;
  return {
    ...item,
    position: item.position >= 0 && item.position <= 1 ? item.position : 0,
    part: Number.isInteger(item.part) && item.part! > 0 ? item.part : undefined,
    readAt: Number.isFinite(item.readAt) ? item.readAt : 0,
    placeAt: Number.isFinite(item.placeAt) ? item.placeAt : undefined,
    place: typeof item.place === "string" && item.place !== "" ? item.place : undefined,
    view: view && FIT_MODES.includes(view.fitMode) && VIEW_MODES.includes(view.viewMode) &&
      PAGE_LAYOUTS.includes(view.pageLayout) ? { ...view, rightToLeft: typeof view.rightToLeft === "boolean" ? view.rightToLeft : undefined } : undefined,
    typeset: typeof item.typeset === "object" && item.typeset !== null ? item.typeset : undefined,
  };
}

export async function loadLibrary() {
  try {
    const saved: unknown = JSON.parse(await Storage.getItem(STORAGE_KEY) ?? "[]");
    if (Array.isArray(saved))
      library.set(saved.filter(isKnownDocument).map(complete));
  } catch {
    // An unreadable library is the same as none.
  }
  try {
    const saved: unknown = JSON.parse(await Storage.getItem(FORGOTTEN_KEY) ?? "{}");
    if (typeof saved === "object" && saved !== null)
      forgotten = Object.fromEntries(Object.entries(saved).filter(([, at]) => Number.isFinite(at)));
  } catch {
    // Then what was forgotten may come back.
  }
}

const save = () => keepRecord(STORAGE_KEY, library());

/** When a document was taken out of the history, or under `*` all of them: another computer does not bring it back. */
let forgotten: Record<string, number> = {};
function setForgotten(next: typeof forgotten) {
  forgotten = Object.fromEntries(Object.entries(next).sort(([, a], [, b]) => b - a).slice(0, MOST_FORGOTTEN));
  void keepRecord(FORGOTTEN_KEY, forgotten);
}

export const placeTime = (item: KnownDocument) => item.placeAt ?? item.readAt;

/** The latest first, and no more than are kept: those whose file is here stay longer. */
function kept(items: KnownDocument[]) {
  const sorted = [...items].sort((a, b) => b.readAt - a.readAt);
  if (sorted.length <= MAX_DOCUMENTS)
    return sorted;
  const stay = new Set([...sorted.filter(({ path }) => path !== ""), ...sorted.filter(({ path }) => path === "")].slice(0, MAX_DOCUMENTS));
  return sorted.filter((item) => stay.has(item));
}

/** What is known here of a document with what was told of it elsewhere: the page the reader turned to last counts. */
function joined(own: KnownDocument | undefined, other: KnownDocument): KnownDocument {
  if (!own)
    return other;
  return { ...(placeTime(other) > placeTime(own) ? other : own), readAt: Math.max(own.readAt, other.readAt), path: own.path || other.path, typeset: own.typeset };
}

export function recall(id: string) {
  return library().find((item) => item.id === id);
}

export function remember(item: KnownDocument) {
  const path = item.path || recall(item.id)?.path || "";
  library.set([{ ...item, path }, ...library().filter(({ id }) => id !== item.id)].slice(0, MAX_DOCUMENTS));
  return save();
}

/** The file of a document was written anew: what is known of it goes on under the new name. */
export function renameKnown(from: string, to: string) {
  const item = recall(from);
  if (!item || from === to)
    return;
  library.set(library().filter(({ id }) => id !== to).map((other) => other === item ? { ...item, id: to } : other));
  void save();
}

export function forget(id: string) {
  library.set(library().filter((item) => item.id !== id));
  setForgotten({ ...forgotten, [id]: Date.now() });
  void save();
}

/** Joins the documents of a backup to those known. Returns how many it told of. */
export function joinLibrary(saved: unknown) {
  const others = (Array.isArray(saved) ? saved : []).filter(isKnownDocument).map(complete);
  const all = new Map(library().map((item) => [item.id, item]));
  for (const other of others) {
    const own = all.get(other.id);
    // A backup brings back a layout of its own. From another computer that would undo that it was given up here.
    all.set(other.id, { ...joined(own, other), typeset: own?.typeset ?? other.typeset });
  }
  library.set(kept([...all.values()]));
  void save();
  return others.length;
}

/** Takes in how far the reader was on another computer. A document that was not open here is remembered without
 * a place on this disk, for when it is. The one that is `open` stays as it is. Returns what the other one told. */
export function joinFromElsewhere(saved: unknown, open: string) {
  const others = (Array.isArray(saved) ? saved : []).filter(isKnownDocument).map((item) => ({ ...complete(item), path: "" }));
  const all = new Map(library().map((item) => [item.id, item]));
  let changed = false;
  for (const other of others) {
    const own = all.get(other.id);
    if (other.id === open || (own ? placeTime(other) <= placeTime(own) && other.readAt <= own.readAt
      : other.readAt <= Math.max(forgotten[other.id] ?? 0, forgotten["*"] ?? 0)))
      continue;
    all.set(other.id, joined(own, other));
    changed = true;
  }
  if (changed) {
    library.set(kept([...all.values()]));
    void save();
  }
  return others;
}

/** Returns a function that brings everything back. */
export function forgetAll() {
  const before = library();
  const known = forgotten;
  library.set([]);
  setForgotten({ "*": Date.now() });
  void save();
  return () => {
    setForgotten(known);
    const since = library();
    library.set([...since, ...before.filter(({ id }) => !since.some((item) => item.id === id))]);
    void save();
  };
}
