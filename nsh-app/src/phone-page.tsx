import { AlertDialog } from "nsh/base";
import { effect, openUrl, Scroll, signal, View } from "nsh";
import type { ScrollRef } from "nsh";
import { PageImage, Pdf } from "ultra-reader-native";
import { saidOn } from "./aloud";
import { t } from "./i18n";
import { HIGHLIGHT_PAINT, highlightsOn, markedPart } from "./notes";
import { afterTurn, asText, documentKind, jump, page, pageArea, pages, paper, paperNumber, pixelRatio, rightToLeft, turn, version } from "./phone";
import { active, matchesOn } from "./phone-search";
import { spotted } from "./store";
import type { PageRect, SelectedPart } from "./types";

/** The pages of the phone's reader: what lies on them, how they are zoomed and how text on them is chosen. */

export const MOST_ZOOM = 5;
/** A page is drawn with no more pixels than this, however far it is zoomed. */
const MOST_PIXELS = 16_000_000;

export interface Point {
  x: number;
  y: number;
}

/** How far the page that is read is zoomed, and which part of it is seen. */
export const zoom = signal(1);
const offset = signal<Point>({ x: 0, y: 0 });
/** Pages that stay as they are can be zoomed; text is set larger. */
export const zooms = () => documentKind() !== "book" && !asText();

const scrolls: (ScrollRef | undefined)[] = [];
const slotOf = (index: number) => ((index % 3) + 3) % 3;

/** The size a page has on the screen before it is zoomed. */
export function sizeOf(index: number) {
  const { width, height } = pages()[index] ?? { width: 1, height: 1 };
  const scale = Math.min(pageArea().width / width, pageArea().height / height);
  return { width: Math.round(width * scale), height: Math.round(height * scale) };
}

/** The place on the page, 0..1, at a point of the screen. It may lie outside of the page. */
export function placeAt(point: Point): Point {
  const size = sizeOf(page());
  const { left, top, width, height } = pageArea();
  return {
    x: ((point.x - left + offset().x) / zoom() - (width - size.width) / 2) / size.width,
    y: ((point.y - top + offset().y) / zoom() - (height - size.height) / 2) / size.height,
  };
}

/** The point of the screen where a place on the page is. */
export function pointOf(place: Point): Point {
  const size = sizeOf(page());
  const { left, top, width, height } = pageArea();
  return {
    x: ((width - size.width) / 2 + place.x * size.width) * zoom() - offset().x + left,
    y: ((height - size.height) / 2 + place.y * size.height) * zoom() - offset().y + top,
  };
}

/** From where to where the text around a place goes: the width of its column. `null` where there is no text. */
export function columnAt(rects: PageRect[], place: Point): { from: number; to: number } | null {
  const near = rects.filter((rect) => rect.width > 0 && rect.y < place.y + 0.06 && rect.y + rect.height > place.y - 0.06);
  let found = near.filter((rect) => rect.x <= place.x && rect.x + rect.width >= place.x);
  if (found.length === 0)
    return null;
  // A line that goes over all the columns, such as a title close by, is not of this one.
  const lines = found.map(({ width }) => width).sort((a, b) => a - b);
  const usual = lines[Math.floor(lines.length / 2)];
  found = found.filter(({ width }) => width <= usual * 1.4);
  let [from, to] = [Math.min(...found.map(({ x }) => x)), Math.max(...found.map(({ x, width }) => x + width))];
  // A sentence ends within a line: what goes on right behind it is of the same column.
  for (let grown = true; grown;) {
    grown = false;
    for (const { x, width } of near)
      if (width <= usual * 1.4 && x <= to + 0.012 && x + width >= from - 0.012 && (x < from || x + width > to)) {
        [from, to] = [Math.min(from, x), Math.max(to, x + width)];
        grown = true;
      }
  }
  return { from, to };
}

/** How far a zoomed page is pulled past its edge before it turns. */
const PULL = 40;
/** Which way a zoomed page turns that is dragged from one place to another: only when it lay at that edge already, so that looking around does not turn it. */
export function pulledPast(from: number, to: number, width: number, scale: number) {
  const end = width * (scale - 1);
  return from < 2 && to < -PULL ? -1 : from > end - 2 && to > end + PULL ? 1 : 0;
}

