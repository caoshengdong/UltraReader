import { t, tn } from "./i18n";
import { isBehind, keepRecord } from "./keep";
import { signal, Storage } from "nsh";
import { toast } from "nsh-omarchy";
import { Pdf, Records } from "ultra-reader-native";
import { joinFromElsewhere, library, placeTime, recall } from "./library";
import type { KnownDocument } from "./library";
import { changeNotes, isNoteItem, noteItems } from "./notes";

/** Keeping the records of several computers and phones together, for the apps of both. */

const STORAGE_KEY = "sync";
const FORMAT = "ultrareader-sync";
const EVERY = 2 * 60 * 1000;
/** A time further ahead than clocks go wrong would win for ever. */
const AHEAD = 24 * 60 * 60 * 1000;
/** What was deleted is told to the others for this long. */
const KEPT_GONE = 400 * 24 * 60 * 60 * 1000;

/** Highlights, bookmarks and whatever else an app keeps, each under a name that is the same on every computer. */
export type Items = Record<string, unknown>;

/** When each item changed last here, and which ones went. */
export interface Changes {
  /** A sum of every item, as it was when it was looked at last. */
  known: Record<string, number>;
  times: Record<string, number>;
  gone: Record<string, number>;
}

/** What one computer tells the others. */
interface DeviceFile {
  format: typeof FORMAT;
  version: number;
  device: string;
  made: number;
  items: Items;
  times: Record<string, number>;
  gone: Record<string, number>;
  library: KnownDocument[];
  stats: unknown;
}

/** What makes an item another one: where a marked text lies in a layout of a book does not. */
function sum(key: string, item: unknown) {
  const { rects, page, ...rest } = item as { rects?: unknown; page?: unknown; from?: unknown; title?: unknown };
  // An item read from the disk names its parts in another order than one just made.
  const parts = Object.entries(rest.from === undefined ? { rects, page, ...rest } : rest).filter(([, part]) => part !== undefined);
  const text = key.startsWith("b:") ? `${rest.title}` : JSON.stringify(parts.sort(([a], [b]) => a < b ? -1 : 1));
  let value = 7;
  for (let index = 0; index < text.length; ++index)
    value = (value * 31 + text.charCodeAt(index)) | 0;
  return value;
}

/** Finds what the reader added, changed and deleted since the last time. What is missing of a `full` kind made
 * room for others and was not deleted. */
export function noteChanges(before: Changes, items: Items, now: number, full = (_key: string) => false): Changes {
  // The clock that wrote the item last may have been ahead of this one: what is done after it is later all the same.
  const after = (key: string) => Math.max(now, (before.times[key] ?? before.gone[key] ?? 0) + 1);
  const next: Changes = { known: {}, times: {}, gone: {} };
  for (const [key, time] of Object.entries(before.gone)) {
    if (now - time < KEPT_GONE && !(key in items))
      next.gone[key] = time;
  }
  for (const [key, item] of Object.entries(items)) {
    const is = sum(key, item);
    const { createdAt, at } = item as { createdAt?: number; at?: number };
    next.known[key] = is;
    next.times[key] = before.known[key] === is ? before.times[key] ?? 0
      : key in before.known || key in before.gone ? after(key) : Math.min(now, createdAt || at || now);
  }
  for (const key of Object.keys(before.known)) {
    if (!(key in items) && !full(key))
      next.gone[key] = after(key);
  }
  return next;
}

/** What has to be done here so that every item is as it was changed last, on whichever computer. */
export function toJoin(own: Changes, items: Items, other: Pick<DeviceFile, "items" | "times" | "gone">) {
  const put: Items = {};
  const drop: string[] = [];
  const changes: Changes = { known: { ...own.known }, times: { ...own.times }, gone: { ...own.gone } };
  for (const [key, item] of Object.entries(other.items)) {
    const time = other.times[key] ?? 0;
    if (time <= Math.max(own.times[key] ?? -1, own.gone[key] ?? -1))
      continue;
    if (!(key in items) || sum(key, items[key]) !== sum(key, item))
      put[key] = item;
    changes.known[key] = sum(key, item);
    changes.times[key] = time;
    delete changes.gone[key];
  }
  for (const [key, time] of Object.entries(other.gone)) {
    if (!(key in items) || time <= (changes.times[key] ?? 0))
      continue;
    drop.push(key);
    delete changes.known[key];
    delete changes.times[key];
    changes.gone[key] = time;
  }
  return { put, drop, changes };
}

