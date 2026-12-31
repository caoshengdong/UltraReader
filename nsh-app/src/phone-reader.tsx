import { effect, List, safeArea, Scroll, signal, Text, token, View, windowSize } from "nsh";
import type { JSX } from "nsh";
import { PageImage } from "ultra-reader-native";
import { t } from "./i18n";
import { Glyph } from "./icons";
import type { GlyphName } from "./icons";
import {
  asText, barsShown, change, close, documentKind, documentTitle, FONT_SIZES, FOOTER_HEIGHT, goTo, layOut, LINE_HEIGHTS, outline, page, pageArea, pages, panel,
  paper, paperColor, paperNumber, pixelRatio, rightToLeft, settings, settle, toggleText, track, turn, version,
} from "./phone";
import type { PhoneSettings } from "./phone";
import { PAPER, PAPER_INK } from "./types";

const ink = () => PAPER_INK[paper()];
/** Room at both sides, clear of what the screen has there when it lies on its side. */
const sides = (room: number) => ({ paddingLeft: safeArea().left + room, paddingRight: safeArea().right + room });

/** One of the three pages that are there at once: the one that is read and those beside it. Turning gives one of them another page and leaves two alone. */
function Slot(props: { slot: number }) {
  const index = () => {
    const near = page() - 1;
    return near + (((props.slot - near) % 3) + 3) % 3;
  };
  const there = () => index() >= 0 && index() < pages().length;
  const size = () => {
    const { width, height } = pages()[index()] ?? { width: 1, height: 1 };
    const scale = Math.min(pageArea().width / width, pageArea().height / height);
    return { width: Math.round(width * scale), height: Math.round(height * scale) };
  };
  const wanted = () => `${version()}:${index()}:${paperNumber()}`;
  const drawn = signal("");
  return (
    <View
      style={{
        position: "absolute", top: 0, left: (rightToLeft() ? -1 : 1) * index() * pageArea().stride, width: pageArea().width, height: pageArea().height,
        alignItems: "center", justifyContent: "center",
      }}
    >
      <If when={there()}>
        <PageImage
          testID={`phone-page-${index() + 1}`} page={index()} width={size().width} height={size().height} pixelRatio={pixelRatio()} colors={paperNumber()} version={version()}
          style={{ width: size().width, height: size().height, opacity: drawn() === wanted() ? 1 : 0 }} onLoad={() => drawn.set(wanted())}
        />
      </If>
    </View>
  );
}

/** The line between a bar and the page it lies on, which goes on below it. */
const Edge = (props: { at: "top" | "bottom" }) => (
  <View style={{ position: "absolute", left: 0, right: 0, height: 0.5, backgroundColor: ink(), opacity: 0.25, ...(props.at === "top" ? { top: 0 } : { bottom: 0 }) }} />
);

function BarButton(props: { name: GlyphName; label: string; selected?: boolean; testID?: string; onPress: () => void }) {
  return (
    <View
      role="button" testID={props.testID} accessibilityLabel={props.label} accessibilityState={{ selected: props.selected ?? false }} hitSlop={4}
      class="items-center justify-center rounded-full active:opacity-50" style={{ width: 44, height: 44 }} onPress={props.onPress}
    >
      <Glyph name={props.name} size={22} color={props.selected ? token("primary") : ink()} />
    </View>
  );
}

function Choice(props: { label: string; selected: boolean; onPress: () => void; children?: JSX.Element }) {
  return (
    <View
      role="button" accessibilityLabel={props.label} accessibilityState={{ selected: props.selected }}
      class={`flex-1 items-center justify-center rounded-xl border-2 bg-muted active:opacity-60 ${props.selected ? "border-primary" : "border-transparent"}`}
      style={{ height: 48 }} onPress={props.onPress}
    >
      {props.children ?? <Text class="text-base text-foreground">{props.label}</Text>}
    </View>
  );
}

