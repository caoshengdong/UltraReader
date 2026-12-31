import { t } from "./i18n";
import { Drawings } from "./draw";
import { batch, effect, List, signal, untracked, View } from "nsh";
import type { ListRef } from "nsh";
import { windowState } from "nsh/desktop";
import { Button, Caption, IconButton } from "nsh-omarchy";
import { PageImage } from "ultra-reader-native";
import { linksOf, linkUnder } from "./links";
import type { PageLink } from "./links";
import { HIGHLIGHT_PAINT, highlightsOn, markedPart } from "./notes";
import {
  besideSpace, currentPage, documentId, documentVersion, pageVersion, drawnColors, jumpToPage, linkRequest, paperColor, pages, rotation,
} from "./store";
import { interfaceWidth } from "./parts";
import type { PageInfo } from "./types";

const PADDING = 12;
const GAP = 12;

/** The page shown beside the document, from 1. 0 while nothing is. */
export const besidePage = signal(0);
/** Where the second view was before it followed a link. */
const before = signal<number[]>([]);
/** The page it is to show next: the list moves there, and tells of its own moves through `besidePage`. */
const wanted = signal({ page: 0 });

export function showBeside(page: number) {
  if (page < 1 || page > pages().length)
    return;
  if (besidePage() > 0 && besidePage() !== page)
    before.update((places) => [...places.slice(-49), besidePage()]);
  besidePage.set(page);
  wanted.set({ page: page });
}

export function closeBeside() {
  besidePage.set(0);
  wanted.set({ page: 0 });
  before.set([]);
  besideSpace.set(0);
}

/** A second view of the same document: a figure, a formula or the notes stay in sight while reading on. */
export const toggleBeside = () => besidePage() > 0 ? closeBeside() : showBeside(currentPage());

/** Shows here what the document shows, and there what was here. */
function swap() {
  const [here, there] = [besidePage(), currentPage()];
  besidePage.set(there);
  wanted.set({ page: there });
  jumpToPage(here);
}

/** Another document has other pages. */
export function watchBeside() {
  let id = untracked(documentId);
  effect(() => {
    const now = documentId();
    if (now !== id)
      queueMicrotask(closeBeside);
    id = now;
  });
}

/** How large a page is drawn in a view that is `width` wide. */
export function besideSize(page: PageInfo | undefined, width: number, angle: number) {
  const { width: across = 1, height: down = 1 } = page ?? {};
  const [wide, high] = angle % 180 === 0 ? [across, down] : [down, across];
  const shown = Math.max(1, Math.floor(width) - 2 * PADDING);
  return { width: shown, height: Math.max(1, Math.round(shown * high / wide)) };
}

function BesidePage(props: { index: () => number; width: () => number }) {
  const size = () => besideSize(pages()[props.index()], props.width(), rotation());
  const pointed = signal<PageLink | null>(null);
  // Marks and links are told for the page as it lies: a rotated one is only shown.
  const upright = () => rotation() === 0;
  const linkAt = (position: { x: number; y: number }) => upright()
    ? linkUnder(props.index(), { x: position.x / size().width, y: position.y / size().height }) : null;
  return (
    <View
      testID={`beside-page-${props.index() + 1}`} accessibilityLabel={t("旁边的第 {0} 页", props.index() + 1)} class="shadow-md"
      style={{ ...size(), backgroundColor: paperColor(), cursor: pointed() ? "pointer" : "default" }}
      onMouseEnter={() => void linksOf(props.index())}
      onMouseMove={({ position }) => {
        const link = linkAt(position);
        if (link !== pointed())
          pointed.set(link);
      }}
      onMouseLeave={() => pointed.set(null)}
      onPress={({ position }) => {
        const link = linkAt(position);
        if (link && link.page >= 0)
          showBeside(link.page + 1);
        else if (link && /^(https?|mailto):/i.test(link.address))
          linkRequest.set(link.address);
      }}
    >
      <PageImage
        page={props.index()} width={size().width} height={size().height} rotation={rotation()} pixelRatio={windowState()?.scaleFactor ?? 1}
        colors={drawnColors()} version={pageVersion()} style={size()}
      />
      <If when={upright()}>
        <View class="absolute" style={{ left: 0, top: 0, right: 0, bottom: 0, pointerEvents: "none" }}>
          {highlightsOn(props.index()).filter(({ style }) => style !== "note" && style !== "ink").flatMap((item) => item.rects.map((rect) => markedPart(rect, item.style)).map((rect) => (
            <View class="absolute" style={{
              left: `${rect.x * 100}%`, top: `${rect.y * 100}%`, width: `${rect.width * 100}%`, height: `${rect.height * 100}%`,
              backgroundColor: item.style === "mark" ? HIGHLIGHT_PAINT[item.color].mark : HIGHLIGHT_PAINT[item.color].swatch,
            }} />
          )))}
          <Drawings index={props.index} size={size} />
        </View>
      </If>
    </View>
  );
}

/** Half of the room there is without the sidebar. */
export const besideWidth = (sidebar: number) => Math.max(260, Math.round((interfaceWidth() - sidebar) / 2));

export function Beside(props: { stacked: () => boolean }) {
  let list: ListRef | null = null;
  const width = signal(0);
  const first = Math.max(0, untracked(besidePage) - 1);
  let last = untracked(wanted);
  effect(() => {
    const asked = wanted();
    // At another width the page that is seen stays.
    const page = asked === last ? untracked(besidePage) : asked.page;
    last = asked;
    if (page > 0 && width() > 0)
      setTimeout(() => list?.scrollToIndex({ index: page - 1, animated: false }), 20);
  });
  const goBack = () => {
    const last = before().at(-1);
    if (last === undefined)
      return;
    before.set(before().slice(0, -1));
    besidePage.set(last);
    wanted.set({ page: last });
  };
  return (
    <View testID="beside" class="flex-1 bg-muted" style={{ minHeight: 0, minWidth: 0 }} onLayout={({ bounds }) => queueMicrotask(() => besidePage() > 0 && batch(() => {
      width.set(bounds.size.width);
      besideSpace.set(props.stacked() ? bounds.size.height : bounds.size.width);
    }))}>
      <View class="flex-row items-center gap-1 border-b border-border bg-background px-2 py-1">
        <IconButton class="self-center" icon="arrow-left" size="small" label={t("旁边：回到上一处")} disabled={before().length === 0} onPress={goBack} />
        <View class="flex-1 items-center"><Caption>{t("第 {0} 页", besidePage())}</Caption></View>
        <Button class="self-center" size="small" variant="ghost" label={t("对调")} onPress={swap} />
        <IconButton class="self-center" icon="x" size="small" label={t("关闭对照")} onPress={closeBeside} />
      </View>
      <If when={width() > 0}>
        <List
          ref={(node) => { list = node; }} testID="beside-pages" each={pages()} initialScrollIndex={first}
          style={{ flex: 1, minHeight: 0 }} estimatedItemSize={besideSize(pages()[0], width(), rotation()).height + GAP}
          contentClass="items-center" contentStyle={{ paddingTop: GAP, gap: GAP, paddingBottom: GAP }}
          keyExtractor={(_, index) => `${documentVersion()}:${index}`} smoothWheel
          onViewableItemsChange={({ viewableItems }) => {
            const index = viewableItems[0]?.index;
            if (index !== undefined && index + 1 !== besidePage() && besidePage() > 0)
              queueMicrotask(() => besidePage() > 0 && besidePage.set(index + 1));
          }}
        >
          {(_, index) => <BesidePage index={index} width={width} />}
        </List>
      </If>
    </View>
  );
}