/** What an app adds to it. */
export interface Keeper {
  /** Whether what it keeps is not on the disk: it would look deleted at the next start, and the others would be told so. */
  isBehind: () => boolean;
  /** Its own items besides the notes. */
  items: () => Items;
  isItem: (key: string, item: unknown) => boolean;
  /** Whether items of this kind made room for others, so that a missing one was not deleted. */
  isFull: (key: string) => boolean;
  change: (put: Items, drop: string[]) => void;
  /** The document that is open, or an empty text. */
  open: () => string;
  /** The open document was read elsewhere since. */
  tell: (document: KnownDocument) => void;
  /** Puts the notes where their text is in the layout of the open document. */
  settle: () => Promise<void>;
  /** The reading time of this device. */
  stats: () => unknown;
  /** That of the others. */
  hear: (stats: unknown[]) => void;
}

let keeper: Keeper;
export function keepsFor(what: Keeper) {
  keeper = what;
}
const errorText = (error: unknown) => tn(error instanceof Error ? error.message : String(error).replace(/^Error: /, ""));

export const syncFolder = signal("");
/** How the folder is called. A phone has no path of it but what leads back to it: `bookmark:…:name`. */
export const folderName = () => syncFolder().startsWith("bookmark:") ? syncFolder().split(":").slice(2).join(":") : syncFolder();
/** When the folder was looked at last, or 0. */
export const syncedAt = signal(0);
let device = "";
let changes: Changes = { known: {}, times: {}, gone: {} };
/** What was written last, without its time: the same is not written again. */
let written = "";
/** How far the reader was elsewhere in the open document when that was told. */
const told = new Map<string, number>();

const numbers = (value: unknown): Record<string, number> => typeof value === "object" && value !== null && !Array.isArray(value)
  ? Object.fromEntries(Object.entries(value).filter((entry): entry is [string, number] => Number.isFinite(entry[1]))) : {};

export async function loadSync() {
  try {
    const saved = JSON.parse(await Storage.getItem(STORAGE_KEY) ?? "{}") as { folder?: unknown; device?: unknown; changes?: Partial<Changes> };
    syncFolder.set(typeof saved.folder === "string" ? saved.folder : "");
    device = typeof saved.device === "string" && /^[0-9a-f]{8,32}$/.test(saved.device) ? saved.device : "";
    changes = { known: numbers(saved.changes?.known), times: numbers(saved.changes?.times), gone: numbers(saved.changes?.gone) };
  } catch {
    // Without its settings nothing is kept in step.
  }
}

/** Looks at what changed here. It is done while nothing can be read or written too, so that each change has its own time. */
function lookHere() {
  changes = noteChanges(changes, items(), Date.now(), (key) => keeper.isFull(key));
}

const save = () => keepRecord(STORAGE_KEY, { folder: syncFolder(), device, changes });

const items = (): Items => ({ ...noteItems(), ...keeper.items() });

function readFile(text: string): DeviceFile | null {
  try {
    const file = JSON.parse(text) as Partial<DeviceFile> | null;
    if (file?.format !== FORMAT || file.version !== 1 || typeof file.device !== "string" || file.device === device)
      return null;
    const latest = Date.now() + AHEAD;
    const timely = (times: Record<string, number>) => Object.fromEntries(Object.entries(times).filter(([, time]) => time <= latest));
    const times = timely(numbers(file.times));
    // An item that is broken or without a time is left out. The others of the file count.
    const known = typeof file.items === "object" && file.items !== null && !Array.isArray(file.items) ? Object.entries(file.items) : [];
    return {
      ...(file as DeviceFile), made: Number(file.made) || 0, times, gone: timely(numbers(file.gone)),
      items: Object.fromEntries(known.filter(([key, item]) => key in times && (isNoteItem(key, item) || keeper.isItem(key, item)))),
      library: Array.isArray(file.library) ? file.library.filter((item) => placeTime(item) <= latest && item.readAt <= latest) : [],
    };
  } catch {
    return null;
  }
}