/** Zooms in on the column of text at a point of the screen, or out again. */
export async function zoomAt(point: Point) {
  const on = page();
  const scroll = scrolls[slotOf(on)];
  if (!scroll)
    return;
  if (zoom() > 1.01)
    return scroll.zoomTo({ scale: 1, animated: true });
  const { left, top, width } = pageArea();
  const size = sizeOf(on);
  const place = placeAt(point);
  const sentences = await Pdf.sentences(on).then((answer) => JSON.parse(answer) as { rects: PageRect[] }[]).catch(() => []);
  const column = columnAt(sentences.flatMap(({ rects }) => rects), place);
  if (on !== page())
    return;
  const scale = column ? Math.max(1.4, Math.min(4, (width - 24) / ((column.to - column.from) * size.width))) : 2.5;
  const x = column ? (width - size.width) / 2 + (column.from + column.to) / 2 * size.width : point.x - left;
  scroll.zoomTo({ scale, x, y: point.y - top, animated: true });
}

export const inside = (rect: PageRect, point: Point, room = 0) =>
  point.x >= rect.x - room && point.x <= rect.x + rect.width + room && point.y >= rect.y - room && point.y <= rect.y + rect.height + room;

/** A finger is held on the text: it chooses, and a zoomed page stays where it is. */
export const holding = signal(false);

/** The text that is chosen. */
export interface Chosen {
  page: number;
  text: string;
  part: SelectedPart;
}
export const chosenText = signal<Chosen | null>(null);

let selecting = false;
let next: (() => Promise<void>) | undefined;
/** Chooses the text between two places of the page, or the word at the first. Only the latest wish counts while the finger moves faster than the answers come. */
export async function choose(from: Point, to: Point, word = false) {
  const on = page();
  const share = (value: number) => Math.max(0, Math.min(1, value));
  next = async () => {
    const before = version();
    const answer = JSON.parse(await Pdf.select(on, share(from.x), share(from.y), share(to.x), share(to.y), word)) as SelectedPart & { text: string };
    // While a finger moves, a place without text leaves what was chosen.
    if (before === version() && on === page() && answer.text !== "" && answer.rects.length > 0)
      chosenText.set({ page: on, text: answer.text, part: { page: on, rects: answer.rects, from: answer.from, to: answer.to } });
  };
  if (selecting)
    return;
  selecting = true;
  try {
    while (next) {
      const wish: () => Promise<void> = next;
      next = undefined;
      await wish().catch(() => undefined);
    }
  } finally {
    selecting = false;
  }
}

interface PageLink {
  rects: PageRect[];
  page: number;
  address: string;
}
/** The links of the page that is read, and of which page they are. */
let links: { of: string; found: PageLink[] } = { of: "", found: [] };

/** Follows the link at a place of the page. Returns whether there is one. */
export function followAt(place: Point) {
  const link = links.of === `${version()}:${page()}` ? links.found.findLast(({ rects }) => rects.some((rect) => inside(rect, place, 0.004))) : undefined;
  if (!link)
    return false;
  if (link.page >= 0)
    jump(link.page);
  else if (/^(https?|mailto):/i.test(link.address))
    void AlertDialog.show({
      title: t("打开这个链接？"), description: link.address,
      actions: [{ id: "no", label: t("取消"), role: "cancel" }, { id: "open", label: t("打开") }],
    }).then(({ action }) => action === "open" ? openUrl(link.address) : undefined).catch(() => undefined);
  return true;
}

afterTurn.push(() => {
  const [of, on] = [`${version()}:${page()}`, page()];
  chosenText.set(null);
  zoom.set(1);
  offset.set({ x: 0, y: 0 });
  // The page that was left lies unzoomed when the reader comes back to it.
  for (const scroll of scrolls)
    scroll?.zoomTo({ scale: 1, animated: false });
  void Pdf.links(on).then((answer) => { links = { of, found: JSON.parse(answer) as PageLink[] }; }).catch(() => undefined);
});

const part = (rect: PageRect) => ({
  position: "absolute" as const, left: `${rect.x * 100}%` as const, top: `${rect.y * 100}%` as const, width: `${rect.width * 100}%` as const, height: `${rect.height * 100}%` as const,
});

/** Colors lie over light paper as a marker's do and shine on dark paper: the letters stay as clear as they are. */
const blended = () => ({ mixBlendMode: paper() === "dark" || paper() === "black" ? "screen" as const : "multiply" as const });
const ALL = { position: "absolute", left: 0, top: 0, right: 0, bottom: 0 } as const;

