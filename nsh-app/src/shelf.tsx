import { t, tr } from "./i18n";
import { keepRecord } from "./keep";
import { computed, effect, Image, List, signal, Storage, Text, View } from "nsh";
import { Menu } from "nsh/desktop";
import { Button, Caption, Dialog, IconButton, Input, Select, Title, toast } from "nsh-omarchy";
import { Pdf } from "ultra-reader-native";
import { AllNotes, allNotesOpen } from "./allnotes";
import { Catalogs, catalogsOpen } from "./catalogs";
import { findInAll, FoundInAll, wantedWords } from "./findall";
import { forget, forgetAll, library } from "./library";
import { Choices, formatDay, interfaceWidth } from "./parts";
import { errorText, openKnown, pages, pickPdf } from "./store";

const STORAGE_KEY = "shelf";
const COVER_WIDTH = 124;
const COVER_HEIGHT = 178;
const TILE_WIDTH = COVER_WIDTH + 20;
const TILE_HEIGHT = COVER_HEIGHT + 62;

export const SORTS = ["recent", "title", "author", "added", "progress"] as const;
export type Sort = typeof SORTS[number];
const SORT_NAMES: Record<Sort, string> = { recent: tr("最近阅读"), title: tr("书名"), author: tr("作者"), added: tr("最近加入"), progress: tr("阅读进度") };
export const FILTERS = ["all", "reading", "unread", "done", "favorite"] as const;
export type Filter = typeof FILTERS[number];
const FILTER_NAMES: Record<Filter, string> = { all: tr("全部"), reading: tr("在读"), unread: tr("未读"), done: tr("读完"), favorite: tr("收藏") };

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
const shelf = signal<Shelf>(EMPTY);
export const shelfOpen = signal(false);
export const toggleShelf = () => shelfOpen.update((open) => !open);
const query = signal("");
const filter = signal<Filter>("all");
const scanning = signal(false);
/** The list that is looked at, or an empty text for all books. */
const shownList = signal("");
/** What is asked for a name now: a new list, with the book it is made for, or one to be renamed. */
const naming = signal<{ list: string; book: string } | null>(null);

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

function change(changes: Partial<Shelf>) {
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

const share = (book: ShelfBook) => book.pageCount === 0 ? 0 : Math.min(1, book.page / book.pageCount);
const isDone = (book: ShelfBook) => book.pageCount > 0 && book.page >= book.pageCount;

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
    toast({ id: "shelf", title: t("书架新增 {0} 本", Math.max(0, books().length - before)), timeout: 2500 });
  } catch (error) {
    toast({ id: "shelf", title: t("无法读取文件夹"), description: errorText(error), kind: "error" });
  }
}

/** Puts a folder that got a new book on the shelf, if it is not there, and looks through it. */
async function takeIn(folder: string) {
  if (!shelf().folders.includes(folder))
    change({ folders: [...shelf().folders, folder] });
  await rescan();
}

function removeFolder(folder: string) {
  const inside = (path: string) => path.startsWith(folder.endsWith("/") ? folder : `${folder}/`);
  const folders = shelf().folders.filter((other) => other !== folder);
  change({ folders, files: shelf().files.filter(({ path }) => !inside(path)), hidden: shelf().hidden.filter((path) => !inside(path)) });
  void rescan();
}

/** Takes a book off the shelf. Its file stays where it is. */
function putAway(book: ShelfBook) {
  if (book.id !== "")
    forget(book.id);
  if (shelf().files.some(({ path }) => path === book.path))
    change({ hidden: [...shelf().hidden, book.path] });
}

const toggleFavorite = ({ path }: ShelfBook) => change({
  favorites: shelf().favorites.includes(path) ? shelf().favorites.filter((other) => other !== path) : [...shelf().favorites, path],
});

function toggleInList(book: ShelfBook, name: string) {
  const list = shelf().lists.find((other) => other.name === name);
  change({
    lists: list?.books.includes(book.path)
      ? shelf().lists.map((other) => other === list ? { ...other, books: other.books.filter((path) => path !== book.path) } : other)
      : withList(shelf().lists, name, [book.path]),
  });
}

function removeList(name: string) {
  const before = shelf().lists;
  change({ lists: before.filter((list) => list.name !== name) });
  shownList.set("");
  toast({ id: "shelf", title: t("已删除书单“{0}”，书还在书架上", name), action: { label: t("撤销"), onAction: () => change({ lists: before }) } });
}

