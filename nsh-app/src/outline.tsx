import { t } from "./i18n";
import { computed, effect, List, signal, Text, untracked, View } from "nsh";
import type { ListRef } from "nsh";
import { Caption, Icon, IconButton, Input, ListItem } from "nsh-omarchy";
import { currentPage, documentId, documentVersion, jumpToPage, outline, outlineMade } from "./store";
import type { OutlineItem } from "./types";

/** From this many headings on, the outline can be filtered. */
const MANY = 12;

/** The headings folded together, by their place in the outline. */
const folded = signal<ReadonlySet<number>>(new Set());
const filter = signal("");

const hasChildren = (items: OutlineItem[], index: number) => (items[index + 1]?.depth ?? -1) > items[index].depth;

/** The headings to show, by their place in the outline: without those inside a folded one, or with those that are named so. */
export function shownHeadings(items: OutlineItem[], closed: ReadonlySet<number>, text: string) {
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  if (words.length > 0)
    return items.flatMap((item, index) => words.every((word) => item.title.toLowerCase().includes(word)) ? [index] : []);
  const shown: number[] = [];
  let hidden = Infinity;
  items.forEach((item, index) => {
    if (item.depth > hidden)
      return;
    hidden = closed.has(index) ? item.depth : Infinity;
    shown.push(index);
  });
  return shown;
}

/** The last heading at or before a page, counted from 1, or -1. */
export function headingAt(items: OutlineItem[], page: number) {
  return items.reduce((last, item, index) =>
    item.page >= 0 && item.page < page && item.page >= (items[last]?.page ?? -1) ? index : last, -1);
}

function fold(index: number) {
  const next = new Set(folded());
  if (!next.delete(index))
    next.add(index);
  folded.set(next);
}

const foldable = computed(() => outline().flatMap((_, index) => hasChildren(outline(), index) ? [index] : []));

export function Outline() {
  let list: ListRef | null = null;
  let lastId = documentId();
  effect(() => {
    if (documentId() === lastId)
      return;
    lastId = documentId();
    folded.set(new Set());
    filter.set("");
  });
  const rows = computed(() => shownHeadings(outline(), folded(), filter()));
  /** The heading the reader is under, or the folded one that has it inside. */
  const here = computed(() => {
    const heading = headingAt(outline(), currentPage());
    return filter().trim() === "" ? rows().filter((index) => index <= heading).at(-1) ?? -1 : heading;
  });
  effect(() => {
    // The outline follows the reading.
    const row = rows().indexOf(here());
    if (row >= 0)
      untracked(() => setTimeout(() => list?.scrollToIndex({ index: row, viewPosition: 0.4, animated: false }), 30));
  });
  return (
    <View class="flex-1" style={{ minHeight: 0 }}>
      <If when={outline().length >= MANY || foldable().length > 0}>
        <View class="flex-row items-center gap-1 px-2 pt-2">
          <View class="flex-1" style={{ minWidth: 0 }}>
            <If when={outline().length >= MANY}>
              <Input
                size="small" placeholder={t("筛选目录")} accessibilityLabel={t("筛选目录")} value={filter()}
                onChange={({ value }) => filter.set(value)}
                onSubmit={() => {
                  const first = outline()[rows()[0]];
                  if (first && first.page >= 0)
                    jumpToPage(first.page + 1);
                }}
              />
            </If>
          </View>
          <If when={foldable().length > 0}>
            <IconButton
              size="small" icon={folded().size > 0 ? "chevron-down" : "chevron-up"} label={folded().size > 0 ? t("全部展开") : t("全部折叠")}
              onPress={() => folded.set(folded().size > 0 ? new Set() : new Set(foldable()))}
            />
          </If>
        </View>
      </If>
      <List
        ref={(node) => { list = node; }}
        each={rows()} style={{ flex: 1, minHeight: 0 }} estimatedItemSize={30} contentClass="p-2"
        keyExtractor={(index) => `${documentVersion()}:${index}`}
      >
        {(row) => {
          const item = () => outline()[row()] ?? { title: "", page: -1, depth: 0 };
          const parent = () => filter().trim() === "" && hasChildren(outline(), row());
          return (
            <ListItem
              selected={here() === row()} disabled={item().page < 0 && !parent()}
              accessibilityLabel={t("目录：{0}", item().title)}
              onPress={() => item().page >= 0 ? jumpToPage(item().page + 1) : fold(row())}
            >
              <View class="flex-1 flex-row items-center gap-1" style={{ minWidth: 0, paddingLeft: filter().trim() === "" ? Math.min(item().depth, 6) * 12 : 0 }}>
                <If when={foldable().length > 0 && filter().trim() === ""}>
                  <If when={parent()} else={<View style={{ width: 16 }} />}>
                    <View
                      role="button" accessibilityLabel={folded().has(row()) ? t("展开 {0}", item().title) : t("折叠 {0}", item().title)}
                      class="items-center justify-center hover:bg-accent" style={{ width: 16, height: 16 }} onPress={() => fold(row())}
                    >
                      <Icon name={folded().has(row()) ? "chevron-right" : "chevron-down"} size={12} />
                    </View>
                  </If>
                </If>
                <Text class="flex-1 text-xs text-foreground" style={{ numberOfLines: 1 }}>{item().title || t("（无标题）")}</Text>
              </View>
              <Caption>{item().page >= 0 ? `${item().page + 1}` : ""}</Caption>
            </ListItem>
          );
        }}
      </List>
      <If when={outlineMade()}>
        <View class="border-t border-border px-3 py-2"><Caption>{t("根据标题自动生成，可能不完整。")}</Caption></View>
      </If>
    </View>
  );
}