/** What comes up from the bottom of the screen. */
function Sheet(props: { title: string; toTheEdge?: boolean; children: JSX.Element }) {
  return (
    <View class="absolute inset-0 justify-end">
      <View class="absolute inset-0 bg-black/30" accessibilityLabel={t("完成")} onPress={() => panel.set("")} />
      <View class="rounded-t-3xl bg-background" style={{ paddingLeft: safeArea().left, paddingRight: safeArea().right, paddingBottom: props.toTheEdge ? 0 : safeArea().bottom + 8, maxHeight: "86%" }}>
        <View class="flex-row items-center justify-between px-5 pb-2 pt-5">
          <Text class="text-lg font-semibold text-foreground">{props.title}</Text>
          <View role="button" accessibilityLabel={t("完成")} hitSlop={12} class="active:opacity-50" onPress={() => panel.set("")}><Glyph name="close" size={20} /></View>
        </View>
        {props.children}
      </View>
    </View>
  );
}

function Contents() {
  /** The heading the page that is read is under. */
  const here = () => outline().findLastIndex((item) => item.page >= 0 && item.page <= page());
  return (
    <Sheet title={t("目录")} toTheEdge>
      <List each={outline()} style={{ height: windowSize().height * 0.6 }} contentInset={{ bottom: safeArea().bottom + 8 }} estimatedItemSize={48} keyExtractor={(_, index) => `${index}`}>
        {(item, index) => (
          <View
            role="button" class="flex-row items-center gap-3 px-5 active:bg-foreground/5" style={{ height: 48, paddingLeft: 20 + Math.min(item().depth, 4) * 16 }}
            onPress={() => { if (item().page >= 0) goTo(item().page); panel.set(""); barsShown.set(false); }}
          >
            <Text class={`flex-1 text-base ${index() === here() ? "font-semibold text-primary" : "text-foreground"}`} style={{ numberOfLines: 1 }}>{item().title}</Text>
            <Text class="text-sm text-muted-foreground">{item().page >= 0 ? `${item().page + 1}` : ""}</Text>
          </View>
        )}
      </List>
    </Sheet>
  );
}

const PAPERS: [PhoneSettings["paper"], string, string][] = [["auto", PAPER.original, PAPER_INK.original], ["sepia", PAPER.sepia, PAPER_INK.sepia], ["dark", PAPER.dark, PAPER_INK.dark]];

function TypePanel() {
  const step = (by: 1 | -1) => change({ fontSize: FONT_SIZES[Math.max(0, Math.min(FONT_SIZES.length - 1, FONT_SIZES.indexOf(settings().fontSize) + by))] });
  return (
    <Sheet title={t("主题与版式")}>
      <Scroll class="shrink" contentStyle={{ gap: 16, paddingHorizontal: 20, paddingTop: 8, paddingBottom: 16 }}>
        <If when={documentKind() !== "pdf" || asText()}>
          <View class="flex-row gap-3">
            <Choice label={t("减小字号")} selected={false} onPress={() => step(-1)}><Text class="text-foreground" style={{ fontSize: 15 }}>A</Text></Choice>
            <Choice label={t("增大字号")} selected={false} onPress={() => step(1)}><Text class="text-foreground" style={{ fontSize: 24 }}>A</Text></Choice>
          </View>
          <View class="flex-row gap-3">
            <Choice label={t("衬线字体")} selected={settings().family === "serif"} onPress={() => change({ family: "serif" })} />
            <Choice label={t("无衬线字体")} selected={settings().family === "sans"} onPress={() => change({ family: "sans" })} />
          </View>
          <View class="flex-row gap-3">
            {LINE_HEIGHTS.map((height, index) => (
              <Choice label={`${t("行距")} ${height}`} selected={settings().lineHeight === height} onPress={() => change({ lineHeight: height })}>
                <View style={{ gap: 3 + index * 3 }}>
                  {[0, 1, 2].map(() => <View class="rounded-full bg-foreground" style={{ width: 24, height: 2 }} />)}
                </View>
              </Choice>
            ))}
          </View>
        </If>
        <View class="flex-row gap-3">
          {PAPERS.map(([name, color, letters]) => (
            <View
              role="button" accessibilityLabel={t("页面颜色")} accessibilityState={{ selected: settings().paper === name }}
              class={`flex-1 items-center justify-center rounded-xl border-2 active:opacity-60 ${settings().paper === name ? "border-primary" : "border-foreground/10"}`}
              style={{ height: 56, backgroundColor: color }} onPress={() => change({ paper: name })}
            >
              <Text style={{ fontSize: 20, color: letters }}>Aa</Text>
            </View>
          ))}
        </View>
      </Scroll>
    </Sheet>
  );
}