/** What lies over the text: what was marked, what was found and what is chosen. */
function Overlay(props: { index: number }) {
  return (
    <View style={{ ...ALL, ...blended(), pointerEvents: "none" }}>
      <Each of={highlightsOn(props.index).filter(({ style }) => style !== "note" && style !== "ink")} key={(item) => item.id}>
        {(item) => (
          <View style={ALL} testID={`phone-mark-${props.index + 1}`}>
            {item().rects.map((rect) => (
              <View style={{ ...part(markedPart(rect, item().style)), backgroundColor: item().style === "mark" ? HIGHLIGHT_PAINT[item().color].mark : HIGHLIGHT_PAINT[item().color].swatch }} />
            ))}
          </View>
        )}
      </Each>
      <Each of={matchesOn(props.index)} key={({ at }) => `${at}`}>
        {(found) => (
          <View style={ALL}>
            {found().match.rects.map((rect) => <View style={{ ...part(rect), borderRadius: 2, backgroundColor: found().at === active() ? "#ff950088" : "#ffd60a55" }} />)}
          </View>
        )}
      </Each>
      <If when={saidOn(props.index).length > 0}>
        {saidOn(props.index).map((rect) => <View testID="phone-said" style={{ ...part(rect), borderRadius: 3, backgroundColor: "#0a84ff30" }} />)}
      </If>
      <If when={spotted()?.page === props.index}>
        {(spotted()?.rects ?? []).map((rect) => <View testID="phone-spotted" style={{ ...part(rect), borderRadius: 2, backgroundColor: "#ff8a0066" }} />)}
      </If>
      <If when={chosenText()?.page === props.index}>
        {(chosenText()?.part.rects ?? []).map((rect) => <View testID="phone-chosen" style={{ ...part(rect), backgroundColor: "#0a84ff44" }} />)}
      </If>
    </View>
  );
}

/** One of the three pages that are there at once: the one that is read and those beside it. Turning gives one of them another page and leaves two alone. */
export function Slot(props: { slot: number }) {
  const index = () => {
    const near = page() - 1;
    return near + slotOf(props.slot - near);
  };
  const there = () => index() >= 0 && index() < pages().length;
  const size = () => sizeOf(index());
  const wanted = () => `${version()}:${index()}:${paperNumber()}`;
  const drawn = signal("");
  /** A page that is zoomed is drawn anew with more pixels, in few steps, once the fingers let go. */
  const sharp = signal(1);
  const most = () => Math.max(1, Math.sqrt(MOST_PIXELS / Math.max(1, size().width * size().height)) / pixelRatio());
  let waiting: ReturnType<typeof setTimeout> | undefined;
  effect(() => {
    const scale = index() === page() ? zoom() : 1;
    clearTimeout(waiting);
    waiting = setTimeout(() => sharp.set(scale <= 1.01 ? 1 : Math.min(most(), Math.ceil(scale * 2) / 2)), 180);
  });
  let from = 0;
  const content = () => (
    <View style={{ width: pageArea().width, height: pageArea().height, alignItems: "center", justifyContent: "center" }}>
      <If when={there()}>
        <View style={{ width: size().width, height: size().height }}>
          <PageImage
            testID={`phone-page-${index() + 1}`} page={index()} width={size().width} height={size().height} pixelRatio={pixelRatio() * sharp()} colors={paperNumber()} version={version()}
            style={{ width: size().width, height: size().height, opacity: drawn() === wanted() ? 1 : 0 }} onLoad={() => drawn.set(wanted())}
          />
          <Overlay index={index()} />
        </View>
      </If>
    </View>
  );
  return (
    <View style={{ position: "absolute", top: 0, left: (rightToLeft() ? -1 : 1) * index() * pageArea().stride, width: pageArea().width, height: pageArea().height }}>
      <If when={zooms()} else={content()}>
        <Scroll
          ref={(scroll) => { scrolls[props.slot] = scroll; }} testID={`phone-zoom-${index() + 1}`} minimumZoomScale={1} maximumZoomScale={MOST_ZOOM} scrollbar={false} scrollable={!holding()}
          style={{ width: pageArea().width, height: pageArea().height, overflow: "visible" }}
          onScroll={({ zoomScale, offset: at }) => {
            if (index() !== page())
              return;
            zoom.set(zoomScale);
            offset.set({ x: at.x, y: at.y });
          }}
          onScrollDragStart={({ offset: at }) => { from = at.x; }}
          onScrollDragEnd={({ offset: at }) => {
            const side = index() === page() && zoom() > 1.01 && !holding() ? pulledPast(from, at.x, pageArea().width, zoom()) : 0;
            if (side !== 0)
              turn((rightToLeft() ? -side : side) as 1 | -1);
          }}
        >
          {content()}
        </Scroll>
      </If>
    </View>
  );
}
