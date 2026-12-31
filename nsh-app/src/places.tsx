import { t } from "./i18n";
import { List, Text, View } from "nsh";
import { Caption, ListItem } from "nsh-omarchy";
import { Pdf } from "ultra-reader-native";
import { documentPath, jumpToPage, openKnown } from "./store";

/** A place in a book that is not open: a page from 0, or -1 and the place in the text of a book. */
export interface Placed {
  page: number;
  place: string;
  before: string;
  text: string;
  after: string;
  /** The color it is marked with, or an empty text. */
  color?: string;
}
export interface Findable { path: string; title: string }
/** A book and how many places it has, or one of these places. */
export type PlaceRow = { book: Findable; count: string } | { book: Findable; found: Placed };

/** Opens a book at a place. Says whether it could be opened. */
export async function openAt(book: Findable, { page, place }: Placed) {
  await openKnown(book);
  if (documentPath() !== book.path)
    return false;
  const there = page >= 0 && place === "" ? page
    : (JSON.parse(await Pdf.locate(JSON.stringify({ position: place, bookmarks: [], highlights: [] }))) as { page: number }).page;
  jumpToPage(there + 1);
  return true;
}

/** Places in many books, by book. */
export function PlaceList(props: { rows: () => PlaceRow[]; onPress: (book: Findable, found: Placed) => void }) {
  return (
    <List
      each={props.rows()} style={{ flex: 1, minHeight: 0 }} estimatedItemSize={36} contentClass="px-6 pb-6"
      keyExtractor={(row, index) => `${row.book.path}:${index}`}
    >
      {(row) => {
        // A row is used again for another one, so nothing about it is kept.
        const found = () => {
          const it = row();
          return "found" in it ? it.found : null;
        };
        const count = () => {
          const it = row();
          return "count" in it ? it.count : "";
        };
        return (
          <If when={found() !== null} else={
            <View class="flex-row items-end gap-3 pb-1" style={{ height: 44 }}>
              <Text class="text-sm font-semibold text-foreground" style={{ numberOfLines: 1, flexShrink: 1 }}>{row().book.title}</Text>
              <Caption>{t("{0} 处", count())}</Caption>
            </View>
          }>
            <ListItem
              style={{ height: 34 }} accessibilityLabel={t("打开 {0}", `${found()?.before ?? ""}${found()?.text ?? ""}${found()?.after ?? ""}`)}
              onPress={() => {
                const place = found();
                if (place)
                  props.onPress(row().book, place);
              }}
            >
              <View class="flex-1 flex-row items-center gap-2" style={{ minWidth: 0 }}>
                <If when={(found()?.color ?? "") !== ""}><View style={{ width: 4, height: 18, backgroundColor: found()?.color ?? "#000000" }} /></If>
                <Text class="flex-1 text-sm text-muted-foreground" style={{ numberOfLines: 1 }}>
                  {found()?.before ?? ""}<Text class="text-sm font-semibold text-foreground">{found()?.text ?? ""}</Text>{found()?.after ?? ""}
                </Text>
              </View>
            </ListItem>
          </If>
        );
      }}
    </List>
  );
}