/** A book on the whole screen. A tap at a side or a swipe turns the page; a tap in the middle shows what else there is. */
export function PhoneReader() {
  let before = "";
  effect(() => {
    // The screen was turned, or the app has another part of it.
    const now = `${pageArea().width}x${pageArea().height}`;
    if (before !== "" && before !== now)
      void layOut();
    before = now;
  });
  const tapped = (x: number) => {
    if (barsShown())
      return barsShown.set(false);
    const side = x < pageArea().stride * 0.28 ? -1 : x > pageArea().stride * 0.72 ? 1 : 0;
    if (side === 0)
      barsShown.set(true);
    else
      turn((rightToLeft() ? -side : side) as 1 | -1);
  };
  return (
    <View testID="phone-reader" class="flex-1" style={{ backgroundColor: paperColor() }}>
      <View
        style={{ position: "absolute", top: 0, left: 0, right: 0, bottom: 0, overflow: "hidden" }}
        onPress={({ pagePosition }) => tapped(pagePosition.x)}
        pan={{ x: track }} panActivation={{ activeOffsetX: 10, failOffsetY: 16 }}
        onPanEnd={({ translation, velocity, cancelled }) => cancelled ? goTo(page(), true) : settle(translation.x, velocity.x)}
      >
        <View style={{ position: "absolute", top: pageArea().top, left: pageArea().left, width: pageArea().width, height: pageArea().height, transform: [{ translateX: track }] }}>
          <Slot slot={0} /><Slot slot={1} /><Slot slot={2} />
        </View>
        <Text testID="phone-page-number" style={{ position: "absolute", left: 0, right: 0, top: pageArea().top + pageArea().height, height: FOOTER_HEIGHT, textAlign: "center", fontSize: 12, color: ink(), opacity: 0.55 }}>
          {`${page() + 1} / ${pages().length}`}
        </Text>
      </View>
      <If when={barsShown()}>
        <View class="absolute inset-x-0 top-0 flex-row items-center" style={{ ...sides(8), paddingTop: safeArea().top, height: safeArea().top + 48, backgroundColor: paperColor() }}>
          <Edge at="bottom" />
          <BarButton name="left" testID="phone-back" label={t("返回书架")} onPress={() => void close()} />
          <Text class="flex-1 text-center text-base font-semibold" style={{ color: ink(), numberOfLines: 1 }}>{documentTitle()}</Text>
          <View style={{ width: 44 }} />
        </View>
        <View class="absolute inset-x-0 bottom-0 flex-row items-center justify-around" style={{ ...sides(8), paddingBottom: safeArea().bottom, height: safeArea().bottom + 56, backgroundColor: paperColor() }}>
          <Edge at="top" />
          <If when={outline().length > 0}><BarButton name="contents" testID="phone-contents" label={t("目录")} onPress={() => panel.set("contents")} /></If>
          <If when={documentKind() === "pdf" || asText()}><BarButton name="book" testID="phone-text" label={asText() ? t("回到原版页面") : t("重排文字，像电子书一样阅读")} selected={asText()} onPress={toggleText} /></If>
          <BarButton name="letters" testID="phone-type" label={t("主题与版式")} onPress={() => panel.set("type")} />
        </View>
      </If>
      <If when={panel() === "contents"}><Contents /></If>
      <If when={panel() === "type"}><TypePanel /></If>
    </View>
  );
}
