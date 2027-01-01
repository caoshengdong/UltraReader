import { t } from "./i18n";
import { computed, List, signal, Text, View } from "nsh";
import type { ListRef } from "nsh";
import { windowState } from "nsh/desktop";
import { Caption, Icon, IconButton, ListItem } from "nsh-omarchy";
import { PageImage } from "ultra-reader-native";
import { bookmarkOn, highlightsOn } from "./notes";
import {
  currentPage, currentSpread, documentTitle, documentVersion, pageVersion, drawnColors, jumpToPage, paperColor, pages, rotation, tidyLabel,
} from "./store";
import { interfaceWidth } from "./parts";

const PAGE_WIDTH = 150;
const PAGE_HEIGHT = 200;
const TILE_WIDTH = PAGE_WIDTH + 20;
const TILE_HEIGHT = PAGE_HEIGHT + 44;

/** All pages of the document lie beside one another. */
export const overviewOpen = signal(false);

export function toggleOverview() {
  if (overviewOpen() || pages().length > 0)
    overviewOpen.update((open) => !open);
}

function go(page: number) {
  overviewOpen.set(false);
  jumpToPage(page);
}

function PageTile(props: { index: () => number }) {
  const size = () => {
    const page = pages()[props.index()] ?? { width: 1, height: 1 };
    const [width, height] = rotation() % 180 === 0 ? [page.width, page.height] : [page.height, page.width];
    const scale = Math.min(PAGE_WIDTH / width, PAGE_HEIGHT / height);
    return { width: Math.round(width * scale), height: Math.round(height * scale) };
  };
  const label = () => tidyLabel(props.index() + 1);
  const notes = () => highlightsOn(props.index()).length;
  return (
    <ListItem
      selected={currentSpread().includes(props.index())} accessibilityLabel={t("跳到第 {0} 页", props.index() + 1)}
      style={{ width: TILE_WIDTH, height: TILE_HEIGHT }} onPress={() => go(props.index() + 1)}
    >
      <View class="items-center gap-2 p-1">
        <View class="items-center justify-center" style={{ width: PAGE_WIDTH, height: PAGE_HEIGHT }}>
          <PageImage
            page={props.index()} width={PAGE_WIDTH} height={PAGE_HEIGHT} rotation={rotation()} pixelRatio={windowState()?.scaleFactor ?? 1}
            colors={drawnColors()} version={pageVersion()}
            class="border border-border" style={{ width: size().width, height: size().height, backgroundColor: paperColor() }}
          />
        </View>
        <View class="flex-row items-center gap-2">
          <If when={bookmarkOn(props.index()) !== undefined}><Icon name="star" size={12} class="text-foreground" /></If>
          <Caption>{label() === "" ? `${props.index() + 1}` : `${label()} · ${props.index() + 1}`}</Caption>
          <If when={notes() > 0}>
            <View class="flex-row items-center gap-1"><Icon name="pencil" size={12} /><Caption>{`${notes()}`}</Caption></View>
          </If>
        </View>
      </View>
    </ListItem>
  );
}

/** All pages at a glance, to find one by its look. */
export function Overview() {
  let list: ListRef | null = null;
  const columns = () => Math.max(2, Math.floor((interfaceWidth() - 48) / (TILE_WIDTH + 8)));
  const rows = computed(() => {
    const count = columns();
    const indexes = pages().map((_, index) => index);
    return Array.from({ length: Math.ceil(indexes.length / count) }, (_, row) => indexes.slice(row * count, (row + 1) * count));
  });
  const first = Math.max(0, Math.floor((currentPage() - 1) / columns()));
  // The row of the open page stands in the middle, not at the edge.
  setTimeout(() => list?.scrollToIndex({ index: first, viewPosition: 0.4, animated: false }), 30);
  return (
    <View testID="overview" class="flex-1 bg-background" style={{ minHeight: 0 }}>
      <View class="flex-row items-center justify-between gap-3 px-6 py-3">
        <Text class="flex-1 text-base font-semibold text-foreground" style={{ numberOfLines: 1 }}>{documentTitle()}</Text>
        <Caption>{t("{0} 页", pages().length)}</Caption>
        <IconButton class="self-center" icon="x" label={t("关闭页面一览")} onPress={() => overviewOpen.set(false)} />
      </View>
      <List
        ref={(node) => { list = node; }}
        each={rows()} style={{ flex: 1, minHeight: 0 }} estimatedItemSize={TILE_HEIGHT + 12} contentClass="px-6 pb-6 gap-3"
        keyExtractor={(row) => `${documentVersion()}:${row[0]}:${row.length}`}
      >
        {(row) => (
          <View class="flex-row justify-center gap-2">
            {Array.from({ length: columns() }, (_, at) => (
              <If when={row()[at] !== undefined} else={<View style={{ width: TILE_WIDTH }} />}>
                <PageTile index={() => row()[at] ?? 0} />
              </If>
            ))}
          </View>
        )}
      </List>
    </View>
  );
}
