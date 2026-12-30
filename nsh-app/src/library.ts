import { signal, Storage } from "nsh";
import type { FitMode, PageLayout, ViewMode } from "./types";

const STORAGE_KEY = "library";
const MAX_DOCUMENTS = 100;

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
  /** In a book: the place in the text the page starts with, which finds it again in another layout. */
  place?: string;
  /** How its pages were shown. A document kept by an older version has none. */
  view?: { fitMode: FitMode; viewMode: ViewMode; pageLayout: PageLayout; rightToLeft?: boolean };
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
    readAt: Number.isFinite(item.readAt) ? item.readAt : 0,
    place: typeof item.place === "string" && item.place !== "" ? item.place : undefined,
    view: view && FIT_MODES.includes(view.fitMode) && VIEW_MODES.includes(view.viewMode) &&
      PAGE_LAYOUTS.includes(view.pageLayout) ? { ...view, rightToLeft: typeof view.rightToLeft === "boolean" ? view.rightToLeft : undefined } : undefined,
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
}

function save() {
  return Storage.setItem(STORAGE_KEY, JSON.stringify(library())).catch(() => undefined);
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
  void save();
}

/** Joins the documents of a backup to those known: of each, what was read last counts. Returns how many it told of. */
export function joinLibrary(saved: unknown) {
  const others = (Array.isArray(saved) ? saved : []).filter(isKnownDocument).map(complete);
  const joined = new Map(library().map((item) => [item.id, item]));
  for (const other of others) {
    const own = joined.get(other.id);
    if (!own)
      joined.set(other.id, other);
    else if (other.readAt > own.readAt)
      joined.set(other.id, { ...other, path: own.path || other.path });
  }
  library.set([...joined.values()].sort((a, b) => b.readAt - a.readAt).slice(0, MAX_DOCUMENTS));
  void save();
  return others.length;
}

/** Takes in how far the reader was on another computer. A document that was not open here is remembered without
 * a place on this disk, for when it is. The one that is `open` stays as it is. Returns what the other one told. */
export function joinFromElsewhere(saved: unknown, open: string) {
  const others = (Array.isArray(saved) ? saved : []).filter(isKnownDocument).map(complete);
  const newer = others.filter((other) => other.id !== open && other.readAt > (recall(other.id)?.readAt ?? -1));
  if (newer.length > 0) {
    const ids = new Set(newer.map(({ id }) => id));
    library.set([...newer.map((other) => ({ ...other, path: recall(other.id)?.path ?? "" })), ...library().filter(({ id }) => !ids.has(id))]
      .sort((a, b) => b.readAt - a.readAt).slice(0, MAX_DOCUMENTS));
    void save();
  }
  return others;
}

/** Returns a function that brings everything back. */
export function forgetAll() {
  const before = library();
  library.set([]);
  void save();
  return () => {
    const since = library();
    library.set([...since, ...before.filter(({ id }) => !since.some((item) => item.id === id))]);
    void save();
  };
}
