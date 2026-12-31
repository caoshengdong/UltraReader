import { t } from "./i18n";
import { keepRecord } from "./keep";
import { batch, Image, List, signal, Storage, Text, View } from "nsh";
import { Menu } from "nsh/desktop";
import { Button, Caption, Dialog, IconButton, Input, ListItem, Title, toast } from "nsh-omarchy";
import { Pdf } from "ultra-reader-native";
import { errorText, openKnown } from "./store";

const STORAGE_KEY = "catalogs";
const MOST_BYTES = 300 * 1024 * 1024;
/** The kinds of files that can be read, the best first, and how they are called on the disk. */
const KINDS: [type: string, extension: string][] = [
  ["application/epub+zip", "epub"], ["application/x-mobi8-ebook", "azw3"], ["application/pdf", "pdf"], ["application/x-mobipocket-ebook", "mobi"],
  ["application/x-fictionbook+xml", "fb2"], ["application/fb2+zip", "fb2"], ["application/vnd.comicbook+zip", "cbz"], ["application/x-cbz", "cbz"],
];

/** `search` is where to search with `{searchTerms}` in it, for a catalog that says it wrongly or not at all. */
interface Source { name: string; url: string; search?: string }
interface Entry { title: string; author: string; summary: string; page: string; cover: string; files: [type: string, address: string][] }
interface Answer { title: string; next: string; search: string; searchDescription: string; entries: Entry[] }
interface Page { url: string; title: string; next: string; entries: Entry[] }

const GUTENBERG: Source = {
  name: "Project Gutenberg", url: "https://www.gutenberg.org/ebooks.opds/", search: "https://www.gutenberg.org/ebooks/search.opds/?query={searchTerms}",
};

/** What the shelf does with a book: puts the folder it lies in on the shelf, and makes room for it when it is opened. */
interface Shelving { onKept: (folder: string) => Promise<void>; onOpen: () => void }