/** Offers to go where the reader was in the open document on another computer. */
function tellPlace(document: KnownDocument) {
  if (placeTime(document) <= (told.get(document.id) ?? 0))
    return;
  told.set(document.id, placeTime(document));
  keeper.tell(document);
}

let running: Promise<void> | undefined;

async function once() {
  const folder = syncFolder();
  device ||= crypto.randomUUID().replace(/-/g, "").slice(0, 16);
  const own = `UltraReader-${device}.json`;
  if (isBehind("notes") || keeper.isBehind())
    return;
  lookHere();
  await save();
  const files = (JSON.parse(await Records.others(folder, own)) as string[]).map(readFile).filter((file) => file !== null);
  // A file that was copied, as such folders do in a conflict, counts once: the newest.
  const latest = [...new Map(files.sort((a, b) => a.made - b.made).map((file) => [file.device, file])).values()];
  if (folder !== syncFolder())
    return;
  lookHere();
  let moved = false;
  for (const file of latest) {
    const join = toJoin(changes, items(), file);
    ({ changes } = join);
    if (Object.keys(join.put).length + join.drop.length > 0) {
      changeNotes(join.put, join.drop);
      keeper.change(join.put, join.drop);
      moved = true;
    }
    const id = keeper.open();
    const open = recall(id);
    const there = joinFromElsewhere(file.library, id).find((item) => item.id === id);
    if (there && open && placeTime(there) > placeTime(open))
      tellPlace(there);
  }
  if (moved) {
    // What came is looked at as it is kept here.
    const now = items();
    changes = { ...changes, known: Object.fromEntries(Object.entries(now).map(([key, item]) => [key, sum(key, item)])) };
    await keeper.settle();
  }
  keeper.hear(latest.map((file) => file.stats));
  const content = {
    format: FORMAT, version: 1, device, items: items(), times: changes.times, gone: changes.gone,
    // Where a file is on this computer is nobody else's business.
    library: library().map((item) => ({ ...item, path: "" })), stats: keeper.stats(),
  };
  const text = JSON.stringify(content);
  if (text !== written) {
    await Records.write(folder, own, JSON.stringify({ ...content, made: Date.now() }));
    written = text;
  }
  syncedAt.set(Date.now());
  await save();
}

/** Takes in what the other computers wrote, and writes what is new here. `loud` tells of a failure. */
export function sync(loud = false): Promise<void> {
  if (syncFolder() === "")
    return Promise.resolve();
  running ??= once().catch((error: unknown) => {
    if (loud)
      toast({ id: "sync", title: t("无法同步"), description: errorText(error), kind: "error" });
  }).finally(() => { running = undefined; });
  return running;
}

/** Keeps in step while the reader runs. */
export function keepInStep() {
  void sync();
  const timer = setInterval(() => {
    if (syncFolder() !== "") {
      void sync();
    } else if (device !== "") {
      // It may be taken up again.
      lookHere();
      void save();
    }
  }, EVERY);
  return () => clearInterval(timer);
}

export async function chooseSyncFolder() {
  try {
    const folder = await Pdf.pickFolder(t("选择同步文件夹"));
    if (folder === "")
      return;
    syncFolder.set(folder);
    written = "";
    await save();
    await sync(true);
    if (syncedAt() > 0)
      toast({ id: "sync", title: t("已开始同步"), description: folderName(), kind: "success", timeout: 2500 });
  } catch (error) {
    toast({ id: "sync", title: t("无法读取文件夹"), description: errorText(error), kind: "error" });
  }
}

/** Ends it here. The file stays for the other computers. */
export function endSync() {
  syncFolder.set("");
  syncedAt.set(0);
  keeper.hear([]);
  written = "";
  void save();
}
