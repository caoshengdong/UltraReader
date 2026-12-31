import { createAnimatedValue, effect, List, safeArea, Scroll, signal, Text, token, View, windowSize } from "nsh";
import type { JSX } from "nsh";
import { Slider } from "nsh/base";
import { t, tr } from "./i18n";
import { Glyph } from "./icons";
import type { GlyphName } from "./icons";
import { bookmarkKey, bookmarkOn, HIGHLIGHT_PAINT, isWhole, nameOf, notes, toggleBookmark } from "./notes";
import {
  asText, barsShown, cameFrom, change, close, documentKind, documentTitle, FONT_SIZES, FOOTER_HEIGHT, goTo, jump, jumpBack, layOut, LINE_HEIGHTS, outline, page, pageArea,
  pages, pageTitle, panel, paper, paperColor, placeOf, rightToLeft, settings, settle, toggleText, track, turn,
} from "./phone";
import type { PhoneSettings } from "./phone";
import { clearMarks, hold, holdOn, letGo, marked, Marks, NotePanel, touchMark } from "./phone-marks";
import { chosenText, followAt, holding, placeAt, Slot, zoom, zoomAt, zooms } from "./phone-page";
import { active, SearchBar, SearchPanel } from "./phone-search";
import { PAPER, PAPER_INK } from "./types";

const ink = () => PAPER_INK[paper()];
/** Room at both sides, clear of what the screen has there when it lies on its side. */
const sides = (room: number) => ({ paddingLeft: safeArea().left + room, paddingRight: safeArea().right + room });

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

/** The parts of the list of places in a book. */
const listed = signal<"contents" | "bookmarks" | "notes">("contents");

function Contents() {
  /** The heading the page that is read is under. */
  const here = () => outline().findLastIndex((item) => item.page >= 0 && item.page <= page());
  const go = (index: number) => {
    if (index >= 0)
      jump(index);
    panel.set("");
    barsShown.set(false);
  };
  const parts = () => ([["contents", t("目录")], ["bookmarks", t("书签")], ["notes", t("笔记")]] as const).filter(([name]) => name !== "contents" || outline().length > 0);
  const part = () => parts().some(([name]) => name === listed()) ? listed() : "bookmarks";
  const size = () => ({ height: windowSize().height * 0.6 });
  const inset = () => ({ bottom: safeArea().bottom + 8 });
  const none = (text: string) => <View class="items-center" style={{ ...size(), paddingTop: 90 }}><Text class="px-10 text-center text-base text-muted-foreground">{text}</Text></View>;
  return (
    <Sheet title={documentTitle()} toTheEdge>
      <View class="mx-5 mb-2 flex-row rounded-xl bg-muted p-1">
        {parts().map(([name, label]) => (
          <View
            role="button" accessibilityLabel={label} accessibilityState={{ selected: part() === name }} onPress={() => listed.set(name)}
            class={`flex-1 items-center justify-center rounded-lg ${part() === name ? "bg-background shadow-sm" : ""}`} style={{ height: 34 }}
          >
            <Text class={`text-sm ${part() === name ? "font-semibold text-foreground" : "text-muted-foreground"}`}>{label}</Text>
          </View>
        ))}
      </View>
      <If when={part() === "contents"}>
        <List each={outline()} style={size()} contentInset={inset()} estimatedItemSize={48} keyExtractor={(_, index) => `${index}`}>
          {(item, index) => (
            <View
              role="button" class="flex-row items-center gap-3 px-5 active:bg-foreground/5" style={{ height: 48, paddingLeft: 20 + Math.min(item().depth, 4) * 16 }}
              onPress={() => go(item().page)}
            >
              <Text class={`flex-1 text-base ${index() === here() ? "font-semibold text-primary" : "text-foreground"}`} style={{ numberOfLines: 1 }}>{item().title}</Text>
              <Text class="text-sm text-muted-foreground">{item().page >= 0 ? `${item().page + 1}` : ""}</Text>
            </View>
          )}
        </List>
      </If>
      <If when={part() === "bookmarks"}>
        <If when={notes().bookmarks.length > 0} else={none(t("点右上角的书签图标，就能记下这一页。"))}>
          <List each={notes().bookmarks} style={size()} contentInset={inset()} estimatedItemSize={48} keyExtractor={(item) => bookmarkKey(item)}>
            {(item) => (
              <View role="button" accessibilityLabel={t("书签：{0}", item().title)} class="flex-row items-center gap-3 px-5 active:bg-foreground/5" style={{ height: 48 }} onPress={() => go(item().page)}>
                <Glyph name="bookmark" size={16} color={token("primary")} />
                <Text class="flex-1 text-base text-foreground" style={{ numberOfLines: 1 }}>{item().title}</Text>
                <Text class="text-sm text-muted-foreground">{`${item().page + 1}`}</Text>
              </View>
            )}
          </List>
        </If>
      </If>
      <If when={part() === "notes"}>
        <If when={notes().highlights.some(isWhole)} else={none(t("长按文字，就能划线和写批注。"))}>
          <List each={notes().highlights.filter(isWhole)} style={size()} contentInset={inset()} estimatedItemSize={84} keyExtractor={(item) => item.id}>
            {(item) => (
              <View role="button" accessibilityLabel={t("高亮：{0}", nameOf(item()))} class="flex-row gap-3 px-5 py-3 active:bg-foreground/5" onPress={() => go(item().page)}>
                <View class="rounded-full" style={{ width: 4, backgroundColor: HIGHLIGHT_PAINT[item().color].swatch }} />
                <View class="flex-1 gap-1">
                  <Text class="text-base text-foreground" style={{ numberOfLines: 3 }}>{nameOf(item())}</Text>
                  <If when={item().note !== ""}><Text class="text-sm text-muted-foreground" style={{ numberOfLines: 3 }}>{item().note}</Text></If>
                </View>
                <Text class="text-sm text-muted-foreground">{`${item().page + 1}`}</Text>
              </View>
            )}
          </List>
        </If>
      </If>
    </Sheet>
  );
}

