import { t, tr } from "./i18n";
import { keepRecord } from "./keep";
import { computed, signal, Storage } from "nsh";
import { toast } from "nsh-omarchy";
import { Pdf } from "ultra-reader-native";
import { forget, library } from "./library";
import { errorText, openKnown } from "./store";

const STORAGE_KEY = "shelf";

export const SORTS = ["recent", "title", "author", "added", "progress"] as const;
export type Sort = typeof SORTS[number];
export const SORT_NAMES: Record<Sort, string> = { recent: tr("最近阅读"), title: tr("书名"), author: tr("作者"), added: tr("最近加入"), progress: tr("阅读进度") };
export const FILTERS = ["all", "reading", "unread", "done", "favorite"] as const;
export type Filter = typeof FILTERS[number];
export const FILTER_NAMES: Record<Filter, string> = { all: tr("全部"), reading: tr("在读"), unread: tr("未读"), done: tr("读完"), favorite: tr("收藏") };

/** A file in one of the reader's folders. */
interface ShelfFile { path: string; title: string; author: string; added: number }
/** Books the reader keeps together, by their paths. A book can be in several. */
export interface BookList { name: string; books: string[] }
interface Shelf { folders: string[]; files: ShelfFile[]; favorites: string[]; hidden: string[]; lists: BookList[]; sort: Sort }

/** A book on the shelf: one that was read, or one of a folder. */
export interface ShelfBook {
  path: string;
  title: string;
  author: string;
  /** The id it was remembered by, or an empty text while it was not opened. */
  id: string;
  page: number;
  pageCount: number;
  readAt: number;
  added: number;
  favorite: boolean;
}

const EMPTY: Shelf = { folders: [], files: [], favorites: [], hidden: [], lists: [], sort: "recent" };
export const shelf = signal<Shelf>(EMPTY);
export const shelfOpen = signal(false);
export const toggleShelf = () => shelfOpen.update((open) => !open);
export const query = signal("");
export const filter = signal<Filter>("all");
/** Whether the page the shelf opens with is shown, rather than its books. */
export const atHome = signal(true);
export const scanning = signal(false);
/** The list that is looked at, or an empty text for all books. */
export const shownList = signal("");
/** What is asked for a name now: a new list, with the book it is made for, or one to be renamed. */
export const naming = signal<{ list: string; book: string } | null>(null);

const texts = (value: unknown) => Array.isArray(value) ? value.filter((item): item is string => typeof item === "string" && item !== "") : [];

function read(value: unknown): Shelf {
  const saved = value as Partial<Shelf> | null;
  const files = Array.isArray(saved?.files) ? saved.files : [];
  return {
    folders: texts(saved?.folders), favorites: texts(saved?.favorites), hidden: texts(saved?.hidden),
    sort: SORTS.find((sort) => sort === saved?.sort) ?? "recent",
    lists: (Array.isArray(saved?.lists) ? saved.lists : []).filter((list) => typeof list?.name === "string" && list.name !== "")
      .map((list) => ({ name: list.name, books: texts(list.books) })),
    files: files.filter((file) => typeof file?.path === "string" && file.path !== "" && typeof file.title === "string")
      .map((file) => ({ path: file.path, title: file.title, author: typeof file.author === "string" ? file.author : "", added: Number(file.added) || 0 })),
  };
}

/** The lists with these books in the one of that name, which is made if there is none. */
export function withList(lists: BookList[], name: string, books: string[]): BookList[] {
  return lists.some((list) => list.name === name)
    ? lists.map((list) => list.name === name ? { name, books: [...new Set([...list.books, ...books])] } : list)
    : [...lists, { name, books: [...books] }];
}

/** The lists after one is renamed. A name that is there already joins the two. */
export function renamed(lists: BookList[], from: string, to: string): BookList[] {
  const old = lists.find(({ name }) => name === from);
  if (!old || from === to || to === "")
    return lists;
  return lists.some(({ name }) => name === to)
    ? withList(lists.filter((list) => list !== old), to, old.books)
    : lists.map((list) => list === old ? { ...list, name: to } : list);
}

