import { Image, List, resource, Scroll, Text, View } from "nsh";
import { windowState } from "nsh/desktop";
import { Caption, ListItem, Progress } from "nsh-omarchy";
import { Pdf } from "ultra-pdf-reader-native";
import {
  currentPage, documentVersion, fitMode, goToPage, pageDimensions,
  pages, pageShift, readerRefs, readerSize, rotation, screenRotation, scrollOffset, showSidebar,
  sidebarSize, viewMode,
} from "./store";
import { GestureHud, GesturePointer } from "./gestures";
import type { PageInfo } from "./types";
import { ResizablePanel, ResizablePanelGroup } from "nsh-omarchy";

/** The latest renders, so that turning to a neighboring page or back shows it at once. */
const renders = new Map<string, Promise<string>>();
const RENDER_CACHE_SIZE = 6;

function renderPage(index: number) {
  const { width, height } = pageDimensions(pages()[index]);
  const ratio = windowState()?.scaleFactor ?? 1;
  const key = `${documentVersion()}:${index}:${width}:${height}:${rotation()}:${ratio}`;
  const angle = rotation();
  return {
    key,
    load() {
      const image = renders.get(key) ?? Pdf.render(index, width, height, angle, ratio);
      renders.delete(key);
      renders.set(key, image);
      image.catch(() => renders.delete(key));
      for (const old of renders.keys()) {
        if (renders.size <= RENDER_CACHE_SIZE)
          break;
        renders.delete(old);
      }
      return image;
    },
  };
}

function PdfPage(props: { item: () => PageInfo; index: () => number }) {
  const dimensions = () => pageDimensions(props.item());
  const image = resource(() => renderPage(props.index()).key, async () => {
    const index = props.index();
    const page = await renderPage(index).load();
    if (viewMode() === "single") {
      for (const neighbor of [index - 1, index + 1]) {
        if (pages()[neighbor])
          void renderPage(neighbor).load().catch(() => undefined);
      }
    }
    return page;
  });
  const imageSize = resource(image, async (src) => src ? Image.getSize(src) : { width: 1, height: 1 });
  const displaySize = () => {
    const source = imageSize();
    const bounds = dimensions();
    if (!source || source.width <= 1 || source.height <= 1)
      return bounds;
    const scale = Math.min(bounds.width / source.width, bounds.height / source.height);
    return { width: Math.round(source.width * scale), height: Math.round(source.height * scale) };
  };

  return (
    <View
      accessibilityLabel={`第 ${props.index() + 1} 页`}
      style={{ width: displaySize().width, height: displaySize().height, backgroundColor: "white" }}
      class="shadow-md"
    >
      <If when={image()} else={
        <View class="size-full items-center justify-center gap-3 bg-white">
          <If when={image.error()} else={<Progress indeterminate />}>
            <Text class="text-sm text-muted-foreground">{String(image.error())}</Text>
          </If>
        </View>
      }>
        <Image
          src={image()}
          fadeDuration={120}
          style={{ width: displaySize().width, height: displaySize().height, objectFit: "contain" }}
        />
      </If>
    </View>
  );
}

/** A page, scrolled sideways when it is wider than the reader. */
function PageFrame(props: { item: () => PageInfo; index: () => number }) {
  const tooWide = () => pageDimensions(props.item()).width > readerSize().width;
  return (
    <If when={tooWide()} else={<PdfPage item={props.item} index={props.index} />}>
      <Scroll
        horizontal testID={`page-scroll-${props.index() + 1}`}
        style={{ width: readerSize().width, height: pageDimensions(props.item()).height }}
      >
        <PdfPage item={props.item} index={props.index} />
      </Scroll>
    </If>
  );
}

