import { t } from "./i18n";
import { computed, signal, Text, View } from "nsh";
import { Button, Input } from "nsh-omarchy";
import { library } from "./library";
import { allNotes, findNotes, HIGHLIGHT_COLORS, HIGHLIGHT_NAMES, HIGHLIGHT_PAINT, nameOf } from "./notes";
import type { HighlightColor } from "./notes";
import { openAt, PlaceList } from "./places";
import type { PlaceRow } from "./places";

/** What was marked and written in all books, instead of the books. */
export const allNotesOpen = signal(false);
/** In a list of one line each. */
const LONGEST = 160;

const line = (text: string) => text.replace(/\s+/g, " ").trim().slice(0, LONGEST);

/** The highlights of every book the reader had open, the book read last first. */
export function noteRows(words: string, colors: readonly HighlightColor[]): PlaceRow[] {
  return library().flatMap((item): PlaceRow[] => {
    const notes = allNotes()[item.id];
    if (!notes || item.path === "")
      return [];
    const { highlights } = findNotes(notes, words, colors);
    const book = { path: item.path, title: item.title };
    return highlights.length === 0 ? [] : [
      { book, count: `${highlights.length}` },
      ...[...highlights].sort((a, b) => a.page - b.page).map((it): PlaceRow => ({ book, found: {
        page: it.page, place: it.from ?? "", before: "", text: line(nameOf(it)), after: it.note === "" ? "" : `  ${line(it.note)}`, color: HIGHLIGHT_PAINT[it.color].swatch,
      } })),
    ];
  });
}

export function AllNotes(props: { onOpen: () => void }) {
  const words = signal("");
  const colors = signal<HighlightColor[]>([]);
  const rows = computed(() => noteRows(words(), colors()));
  return (
    <View testID="all-notes" class="flex-1" style={{ minHeight: 0 }}>
      <View class="flex-row items-center gap-3 px-6 pb-2">
        <View style={{ width: 240 }}>
          <Input placeholder={t("筛选笔记")} accessibilityLabel={t("筛选全部笔记")} value={words()} onChange={({ value }) => words.set(value)} />
        </View>
        {HIGHLIGHT_COLORS.map((color) => (
          <View
            role="button" accessibilityLabel={t(HIGHLIGHT_NAMES[color])} accessibilityState={{ selected: colors().includes(color) }}
            class={`items-center justify-center border ${colors().includes(color) ? "border-foreground" : "border-transparent"}`} style={{ width: 24, height: 24 }}
            onPress={() => colors.set(colors().includes(color) ? colors().filter((other) => other !== color) : [...colors(), color])}
          >
            <View style={{ width: 14, height: 14, backgroundColor: HIGHLIGHT_PAINT[color].swatch }} />
          </View>
        ))}
        <View class="flex-1" />
        <Button class="self-center" label={t("返回书架")} size="small" variant="ghost" onPress={() => allNotesOpen.set(false)} />
      </View>
      <If when={rows().length > 0} else={
        <View class="flex-1 items-center justify-center"><Text class="text-sm text-muted-foreground">{t("没有找到笔记")}</Text></View>
      }>
        <PlaceList rows={rows} onPress={(book, found) => {
          props.onOpen();
          void openAt(book, found);
        }} />
      </If>
    </View>
  );
}