/** Joins the folders and favorites of a backup to those there are. */
export function joinShelf(saved: unknown) {
  const [own, other] = [shelf(), read(saved)];
  const join = (a: string[], b: string[]) => [...new Set([...a, ...b])];
  change({
    folders: join(own.folders, other.folders), favorites: join(own.favorites, other.favorites), hidden: join(own.hidden, other.hidden),
    files: [...own.files, ...other.files.filter(({ path }) => !own.files.some((file) => file.path === path))],
    lists: other.lists.reduce((lists, list) => withList(lists, list.name, list.books), own.lists),
  });
}

export async function loadShelf() {
  try {
    shelf.set(read(JSON.parse(await Storage.getItem(STORAGE_KEY) ?? "{}")));
  } catch {
    // An unreadable shelf is an empty one.
  }
}

export function change(changes: Partial<Shelf>) {
  shelf.update((before) => ({ ...before, ...changes }));
  void keepRecord(STORAGE_KEY, shelf());
}

/** Every book there is, each once: what was read knows more about itself than what lies in a folder. */
export const books = computed<ShelfBook[]>(() => {
  const { files, favorites, hidden } = shelf();
  // A file that was written anew is another document: the one read last stands for it.
  const seen = new Set<string>();
  const known = library().filter(({ path }) => path !== "" && !seen.has(path) && seen.add(path));
  const liked = new Set(favorites);
  const taken = new Set(known.map(({ path }) => path));
  const away = new Set(hidden);
  const authors = new Map(files.map((file) => [file.path, file]));
  return [
    ...known.map((item): ShelfBook => ({
      path: item.path, title: item.title, author: authors.get(item.path)?.author ?? "", id: item.id, page: item.page, pageCount: item.pageCount,
      readAt: item.readAt, added: authors.get(item.path)?.added ?? item.readAt, favorite: liked.has(item.path),
    })),
    ...files.filter(({ path }) => !taken.has(path) && !away.has(path)).map((file): ShelfBook => ({
      ...file, id: "", page: 0, pageCount: 0, readAt: 0, favorite: liked.has(file.path),
    })),
  ];
});

export const share = (book: ShelfBook) => book.pageCount === 0 ? 0 : Math.min(1, book.page / book.pageCount);
export const isDone = (book: ShelfBook) => book.pageCount > 0 && book.page >= book.pageCount;

/** The books that pass, in order. */
export function arrange(all: ShelfBook[], words: string, wanted: Filter, sort: Sort) {
  const parts = words.toLowerCase().split(/\s+/).filter(Boolean);
  const passes = (book: ShelfBook) => {
    const text = `${book.title} ${book.author} ${book.path.slice(book.path.lastIndexOf("/") + 1)}`.toLowerCase();
    return parts.every((part) => text.includes(part)) && (wanted === "all" || (wanted === "favorite" ? book.favorite
      : wanted === "unread" ? book.id === "" : wanted === "done" ? isDone(book) : book.id !== "" && !isDone(book)));
  };
  const byTitle = (a: ShelfBook, b: ShelfBook) => a.title.localeCompare(b.title, undefined, { numeric: true });
  const order: Record<Sort, (a: ShelfBook, b: ShelfBook) => number> = {
    recent: (a, b) => b.readAt - a.readAt || b.added - a.added || byTitle(a, b),
    title: byTitle,
    // A book that names no author comes last.
    author: (a, b) => Number(a.author === "") - Number(b.author === "") || a.author.localeCompare(b.author) || byTitle(a, b),
    added: (a, b) => b.added - a.added || byTitle(a, b),
    progress: (a, b) => share(b) - share(a) || byTitle(a, b),
  };
  return all.filter(passes).sort(order[sort]);
}

/** Looks for new books in the reader's folders, and lets go of those that are gone. */
export async function rescan() {
  const { folders } = shelf();
  if (folders.length === 0 || scanning())
    return;
  scanning.set(true);
  try {
    const before = new Map(shelf().files.map((file) => [file.path, file]));
    const found = new Map<string, ShelfFile>();
    for (const folder of folders) {
      const files = JSON.parse(await Pdf.scan(folder)) as { path: string; name: string; changed: number }[];
      // A folder on a disk that is not there now keeps its books.
      if (files.length === 0 && !await Pdf.folderExists(folder)) {
        const inside = folder.endsWith("/") ? folder : `${folder}/`;
        before.forEach((file, path) => path.startsWith(inside) && found.set(path, file));
      }
      for (const file of files)
        found.set(file.path, before.get(file.path) ?? { path: file.path, title: file.name, author: "", added: file.changed });
    }
    change({ files: [...found.values()] });
  } catch (error) {
    toast({ id: "shelf", title: t("无法读取文件夹"), description: errorText(error), kind: "error" });
  } finally {
    scanning.set(false);
  }
}

