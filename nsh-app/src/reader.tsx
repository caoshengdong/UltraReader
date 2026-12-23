import { Image, List, resource, Scroll, Text, View } from "nsh";
import { windowState } from "nsh/desktop";
import { Caption, ListItem, Progress } from "nsh-omarchy";
import { Pdf } from "ultra-pdf-reader-native";
import {
  currentPage, documentVersion, fitMode, goToPage, pageDimensions,
  pages, readerRefs, readerSize, rotation, screenRotation, showSidebar, sidebarSize, viewMode,
} from "./store";
import type { PageInfo } from "./types";
import { ResizablePanel, ResizablePanelGroup } from "nsh-omarchy";

function PdfPage(props: { item: () => PageInfo; index: () => number }) {
  const dimensions = () => pageDimensions(props.item());
  const ratio = () => windowState()?.scaleFactor ?? 1;
  const key = () => `${documentVersion()}:${props.index()}:${dimensions().width}:${dimensions().height}:${rotation()}:${ratio()}`;
  const image = resource(key, () => Pdf.render(props.index(), dimensions().width, dimensions().height, rotation(), ratio()));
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
        contentClass={`grow items-center ${centerPage() ? "justify-center" : "justify-start"} p-4`}
        smoothWheel
      >
        <PdfPage item={() => pages()[currentPage() - 1]} index={() => currentPage() - 1} />
      </Scroll>
    );
  }
  return (
    <View
      class="flex-1 min-h-0"
      onLayout={({ bounds }) => queueMicrotask(() => readerSize.set({ width: bounds.size.width, height: bounds.size.height }))}
    >
      <List
        ref={(node) => readerRefs.main = node}
      each={pages()}
      style={{ flex: 1, minHeight: 0 }}
      estimatedItemSize={720}
      keyExtractor={(_, index) => `${documentVersion()}:${index}`}
      contentClass="gap-4 p-4 items-center"
      smoothWheel
      maintainVisibleContentPosition={{ autoscrollToBottomThreshold: 0.1 }}
      onViewableItemsChange={({ viewableItems }) => {
        if (viewableItems.length > 0)
          queueMicrotask(() => currentPage.set(viewableItems[0].index + 1));
      }}
    >
      {(item, index) => <PdfPage item={item} index={index} />}
      </List>
    </View>
  );
}

export function Reader() {
  const bottomThumbnails = () => screenRotation() % 180 !== 0 || (windowState()?.contentBounds.size.width ?? 1200) < 820;
  return (
    <ResizablePanelGroup layout={bottomThumbnails() ? "vertical" : "horizontal"} onResize={({ sizes }) => queueMicrotask(() => sidebarSize.set(sizes[1] ?? sizes[0]))}>
      <ResizablePanel minSize={320}>
        <DocumentPages />
      </ResizablePanel>
      <If when={showSidebar()}>
        <ResizablePanel size={bottomThumbnails() ? 180 : sidebarSize()} minSize={bottomThumbnails() ? 120 : 140} maxSize={bottomThumbnails() ? 260 : 300}>
          <Thumbnails />
        </ResizablePanel>
      </If>
    </ResizablePanelGroup>
  );
}