const PAPERS: [PhoneSettings["paper"], string, string, string][] = [["auto", PAPER.original, PAPER_INK.original, tr("原色")], ["sepia", PAPER.sepia, PAPER_INK.sepia, tr("纸色")], ["dark", PAPER.dark, PAPER_INK.dark, tr("夜间")]];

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
          {PAPERS.map(([name, color, letters, label]) => (
            <View
              role="button" accessibilityLabel={`${t("页面颜色")}: ${t(label)}`} accessibilityState={{ selected: settings().paper === name }}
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

/** Goes through the whole book with a finger. The page follows once the finger lets go. */
function Scrubber() {
  const drawn = signal(-1);
  const most = () => pages().length - 1;
  // In a book that is read from right to left, its beginning is at the right.
  const turned = (value: number) => rightToLeft() ? most() - value : value;
  return (
    <View class="flex-row items-center gap-3" style={{ height: 40, paddingHorizontal: 12 }}>
      <Slider
        testID="phone-scrubber" class="flex-1" accessibilityLabel={t("第 {0} 页，共 {1} 页", page() + 1, pages().length)} min={0} max={most()} value={turned(drawn() < 0 ? page() : drawn())}
        trackClass="h-10 justify-center" indicatorClass="h-1 rounded-full" indicatorStyle={{ backgroundColor: `${ink()}30` }} rangeClass="rounded-full bg-primary"
        thumbClass="size-5 rounded-full bg-primary"
        onChange={({ value }) => drawn.set(turned(value as number))}
        onChangeEnd={({ value }) => { drawn.set(-1); jump(turned(value as number)); }}
      />
      <Text style={{ minWidth: 64, textAlign: "right", fontSize: 13, color: ink(), opacity: 0.7 }}>{`${(drawn() < 0 ? page() : drawn()) + 1} / ${pages().length}`}</Text>
    </View>
  );
}

const DOUBLE_TAP = 260;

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
  let first: { time: number; x: number; y: number; act: ReturnType<typeof setTimeout> } | null = null;
  const press = (point: { x: number; y: number }) => {
    if (first && Date.now() - first.time < DOUBLE_TAP && Math.hypot(point.x - first.x, point.y - first.y) < 40) {
      clearTimeout(first.act);
      first = null;
      barsShown.set(false);
      return void zoomAt(point);
    }
    if (chosenText() || marked() !== "")
      return clearMarks();
    const place = placeAt(point);
    if (!barsShown() && (touchMark(place) || followAt(place)))
      return undefined;
    const middle = point.x >= pageArea().stride * 0.28 && point.x <= pageArea().stride * 0.72;
    // Two taps zoom the page, so one is only known to be alone after a moment. The sides turn at once, unless the page is zoomed.
    if (!zooms() || (!middle && zoom() <= 1.01))
      return tapped(point.x);
    first = { time: Date.now(), ...point, act: setTimeout(() => { first = null; tapped(point.x); }, DOUBLE_TAP) };
    return undefined;
  };
  /** Fingers that spread set the text of a book larger, a step for each tenth. */
  const spread = createAnimatedValue(1);
  const resize = (scale: number) => {
    void spread.timing(1, { duration: 120 });
    const at = FONT_SIZES.indexOf(settings().fontSize);
    const next = Math.max(0, Math.min(FONT_SIZES.length - 1, at + Math.round(Math.log(scale) / Math.log(1.12))));
    if (next !== at)
      change({ fontSize: FONT_SIZES[next] });
  };
  return (
    <View testID="phone-reader" class="flex-1" style={{ backgroundColor: paperColor() }}>
      <View
        style={{ position: "absolute", top: 0, left: 0, right: 0, bottom: 0, overflow: "hidden" }}
        onPress={({ pagePosition }) => press(pagePosition)}
        delayLongPress={380} onLongPress={({ pagePosition }) => void hold(pagePosition)}
        onTouchMove={({ pageX, pageY }) => void holdOn({ x: pageX, y: pageY })} onTouchEnd={letGo} onTouchCancel={letGo}
        pan={chosenText() || holding() ? undefined : { x: track }} panActivation={{ activeOffsetX: 10, failOffsetY: 16 }}
        onPanEnd={chosenText() || holding() ? undefined : ({ translation, velocity, cancelled }) => cancelled ? goTo(page(), true) : settle(translation.x, velocity.x)}
        pinch={zooms() ? undefined : { scale: spread }} onPinchEnd={zooms() ? undefined : ({ scale }) => resize(scale)}
      >
        <View testID="phone-pages" style={{ position: "absolute", top: pageArea().top, left: pageArea().left, width: pageArea().width, height: pageArea().height, transform: [{ scale: spread }] }}>
          <View style={{ width: pageArea().width, height: pageArea().height, transform: [{ translateX: track }] }}>
            <Slot slot={0} /><Slot slot={1} /><Slot slot={2} />
          </View>
        </View>
        <Text testID="phone-page-number" style={{ position: "absolute", left: 0, right: 0, top: pageArea().top + pageArea().height, height: FOOTER_HEIGHT, textAlign: "center", fontSize: 12, color: ink(), opacity: zoom() > 1.01 ? 0 : 0.55 }}>
          {`${page() + 1} / ${pages().length}`}
        </Text>
      </View>
      <If when={cameFrom() >= 0 && !barsShown() && active() < 0}>
        <View
          role="button" testID="phone-jump-back" accessibilityLabel={t("回到跳转前的页面")} class="absolute flex-row items-center gap-1 active:opacity-50" hitSlop={12}
          style={{ left: safeArea().left + 20, top: pageArea().top + pageArea().height - 3, height: FOOTER_HEIGHT - 6 }} onPress={jumpBack}
        >
          <Glyph name="left" size={13} color={token("primary")} />
          <Text class="text-xs font-medium text-primary">{t("第 {0} 页", cameFrom() + 1)}</Text>
        </View>
      </If>
      <Marks />
      <If when={active() >= 0 && !barsShown() && panel() === ""}><SearchBar /></If>
      <If when={barsShown()}>
        <View class="absolute inset-x-0 top-0 flex-row items-center" style={{ ...sides(8), paddingTop: safeArea().top, height: safeArea().top + 48, backgroundColor: paperColor() }}>
          <Edge at="bottom" />
          <BarButton name="left" testID="phone-back" label={t("返回书架")} onPress={() => void close()} />
          <Text class="flex-1 text-center text-base font-semibold" style={{ color: ink(), numberOfLines: 1 }}>{documentTitle()}</Text>
          <BarButton
            name="bookmark" testID="phone-bookmark" label={bookmarkOn(page()) ? t("移除本页书签") : t("为本页添加书签")} selected={bookmarkOn(page()) !== undefined}
            onPress={() => toggleBookmark(page(), pageTitle(), placeOf(page()))}
          />
        </View>
        <View class="absolute inset-x-0 bottom-0" style={{ ...sides(8), paddingBottom: safeArea().bottom, backgroundColor: paperColor() }}>
          <Edge at="top" />
          <If when={pages().length > 1}><Scrubber /></If>
          <View class="flex-row items-center justify-around" style={{ height: 52 }}>
            <BarButton name="contents" testID="phone-contents" label={t("目录")} onPress={() => panel.set("contents")} />
            <BarButton name="search" testID="phone-search" label={t("搜索文档")} onPress={() => panel.set("search")} />
            <If when={documentKind() === "pdf" || asText()}><BarButton name="book" testID="phone-text" label={asText() ? t("回到原版页面") : t("重排文字，像电子书一样阅读")} selected={asText()} onPress={toggleText} /></If>
            <BarButton name="letters" testID="phone-type" label={t("主题与版式")} onPress={() => panel.set("type")} />
          </View>
        </View>
      </If>
      <If when={panel() === "contents"}><Contents /></If>
      <If when={panel() === "type"}><TypePanel /></If>
      <If when={panel() === "search"}><SearchPanel /></If>
      <If when={panel() === "note"}><NotePanel /></If>
    </View>
  );
}
