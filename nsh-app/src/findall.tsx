import { t } from "./i18n";
import { List, signal, Text, View } from "nsh";
import { Button, Caption, ListItem } from "nsh-omarchy";
import { Pdf } from "ultra-reader-native";
import { openSearch, setQuery } from "./search";
import { documentPath, jumpToPage, openKnown } from "./store";

/** Of one book: more than these tell no more about whether it is the one. */
const MOST = 20;

interface Found { page: number; place: string; before: string; text: string; after: string }
interface Findable { path: string; title: string }
/** A book and how often it has the words, or one of the places. */
type Row = { book: Findable; count: number } | { book: Findable; found: Found };

/** The words that are looked for in all books, or an empty text while they are not. */
export const wantedWords = signal("");
const rows = signal<Row[]>([]);
/** The number of the search that is shown. */
let current = 0;
const progress = signal({ done: 0, all: 0 });

export function stopFindingAll() {
  current = Pdf.beginSearch();
  wantedWords.set("");
  rows.set([]);
}

/** Looks for words inside the books, one after the other: those read last come first. */
export async function findInAll(words: string, books: Findable[]) {
  const number = Pdf.beginSearch();
  current = number;
  wantedWords.set(words);
  rows.set([]);
  for (const [done, book] of books.entries()) {
    progress.set({ done, all: books.length });
    // A file that cannot be read has nothing to show.
    const found = JSON.parse(await Pdf.searchFile(book.path, words, MOST, number).catch(() => "[]")) as Found[];
    if (number !== current)
      return;
    if (found.length > 0)
      rows.set([...rows(), { book, count: found.length }, ...found.map((one) => ({ book, found: one }))]);
  }
  progress.set({ done: books.length, all: books.length });
}

/** Opens a book at a place, with the words found marked. */
async function open(book: Findable, found: Found) {
  const words = wantedWords();
  await openKnown(book);
  if (documentPath() !== book.path)
    return;
  const page = found.page >= 0 ? found.page
    : (JSON.parse(await Pdf.locate(JSON.stringify({ position: found.place, bookmarks: [], highlights: [] }))) as { page: number }).page;
  jumpToPage(page + 1);
  openSearch();
  setQuery(words);
}

/** What was found, by book. */
export function FoundInAll(props: { onOpen: () => void }) {
  const looking = () => progress().done < progress().all;
  const count = () => rows().filter((row) => "count" in row).length;
  return (
    <View testID="found-in-all" class="flex-1" style={{ minHeight: 0 }}>
      <View class="flex-row items-center gap-3 px-6 pb-2">
        <Text class="text-sm text-foreground">
          {looking() ? t("正在书里搜索“{0}”：{1} / {2}", wantedWords(), progress().done, progress().all) : t("{0} 本书里有“{1}”", count(), wantedWords())}
        </Text>
        <View class="flex-1" />
        <Button label={t("返回书架")} size="small" variant="ghost" onPress={stopFindingAll} />
      </View>
      <List
        each={rows()} style={{ flex: 1, minHeight: 0 }} estimatedItemSize={36} contentClass="px-6 pb-6"
        keyExtractor={(row, index) => `${row.book.path}:${index}`}
      >
        {(row) => {
          const found = () => {
            const it = row();
            return "found" in it ? it.found : null;
          };
          const count = () => {
            const it = row();
            return "count" in it ? it.count : 0;
          };
          return (
            <If when={found() !== null} else={
              <View class="flex-row items-end gap-3 pb-1" style={{ height: 44 }}>
                <Text class="text-sm font-semibold text-foreground" style={{ numberOfLines: 1, flexShrink: 1 }}>{row().book.title}</Text>
                <Caption>{t("{0} 处", `${count()}${count() >= MOST ? "+" : ""}`)}</Caption>
              </View>
            }>
              <ListItem
                style={{ height: 34 }} accessibilityLabel={t("打开 {0}", `${found()?.before ?? ""}${found()?.text ?? ""}${found()?.after ?? ""}`)}
                onPress={() => {
                  const place = found();
                  props.onOpen();
                  if (place)
                    void open(row().book, place);
                }}
              >
                <View class="flex-1 flex-row" style={{ minWidth: 0 }}>
                  <Text class="text-sm text-muted-foreground" style={{ numberOfLines: 1 }}>
                    {found()?.before ?? ""}<Text class="text-sm font-semibold text-foreground">{found()?.text ?? ""}</Text>{found()?.after ?? ""}
                  </Text>
                </View>
              </ListItem>
            </If>
          );
        }}
      </List>
    </View>
  );
}