/** The books of the list that is looked at. */
function listed(all: ShelfBook[]) {
  const list = shelf().lists.find(({ name }) => name === shownList());
  if (!list)
    return all;
  const inside = new Set(list.books);
  return all.filter(({ path }) => inside.has(path));
}

function NameDialog() {
  const name = signal("");
  effect(() => {
    const list = naming()?.list ?? "";
    queueMicrotask(() => name.set(list));
  });
  const done = () => {
    const [asked, wanted] = [naming(), name().trim().slice(0, 60)];
    if (!asked || wanted === "")
      return;
    if (asked.list === "")
      change({ lists: withList(shelf().lists, wanted, asked.book === "" ? [] : [asked.book]) });
    else {
      change({ lists: renamed(shelf().lists, asked.list, wanted) });
      shownList.set(wanted);
    }
    naming.set(null);
  };
  return (
    <Dialog
      title={(naming()?.list ?? "") === "" ? t("新建书单") : t("重命名书单")} open={naming() !== null}
      onOpenChange={({ open }) => !open && naming.set(null)}
      footer={[
        <Button label={t("取消")} variant="ghost" onPress={() => naming.set(null)} />,
        <Button label={t("好")} accessibilityLabel={t("确定书单名称")} variant="primary" disabled={name().trim() === ""} onPress={done} />,
      ]}
    >
      <Input autoFocus accessibilityLabel={t("书单名称")} placeholder={t("例如：想读、论文、给孩子的")} value={name()} onChange={({ value }) => name.set(value)} onSubmit={done} />
    </Dialog>
  );
}

export function openBook(book: ShelfBook) {
  shelfOpen.set(false);
  void openKnown({ path: book.path, title: book.title });
}

interface About { title: string; author: string; cover: string }

/** The covers seen lately, by path. An empty one is that of a file that has none. */
const covers = new Map<string, About>();
const MOST_COVERS = 300;
/** Covers are made one after another, the one asked for last first: it is the one that is looked at. */
const wanted: { path: string; tell: (about: About) => void }[] = [];
let making = false;