/** An address without the name and password that may be in it. */
export const plainAddress = (url: string) => url.replace(/^(https?:\/\/)[^/?#]*@/i, "$1");
const isWeb = (url: string) => /^https?:\/\/[^/]/i.test(url);

function read(value: unknown): { sources: Source[]; folder: string } {
  const saved = value as { sources?: unknown; folder?: unknown } | null;
  const sources = Array.isArray(saved?.sources) ? saved.sources as Partial<Source>[] : null;
  return {
    folder: typeof saved?.folder === "string" ? saved.folder : "",
    sources: sources?.filter((it): it is Source => typeof it?.name === "string" && typeof it.url === "string" && isWeb(it.url))
      .map(({ name, url, search }) => ({ name, url, ...(typeof search === "string" ? { search } : {}) })) ?? [GUTENBERG],
  };
}

const saved = signal(read(null));
export const catalogsOpen = signal(false);
const source = signal<Source | null>(null);
/** The pages gone through, the one that is shown last. */
const trail = signal<Page[]>([]);
const loading = signal(false);
const failure = signal("");
const searchTemplate = signal("");
const words = signal("");
const adding = signal(false);
/** The addresses of the files that are being fetched. */
const fetching = signal<string[]>([]);
let turn = 0;

export async function loadCatalogs() {
  try {
    saved.set(read(JSON.parse(await Storage.getItem(STORAGE_KEY) ?? "null")));
  } catch {
    // What cannot be read is as good as nothing.
  }
}

/** Takes in the catalogs of a backup that are not here. */
export function joinCatalogs(value: unknown) {
  const here = new Set(saved().sources.map(({ url }) => url));
  keep({ sources: [...saved().sources, ...read(value).sources.filter(({ url }) => !here.has(url))] });
}

function keep(change: Partial<ReturnType<typeof saved>>) {
  saved.set({ ...saved(), ...change });
  void keepRecord(STORAGE_KEY, saved());
}

async function load(url: string): Promise<Response> {
  if (!isWeb(url))
    throw new Error(t("不支持的地址"));
  const response = await fetch(url);
  if (!response.ok)
    throw new Error(t("服务器回答 {0}", response.status));
  return response;
}

/** Shows a page of the catalog: after the one there is, or as more of it. */
async function show(url: string, more = false) {
  const own = ++turn;
  batch(() => {
    loading.set(true);
    failure.set("");
  });
  try {
    const answer = JSON.parse(await Pdf.readCatalog(await (await load(url)).text())) as Answer | null;
    if (own !== turn)
      return;
    if (!answer)
      throw new Error(t("这个地址不是书库（OPDS）"));
    const resolve = (address: string) => address === "" || address.startsWith("data:") ? address : new URL(address, url).toString();
    const entries = answer.entries.map((entry) => ({
      ...entry, page: resolve(entry.page), cover: resolve(entry.cover), files: entry.files.map(([type, address]): [string, string] => [type, resolve(address)]),
    }));
    const next = resolve(answer.next);
    const last = trail().at(-1);
    batch(() => {
      trail.set(more && last
        ? [...trail().slice(0, -1), { ...last, next, entries: [...last.entries, ...entries] }]
        : [...trail(), { url, title: answer.title, next, entries }]);
      if (answer.search !== "" && searchTemplate() === "")
        // An address with braces in it is not made whole before the words are in.
        searchTemplate.set(answer.search.startsWith("http") ? answer.search : new URL("/", url).toString().replace(/\/$/, "") + (answer.search.startsWith("/") ? "" : "/") + answer.search);
    });
    if (searchTemplate() === "" && answer.searchDescription !== "") {
      const template = Pdf.searchAddress(await load(resolve(answer.searchDescription)).then((it) => it.text(), () => ""));
      if (own === turn && isWeb(template))
        searchTemplate.set(template);
    }
  } catch (error) {
    if (own === turn)
      failure.set(errorText(error));
  } finally {
    if (own === turn)
      loading.set(false);
  }
}

function enter(it: Source) {
  batch(() => {
    source.set(it);
    trail.set([]);
    words.set("");
    searchTemplate.set(it.search ?? "");
  });
  void show(it.url);
}

function back() {
  ++turn;
  batch(() => {
    loading.set(false);
    failure.set("");
    if (trail().length > 1) {
      trail.set(trail().slice(0, -1));
    } else {
      trail.set([]);
      source.set(null);
    }
  });
}

const searchCatalog = () => {
  if (words().trim() !== "" && searchTemplate() !== "")
    void show(searchTemplate().replace("{searchTerms}", encodeURIComponent(words().trim())).replace(/\{[^}]*\}/g, ""));
};

/** The file of a book to fetch, or null when there is none that can be read. */
function best(entry: Entry) {
  for (const [type, extension] of KINDS) {
    const file = entry.files.find(([kind]) => (kind.split(";")[0] ?? "").trim() === type);
    if (file)
      return { url: file[1], extension };
  }
  return null;
}

/** As base64, piece by piece: a book is too long for one call. */
function base64(bytes: Uint8Array) {
  const PIECE = 0x6000;
  const parts: string[] = [];
  for (let at = 0; at < bytes.length; at += PIECE)
    parts.push(btoa(String.fromCharCode(...bytes.subarray(at, at + PIECE))));
  return parts.join("");
}

/** Fetches a book into the reader's folder and puts it on the shelf. */
async function download(entry: Entry, { onKept, onOpen }: Shelving) {
  const file = best(entry);
  if (!file || fetching().includes(file.url))
    return;
  try {
    const folder = saved().folder || await Pdf.pickFolder(t("选择放书的文件夹"));
    if (folder === "")
      return;
    keep({ folder });
    fetching.set([...fetching(), file.url]);
    const response = await load(file.url);
    if (Number(response.headers.get("content-length") ?? 0) > MOST_BYTES)
      throw new Error(t("文件太大"));
    const bytes = await response.bytes();
    if (bytes.length > MOST_BYTES)
      throw new Error(t("文件太大"));
    // A page that asks to sign in is no book.
    if ((response.headers.get("content-type") ?? "").startsWith("text/html"))
      throw new Error(t("服务器给的不是书"));
    const path = await Pdf.keepBook(folder, entry.title, file.extension, base64(bytes));
    await onKept(folder);
    toast({
      id: "book-kept", title: t("已下载《{0}》", entry.title), kind: "success",
      action: { label: t("打开"), onAction: () => {
        catalogsOpen.set(false);
        onOpen();
        void openKnown({ path, title: entry.title });
      } },
    });
  } catch (error) {
    toast({ id: "book-kept", title: t("下载失败"), description: errorText(error), kind: "error" });
  } finally {
    fetching.set(fetching().filter((url) => url !== file.url));
  }
}

function AddCatalog() {
  const address = signal("");
  const close = () => batch(() => {
    adding.set(false);
    address.set("");
  });
  const url = () => /^[a-z]+:/i.test(address().trim()) ? address().trim() : `https://${address().trim()}`;
  const submit = () => {
    if (address().trim() === "" || !isWeb(url()))
      return;
    const added = { name: plainAddress(url()).replace(/^https?:\/\/(www\.)?/i, "").replace(/\/$/, ""), url: url() };
    keep({ sources: [...saved().sources.filter((it) => it.url !== added.url), added] });
    close();
    enter(added);
  };
  return (
    <Dialog
      title={t("添加书库")} description={t("填写 OPDS 书库的地址，例如自己电脑上 calibre 的地址。")} open={adding()}
      onOpenChange={({ open }) => open || close()}
      footer={[
        <Button label={t("取消")} variant="ghost" onPress={close} />,
        <Button label={t("添加")} variant="primary" disabled={address().trim() === ""} onPress={submit} />,
      ]}
    >
      <Input autoFocus accessibilityLabel={t("书库地址")} placeholder="https://" value={address()} onChange={({ value }) => address.set(value)} onSubmit={submit} />
    </Dialog>
  );
}

function Sources() {
  return (
    <View class="px-4 gap-1">
      {saved().sources.map((it) => (
        <View class="flex-row items-center gap-2">
          <ListItem class="flex-1" style={{ height: 52 }} accessibilityLabel={t("打开书库 {0}", it.name)} onPress={() => enter(it)}>
            <View class="flex-1 gap-1" style={{ minWidth: 0 }}>
              <Text class="text-sm text-foreground" style={{ numberOfLines: 1 }}>{it.name}</Text>
              <Text class="text-xs text-muted-foreground" style={{ numberOfLines: 1 }}>{plainAddress(it.url)}</Text>
            </View>
          </ListItem>
          <IconButton class="self-center" icon="ellipsis" size="small" label={t("更多：{0}", it.name)} onPress={() => void Menu.popup([
            { label: t("移除书库"), onSelect: () => keep({ sources: saved().sources.filter((other) => other.url !== it.url) }) },
          ])} />
        </View>
      ))}
      <View class="flex-row pt-3"><Button label={t("添加书库…")} icon="plus" size="small" variant="ghost" onPress={() => adding.set(true)} /></View>
    </View>
  );
}

/** A row is used again for another entry, so nothing about it is kept. */
function EntryRow(props: { entry: () => Entry; shelving: Shelving }) {
  const { entry } = props;
  const file = () => best(entry());
  const state = () => fetching().includes(file()?.url ?? "") ? t("正在下载…") : file()?.extension.toUpperCase() ?? (entry().page === "" ? t("没有能读的格式") : "›");
  return (
    <ListItem
      style={{ height: 84 }} accessibilityLabel={file() ? t("下载 {0}", entry().title) : t("查看 {0}", entry().title)}
      onPress={() => file() ? void download(entry(), props.shelving) : entry().page !== "" && void show(entry().page)}
    >
      <View class="flex-1 flex-row items-center gap-3" style={{ minWidth: 0 }}>
        <If when={isWeb(entry().cover)}><Image src={entry().cover} style={{ width: 44, height: 64 }} /></If>
        <View class="flex-1 gap-1" style={{ minWidth: 0 }}>
          <Text class="text-sm font-medium text-foreground" style={{ numberOfLines: 1 }}>{entry().title}</Text>
          <Text class="text-xs text-muted-foreground" style={{ numberOfLines: 2 }}>
            {[entry().author, entry().summary].filter((text) => text !== "").join(" · ")}
          </Text>
        </View>
        <Caption>{state()}</Caption>
      </View>
    </ListItem>
  );
}

/** Catalogs on the web to get books from. Nothing is asked of them before the reader opens one. */
export function Catalogs(props: Shelving) {
  const page = () => trail().at(-1);
  return (
    <View testID="catalogs" class="flex-1 self-stretch" style={{ minHeight: 0 }}>
      <View class="flex-row items-center gap-3 px-6 pt-5 pb-3">
        <IconButton class="self-center" style={{ marginLeft: -8 }} icon="chevron-left" label={source() ? t("上一页") : t("返回书架")} onPress={() => source() ? back() : catalogsOpen.set(false)} />
        <Title>{source()?.name ?? t("书库")}</Title>
        <View class="flex-1" style={{ minWidth: 0 }}><Caption>{trail().length > 1 ? page()?.title ?? "" : ""}</Caption></View>
        <If when={source() !== null && searchTemplate() !== ""}>
          <View style={{ width: 240 }}>
            <Input placeholder={t("在书库里搜索")} accessibilityLabel={t("在书库里搜索")} value={words()} onChange={({ value }) => words.set(value)} onSubmit={searchCatalog} />
          </View>
        </If>
      </View>
      <If when={source() === null}><Sources /></If>
      <If when={failure() !== ""}>
        <View class="px-6 py-4 gap-2"><Text class="text-sm text-foreground">{t("打不开书库")}</Text><Caption>{failure()}</Caption></View>
      </If>
      <If when={source() !== null && (page()?.entries.length ?? 0) > 0}>
        <List
          each={page()?.entries ?? []} style={{ flex: 1, minHeight: 0 }} estimatedItemSize={84} contentClass="px-6 pb-3"
          keyExtractor={(entry, index) => `${trail().length}:${index}:${entry.title}`}
        >
          {(entry) => <EntryRow entry={entry} shelving={props} />}
        </List>
      </If>
      <If when={source() !== null}>
        <View class="flex-row items-center justify-center gap-3 px-6 py-2" style={{ minHeight: 44 }}>
          <If when={loading()}><Caption>{t("正在读取书库…")}</Caption></If>
          <If when={!loading() && failure() === "" && page()?.entries.length === 0}><Caption>{t("没有结果")}</Caption></If>
          <If when={!loading() && (page()?.next ?? "") !== ""}>
            <Button class="self-center" label={t("更多")} size="small" variant="ghost" onPress={() => void show(page()?.next ?? "", true)} />
          </If>
        </View>
      </If>
      <AddCatalog />
    </View>
  );
}
