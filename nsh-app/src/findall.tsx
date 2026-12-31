import { t } from "./i18n";
import { signal, Text, View } from "nsh";
import { Button } from "nsh-omarchy";
import { Pdf } from "ultra-reader-native";
import { openAt, PlaceList } from "./places";
import type { Findable, Placed, PlaceRow } from "./places";
import { openSearch, setQuery } from "./search";

/** Of one book: more than these tell no more about whether it is the one. */
const MOST = 20;

/** The words that are looked for in all books, or an empty text while they are not. */
export const wantedWords = signal("");
const rows = signal<PlaceRow[]>([]);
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
    const found = JSON.parse(await Pdf.searchFile(book.path, words, MOST, number).catch(() => "[]")) as Placed[];
    if (number !== current)
      return;
    if (found.length > 0)
      rows.set([...rows(), { book, count: `${found.length}${found.length >= MOST ? "+" : ""}` }, ...found.map((one) => ({ book, found: one }))]);
  }
  progress.set({ done: books.length, all: books.length });
}

/** Opens a book at a place, with the words found marked. */
async function open(book: Findable, found: Placed) {
  const words = wantedWords();
  if (await openAt(book, found)) {
    openSearch();
    setQuery(words);
  }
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
        <Button class="self-center" label={t("返回书架")} size="small" variant="ghost" onPress={stopFindingAll} />
      </View>
      <PlaceList rows={rows} onPress={(book, found) => {
        props.onOpen();
        void open(book, found);
      }} />
    </View>
  );
}