function Thumbnail(props: { item: () => PageInfo; index: () => number }) {
  const key = () => `thumb:${documentVersion()}:${props.index()}:${rotation()}`;
  const image = resource(key, () => Pdf.render(props.index(), 108, 140, rotation(), 1));
  const imageSize = resource(image, async (src) => src ? Image.getSize(src) : { width: 108, height: 140 });
  const displaySize = () => {
    const source = imageSize();
    if (!source)
      return { width: 108, height: 140 };
    const scale = Math.min(108 / source.width, 140 / source.height);
    return { width: Math.round(source.width * scale), height: Math.round(source.height * scale) };
  };
  return (
    <ListItem
      selected={currentPage() === props.index() + 1}
      onPress={() => goToPage(props.index() + 1)}
      accessibilityLabel={`跳到第 ${props.index() + 1} 页`}
      style={{ width: 132, height: 176 }}
    >
      <View class="items-center gap-2 p-1">
        <View class="h-[140px] w-[108px] items-center justify-center">
          <If when={image()} else={<Progress indeterminate />}>
            <Image src={image()} fadeDuration={100} style={{ width: displaySize().width, height: displaySize().height, objectFit: "contain" }} />
          </If>
        </View>
        <Caption>{props.index() + 1}</Caption>
      </View>
    </ListItem>
  );
}

function Thumbnails() {
  const bottom = () => screenRotation() % 180 !== 0 || (windowState()?.contentBounds.size.width ?? 1200) < 820;
  return (
    <List
      ref={(node) => readerRefs.thumbnails = node}
      horizontal={bottom()}
      each={pages()}
      style={{ flex: 1, minHeight: 0 }}
      estimatedItemSize={188}
      keyExtractor={(_, index) => `${documentVersion()}:${index}`}
      contentClass="gap-3 p-3 items-center"
    >
      {(item, index) => <Thumbnail item={item} index={index} />}
    </List>
  );
}

function DocumentPages() {
  if (viewMode() === "single") {
    const centerPage = () => fitMode() === "page" || (fitMode() === "auto" && showSidebar());
    return (
      <Scroll
        ref={(node) => readerRefs.single = node}
        testID="single-page-viewport"
        style={{ flex: 1, minHeight: 0 }}
        contentClass={`grow items-center ${centerPage() ? "justify-center" : "justify-start"} py-4`}
        smoothWheel
        onScroll={({ offset, contentSize, size }) => {
          scrollOffset.y = offset.y;
          scrollOffset.max = Math.max(0, contentSize.height - size.height);
        }}
      >
        <View style={{ transform: [{ translateX: pageShift }] }}>
          <PageFrame item={() => pages()[currentPage() - 1]} index={() => currentPage() - 1} />
        </View>
      </Scroll>
    );
  }
  return (
    <List
      ref={(node) => readerRefs.main = node}
      each={pages()}
      style={{ flex: 1, minHeight: 0 }}
      estimatedItemSize={720}
      keyExtractor={(_, index) => `${documentVersion()}:${index}`}
      contentClass="gap-4 py-4 items-center"
      smoothWheel
      onScroll={({ offset, contentSize, size }) => {
        scrollOffset.y = offset.y;
        scrollOffset.max = Math.max(0, contentSize.height - size.height);
      }}
      maintainVisibleContentPosition={{ autoscrollToBottomThreshold: 0.1 }}
      onViewableItemsChange={({ viewableItems }) => {
        if (viewableItems.length > 0)
          queueMicrotask(() => currentPage.set(viewableItems[0].index + 1));
      }}
    >
      {(item, index) => <PageFrame item={item} index={index} />}
    </List>
  );
}

export function Reader() {
  const bottomThumbnails = () => screenRotation() % 180 !== 0 || (windowState()?.contentBounds.size.width ?? 1200) < 820;
  return (
    <ResizablePanelGroup layout={bottomThumbnails() ? "vertical" : "horizontal"} onResize={({ sizes }) => queueMicrotask(() => sidebarSize.set(sizes[1] ?? sizes[0]))}>
      <ResizablePanel minSize={320}>
        <View
          class="flex-1 bg-muted" style={{ minHeight: 0 }}
          onLayout={({ bounds }) => queueMicrotask(() => readerSize.set({ width: bounds.size.width, height: bounds.size.height }))}
        >
          <DocumentPages />
          <GesturePointer />
          <GestureHud />
        </View>
      </ResizablePanel>
      <If when={showSidebar()}>
        <ResizablePanel size={bottomThumbnails() ? 180 : sidebarSize()} minSize={bottomThumbnails() ? 120 : 140} maxSize={bottomThumbnails() ? 260 : 300}>
          <Thumbnails />
        </ResizablePanel>
      </If>
    </ResizablePanelGroup>
  );
}