export async function addFolder() {
  try {
    const folder = await Pdf.pickFolder(t("选择放书的文件夹"));
    if (folder === "")
      return;
    const before = books().length;
    if (!shelf().folders.includes(folder))
      change({ folders: [...shelf().folders, folder] });
    await rescan();
    // They are what one wants to see now, not the page the shelf opens with.
    atHome.set(false);
    toast({ id: "shelf", title: t("书架新增 {0} 本", Math.max(0, books().length - before)), timeout: 2500 });
  } catch (error) {
    toast({ id: "shelf", title: t("无法读取文件夹"), description: errorText(error), kind: "error" });
  }
}

/** Puts a folder that got a new book on the shelf, if it is not there, and looks through it. */
export async function takeIn(folder: string) {
  if (!shelf().folders.includes(folder))
    change({ folders: [...shelf().folders, folder] });
  await rescan();
}

export function removeFolder(folder: string) {
  const inside = (path: string) => path.startsWith(folder.endsWith("/") ? folder : `${folder}/`);
  const folders = shelf().folders.filter((other) => other !== folder);
  change({ folders, files: shelf().files.filter(({ path }) => !inside(path)), hidden: shelf().hidden.filter((path) => !inside(path)) });
  void rescan();
}

/** Takes a book off the shelf. Its file stays where it is. */
export function putAway(book: ShelfBook) {
  if (book.id !== "")
    forget(book.id);
  if (shelf().files.some(({ path }) => path === book.path))
    change({ hidden: [...shelf().hidden, book.path] });
}

export const toggleFavorite = ({ path }: ShelfBook) => change({
  favorites: shelf().favorites.includes(path) ? shelf().favorites.filter((other) => other !== path) : [...shelf().favorites, path],
});

export function toggleInList(book: ShelfBook, name: string) {
  const list = shelf().lists.find((other) => other.name === name);
  change({
    lists: list?.books.includes(book.path)
      ? shelf().lists.map((other) => other === list ? { ...other, books: other.books.filter((path) => path !== book.path) } : other)
      : withList(shelf().lists, name, [book.path]),
  });
}

export function removeList(name: string) {
  const before = shelf().lists;
  change({ lists: before.filter((list) => list.name !== name) });
  if (shownList() === name)
    shownList.set("");
  toast({ id: "shelf", title: t("已删除书单“{0}”，书还在书架上", name), action: { label: t("撤销"), onAction: () => change({ lists: before }) } });
}

/** The books of the list that is looked at. */
export function listed(all: ShelfBook[]) {
  const list = shelf().lists.find(({ name }) => name === shownList());
  if (!list)
    return all;
  const inside = new Set(list.books);
  return all.filter(({ path }) => inside.has(path));
}

export function openBook(book: ShelfBook) {
  shelfOpen.set(false);
  void openKnown({ path: book.path, title: book.title });
}

export interface About { title: string; author: string; cover: string }

/** The covers seen lately, by path. An empty one is that of a file that has none. */
export const covers = new Map<string, About>();
const MOST_COVERS = 300;
/** Covers are made one after another, the one asked for last first: it is the one that is looked at. */
export const wanted: { path: string; tell: (about: About) => void }[] = [];
let making = false;

export async function makeCovers() {
  if (making)
    return;
  making = true;
  for (let next = wanted.pop(); next; next = wanted.pop()) {
    const { path, tell } = next;
    const about = covers.get(path) ?? await Pdf.cover(path).then((text) => JSON.parse(text) as About, () => ({ title: "", author: "", cover: "" }));
    covers.set(path, about);
    if (covers.size > MOST_COVERS)
      covers.delete(covers.keys().next().value ?? "");
    // The file knows its title better than its name does.
    const file = shelf().files.find((item) => item.path === path);
    if (file && ((about.title !== "" && about.title !== file.title) || (about.author ?? "") !== file.author))
      change({ files: shelf().files.map((item) => item === file ? { ...item, title: about.title || item.title, author: about.author ?? "" } : item) });
    tell(about);
  }
  making = false;
}