async function makeCovers() {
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

const COVER_COLORS = ["#3b5b8c", "#5b4b8a", "#2f6f6a", "#8a4b5b", "#6b6a3a", "#4a5568"];

/** As large as fits, in the shape the picture has: a PNG says it in its first bytes. */
function coverSize(cover: string) {
  const head = atob(cover.slice(cover.indexOf(",") + 1).slice(0, 32));
  const side = (from: number) => [0, 1, 2, 3].reduce((sum, at) => sum * 256 + (head.codePointAt(from + at) ?? 0), 0);
  const [width, height] = [side(16), side(20)];
  if (!(width > 0 && height > 0))
    return { width: COVER_WIDTH, height: COVER_HEIGHT };
  const scale = Math.min(COVER_WIDTH / width, COVER_HEIGHT / height);
  return { width: Math.round(width * scale), height: Math.round(height * scale) };
}

function Cover(props: { book: ShelfBook }) {
  const { path } = props.book;
  const about = signal<About | null>(covers.get(path) ?? null);
  if (!about()) {
    const request = { path, tell: (told: About) => about.set(told) };
    wanted.push(request);
    void makeCovers();
  }
  const color = COVER_COLORS[[...path].reduce((sum, letter) => (sum * 31 + (letter.codePointAt(0) ?? 0)) >>> 0, 7) % COVER_COLORS.length];
  return (
    <View class="items-center justify-end" style={{ width: COVER_WIDTH, height: COVER_HEIGHT }}>
      <If when={(about()?.cover ?? "") !== ""} else={
        <View class="self-stretch flex-1 p-3 shadow-md" style={{ backgroundColor: color }}>
          <Text class="text-sm font-semibold" style={{ color: "#ffffff", numberOfLines: 6 }}>{props.book.title}</Text>
        </View>
      }>
        <View class="border border-border" style={coverSize(about()?.cover ?? "")}>
          <Image src={about()?.cover ?? undefined} class="flex-1" style={{ minHeight: 0 }} />
        </View>
      </If>
    </View>
  );
}

function Tile(props: { book: () => ShelfBook }) {
  const book = props.book;
  const showMenu = (at?: { x: number; y: number }) => void Menu.popup([
    { label: t("打开"), onSelect: () => openBook(book()) },
    { label: book().favorite ? t("取消收藏") : t("收藏"), onSelect: () => toggleFavorite(book()) },
    {
      label: t("放进书单"), submenu: [
        ...shelf().lists.map(({ name, books: inside }) => ({ label: name, checked: inside.includes(book().path), onSelect: () => toggleInList(book(), name) })),
        ...(shelf().lists.length > 0 ? [{ type: "separator" as const }] : []),
        { label: t("新建书单…"), onSelect: () => naming.set({ list: "", book: book().path }) },
      ],
    },
    { type: "separator" as const },
    { label: t("从书架移除"), onSelect: () => putAway(book()) },
  ], at);
  return (
    <View
      role="button" accessibilityLabel={t("打开 {0}", book().title)} class="items-center gap-2 p-2 hover:bg-accent/60"
      style={{ width: TILE_WIDTH, height: TILE_HEIGHT }} onPress={() => openBook(book())}
      onContextMenu={({ pagePosition }) => showMenu(pagePosition)}
    >
      {book().path === "" ? null : <Cover book={book()} />}
      <View class="self-stretch gap-1">
        <View class="flex-row items-start">
          <Text class="flex-1 text-xs text-foreground" style={{ numberOfLines: 2 }}>{`${book().favorite ? "★ " : ""}${book().title}`}</Text>
          <IconButton icon="ellipsis" size="small" label={t("更多：{0}", book().title)} style={{ marginTop: -3, marginRight: -8 }} onPress={() => showMenu()} />
        </View>
        <If when={book().pageCount > 0} else={<Text class="text-xs text-muted-foreground" style={{ numberOfLines: 1 }}>{book().author || t("未读")}</Text>}>
          <View class="flex-row items-center gap-2">
            <View class="flex-1 bg-accent" style={{ height: 2 }}>
              <View class="bg-primary" style={{ height: 2, width: `${share(book()) * 100}%` }} />
            </View>
            <Caption>{[`${Math.round(share(book()) * 100)}%`, formatDay(book().readAt)].filter(Boolean).join(" · ")}</Caption>
          </View>
        </If>
      </View>
    </View>
  );
}

/** The books of the reader, or the catalogs to get more from. */
export function Shelf() {
  return (
    <If when={catalogsOpen()} else={<Books />}><Catalogs onKept={takeIn} onOpen={() => shelfOpen.set(false)} /></If>
  );
}

/** What the reader has: every book that was read or lies in one of the folders, with its cover. */
function Books() {
  queueMicrotask(() => void rescan());
  // The tiles reach over the margin by their own, so that what is in them stands below the title.
  const room = () => interfaceWidth() - 2 * SHELF_MARGIN;
  const columns = () => Math.max(2, Math.floor((room() + 8) / (TILE_WIDTH + 8)));
  // What is left of the row goes between the tiles: the last one ends where the bar above does.
  const between = () => Math.max(0, Math.floor((room() - columns() * TILE_WIDTH) / (columns() - 1)));
  const shown = computed(() => arrange(listed(books()), query(), filter(), shelf().sort));
  const rows = computed(() => {
    const count = columns();
    return Array.from({ length: Math.ceil(shown().length / count) }, (_, row) => shown().slice(row * count, (row + 1) * count));
  });
  const showFolders = () => void Menu.popup([
    { label: t("添加文件夹…"), onSelect: () => void addFolder() },
    { label: t("重新扫描"), onSelect: () => void rescan() },
    ...(shelf().folders.length > 0 ? [{ type: "separator" as const }] : []),
    ...shelf().folders.map((folder) => ({ label: t("不再显示 {0}", folder), onSelect: () => removeFolder(folder) })),
  ]);
  const searchInside = () => {
    if (query().trim() !== "")
      void findInAll(query().trim(), arrange(listed(books()), "", filter(), shelf().sort));
  };
  return (
    <View testID="shelf" class="flex-1 self-stretch" style={{ minHeight: 0 }}>
      <View class="flex-row items-center gap-3 px-6 pt-5 pb-3" style={{ flexWrap: "wrap" }}>
        <Title>{t("书架")}</Title>
        <Caption>{t("{0} 本", shown().length)}</Caption>
        <View class="flex-1" />
        <View style={{ width: 200 }}>
          <Input placeholder={t("搜索书名、作者")} accessibilityLabel={t("搜索书架")} value={query()} onChange={({ value }) => query.set(value)} onSubmit={searchInside} />
        </View>
        <View style={{ width: 176 }}>
          <Select
            class="self-stretch" accessibilityLabel={t("排序")} value={shelf().sort} items={SORTS.map((value) => ({ value, label: t(SORT_NAMES[value]) }))}
            onChange={({ value }) => change({ sort: value as Sort })}
          />
        </View>
        <Button class="self-center" label={t("文件夹")} icon="folder" onPress={showFolders} />
        <Button class="self-center" label={t("书库")} icon="search" onPress={() => catalogsOpen.set(true)} />
        <Button class="self-center" label={t("打开文件…")} accessibilityLabel={t("选择文件")} icon="plus" variant="primary" onPress={() => {
          shelfOpen.set(false);
          void pickPdf();
        }} />
        <If when={pages().length > 0}><IconButton class="self-center" icon="x" label={t("关闭书架")} onPress={() => shelfOpen.set(false)} /></If>
      </View>
      <If when={wantedWords() === "" && !allNotesOpen()}>
        <View class="flex-row items-center px-6 pb-2">
          <Choices small label={t("筛选书架")} value={filter()} onChange={(value) => filter.set(value)} items={FILTERS.map((value) => ({ value, label: t(FILTER_NAMES[value]) }))} />
          <If when={shelf().lists.length > 0}>
            <View class="flex-row items-center gap-1 pl-3">
              <View style={{ width: 168 }}>
                <Select
                  class="self-stretch" size="small" accessibilityLabel={t("书单")} value={shownList() === "" ? ALL_LISTS : shownList()}
                  items={[{ value: ALL_LISTS, label: t("所有书单") }, ...shelf().lists.map(({ name, books: inside }) => ({ value: name, label: `${name} · ${inside.length}` }))]}
                  onChange={({ value }) => shownList.set(value === ALL_LISTS ? "" : value ?? "")}
                />
              </View>
              <If when={shownList() !== ""}>
                <IconButton class="self-center" icon="ellipsis" size="small" label={t("管理书单")} onPress={() => void Menu.popup([
                  { label: t("重命名书单…"), onSelect: () => naming.set({ list: shownList(), book: "" }) },
                  { label: t("删除书单"), onSelect: () => removeList(shownList()) },
                ])} />
              </If>
            </View>
          </If>
          <View class="flex-1" />
          <If when={query().trim() !== ""}>
            <Button class="self-center" label={t("在书里搜索“{0}”", query().trim())} icon="search" size="small" variant="ghost" onPress={searchInside} />
          </If>
          <If when={library().length > 0}>
            <Button class="self-center" label={t("全部笔记")} size="small" variant="ghost" onPress={() => allNotesOpen.set(true)} />
            <Button class="self-center" label={t("清除阅读记录")} size="small" variant="ghost" onPress={() => {
              const undo = forgetAll();
              toast({ id: "forgotten", title: t("已清除阅读记录"), action: { label: t("撤销"), onAction: undo } });
            }} />
          </If>
        </View>
      </If>
      <If when={wantedWords() === "" && allNotesOpen()}><AllNotes onOpen={() => shelfOpen.set(false)} /></If>
      <If when={wantedWords() !== ""}><FoundInAll onOpen={() => shelfOpen.set(false)} /></If>
      <If when={wantedWords() === "" && !allNotesOpen() && shown().length === 0}>
        <View class="flex-1 items-center justify-center"><Caption>{scanning() ? t("正在查找…") : t("这里还没有书")}</Caption></View>
      </If>
      <If when={wantedWords() === "" && !allNotesOpen() && shown().length > 0}>
        <List
          each={rows()} style={{ flex: 1, minHeight: 0 }} estimatedItemSize={TILE_HEIGHT + 12} contentClass="px-4 pb-6 gap-3"
          keyExtractor={(row) => row.map(({ path }) => path).join("\n")}
        >
          {(row) => <View class="flex-row" style={{ gap: between() }}>{row().map((_, index) => <Tile book={() => row()[index] ?? NO_BOOK} />)}</View>}
        </List>
      </If>
      <NameDialog />
    </View>
  );
}

const ALL_LISTS = "\n";
const SHELF_MARGIN = 16;
const NO_BOOK: ShelfBook = { path: "", title: "", author: "", id: "", page: 0, pageCount: 0, readAt: 0, added: 0, favorite: false };
