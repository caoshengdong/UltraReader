import { t } from "./i18n";
import { effect, keymap, signal, Text, untracked, View } from "nsh";
import { Caption } from "nsh-omarchy";
import { PageImage, Pdf } from "ultra-reader-native";
import { currentSpread, documentVersion, pageVersion, jumpToPage, linkRequest, pages } from "./store";
import type { PageRect } from "./types";

/** A link on a page: it leads to a page of the document, from 0, or to an address and then `page` is -1. */
export interface PageLink {
  rects: PageRect[];
  page: number;
  address: string;
}

const inside = (rect: PageRect, point: { x: number; y: number }) =>
  point.x >= rect.x && point.x <= rect.x + rect.width && point.y >= rect.y && point.y <= rect.y + rect.height;

/** The links of the pages the pointer was over, for the open document as it is laid out now. */
const known = new Map<number, PageLink[] | Promise<PageLink[]>>();
let knownVersion = -1;

/** The links of a page. They are asked for once. */
export function linksOf(page: number): PageLink[] | Promise<PageLink[]> {
  if (knownVersion !== documentVersion()) {
    known.clear();
    knownVersion = documentVersion();
  }
  const links = known.get(page);
  if (links)
    return links;
  const version = knownVersion;
  const asked = Pdf.links(page).then((answer) => JSON.parse(answer) as PageLink[]).catch((): PageLink[] => []).then((found) => {
    if (version === knownVersion)
      known.set(page, found);
    return found;
  });
  known.set(page, asked);
  return asked;
}

/** The link at a point of a page (0..1), or null, also while the links are not known yet. */
export function linkUnder(page: number, point: { x: number; y: number }): PageLink | null {
  const links = linksOf(page);
  return Array.isArray(links) ? links.findLast((link) => link.rects.some((rect) => inside(rect, point))) ?? null : null;
}

/** Goes where a link leads. An address is only opened once the reader says so. */
export function follow(link: { page: number; address: string }) {
  if (link.page >= 0)
    jumpToPage(link.page + 1);
  else if (/^(https?|mailto):/i.test(link.address))
    linkRequest.set(link.address);
}

export async function followLink(page: number, point: { x: number; y: number }) {
  const link = JSON.parse(await Pdf.link(page, point.x, point.y)) as { page: number; address: string } | null;
  if (link)
    follow(link);
  return link !== null;
}

/** How long the pointer rests on a link before its target is shown. */
const PREVIEW_DELAY = 350;
/** The space between the pointer and the card. */
const AWAY = 18;

/** What the pointer is on: a link, and where, in points from the corner of its page. */
export interface PointedLink {
  link: PageLink;
  /** On the page as it lies, 0..1. */
  point: { x: number; y: number };
  /** On the page as it is shown, in points. */
  at: { x: number; y: number };
}

export interface PreviewPlace { left: number; top: number; width: number; height: number }

/** Where the card goes: below the pointer, or above it where there is more room, and always on the page. */
export function previewPlace(at: { x: number; y: number }, page: { width: number; height: number }, card: { width: number; height: number }): PreviewPlace {
  const width = Math.min(card.width, page.width - 16);
  const below = page.height - at.y - AWAY - 8;
  const above = at.y - AWAY - 8;
  const under = below >= card.height || below >= above;
  const height = Math.max(24, Math.min(card.height, under ? below : above));
  return {
    left: Math.max(8, Math.min(page.width - width - 8, at.x - width / 3)),
    top: under ? at.y + AWAY : at.y - AWAY - height,
    width, height,
  };
}

/** Shows what a link leads to while the pointer rests on it: a note, an entry of a bibliography, a figure. */
export function LinkPreview(props: {
  pointed: () => PointedLink | null; index: () => number; size: () => { width: number; height: number };
  pixelRatio: () => number; colors: () => number; paper: () => string;
}) {
  const shown = signal<{ pointed: PointedLink; y: number } | null>(null);
  effect(() => {
    const pointed = props.pointed();
    if (untracked(shown)?.pointed.link !== pointed?.link)
      shown.set(null);
    if (!pointed)
      return undefined;
    const timer = setTimeout(async () => {
      if (pointed.link.page < 0) {
        shown.set({ pointed, y: 0 });
        return;
      }
      const version = documentVersion();
      const link = JSON.parse(await Pdf.link(props.index(), pointed.point.x, pointed.point.y)) as { y: number } | null;
      if (link && version === documentVersion() && props.pointed()?.link === pointed.link)
        shown.set({ pointed, y: link.y });
    }, PREVIEW_DELAY);
    return () => clearTimeout(timer);
  });
  const target = () => shown()?.pointed.link.page ?? -1;
  const place = () => previewPlace(shown()?.pointed.at ?? { x: 0, y: 0 }, props.size(), target() < 0 ? { width: 420, height: 30 } : { width: 520, height: 230 });
  /** The target page is as wide as the card. */
  const height = () => {
    const page = pages()[target()];
    return page ? Math.round(place().width / page.width * page.height) : 0;
  };
  const top = () => -Math.max(0, Math.min(height() - place().height, (shown()?.y ?? 0) * height() - 12));
  return (
    <If when={shown() !== null}>
      <View
        testID="link-preview" class="absolute overflow-hidden border border-border bg-background shadow-lg"
        style={{ ...place(), pointerEvents: "none" }}
      >
        <If when={target() >= 0} else={
          <View class="flex-1 justify-center px-2">
            <Text class="text-xs text-foreground" style={{ numberOfLines: 1 }}>{shown()?.pointed.link.address}</Text>
          </View>
        }>
          <PageImage
            testID="link-preview-page" page={Math.max(0, target())} width={place().width} height={height()} rotation={0}
            pixelRatio={props.pixelRatio()} colors={props.colors()} version={pageVersion()}
            style={{ position: "absolute", left: 0, top: top(), width: place().width, height: height(), backgroundColor: props.paper() }}
          />
          <View class="absolute border border-border bg-background px-2 py-1" style={{ right: 6, bottom: 6 }}>
            <Caption>{t("第 {0} 页", target() + 1)}</Caption>
          </View>
        </If>
      </View>
    </If>
  );
}

/** Letters that are easy to reach, the easiest first. */
const HINT_LETTERS = "asdfghjklewiorupcvmn";

/** Short names for `count` things, none the beginning of another. */
export function hintNames(count: number): string[] {
  let length = 1;
  while (HINT_LETTERS.length ** length < count)
    ++length;
  return Array.from({ length: count }, (_, index) => {
    let name = "";
    for (let place = 0; place < length; ++place) {
      name = HINT_LETTERS[index % HINT_LETTERS.length] + name;
      index = Math.floor(index / HINT_LETTERS.length);
    }
    return name;
  });
}

interface Hint { name: string; page: number; link: PageLink }
/** The links of the shown pages with a name each, while one is chosen by keyboard. */
export const hints = signal<Hint[]>([]);
export const hintTyped = signal("");

export const closeHints = () => hints.set([]);

/** Names every link that is shown, for following one without the mouse. */
export async function openHints() {
  const version = documentVersion();
  const links = (await Promise.all(currentSpread().map(async (page) => (await linksOf(page)).map((link) => ({ page, link }))))).flat();
  if (version !== documentVersion())
    return;
  const names = hintNames(links.length);
  hintTyped.set("");
  hints.set(links.map((item, index) => ({ ...item, name: names[index] })));
}

function typeHint(letter: string) {
  const typed = hintTyped() + letter;
  const left = hints().filter(({ name }) => name.startsWith(typed));
  if (left.length === 0)
    return;
  hintTyped.set(typed);
  if (left[0].name !== typed)
    return;
  closeHints();
  follow(left[0].link);
}

/** Hears the letters while links are named. */
export function HintKeys() {
  for (const letter of HINT_LETTERS)
    keymap.bind(letter, () => typeHint(letter));
  keymap.bind("backspace", () => hintTyped.update((typed) => typed.slice(0, -1)));
  return <View style={{ display: "none" }} />;
}

/** The names of the links on a page. `place` says where a rectangle of the page is shown. */
export function PageHints(props: { index: () => number; place: (rect: PageRect) => PageRect }) {
  const own = () => hints().filter(({ page, name }) => page === props.index() && name.startsWith(hintTyped()));
  return (
    <If when={own().length > 0}>
      <View class="absolute" style={{ left: 0, top: 0, right: 0, bottom: 0, pointerEvents: "none" }}>
        {own().map(({ name, link }) => (
          <View
            testID={`hint-${name}`} class="absolute border border-border shadow-sm"
            style={{
              left: `${props.place(link.rects[0]).x * 100}%`, top: `${props.place(link.rects[0]).y * 100}%`,
              paddingHorizontal: 4, backgroundColor: "#ffd60a",
            }}
          >
            <Text class="text-xs font-semibold" style={{ color: "#18191e" }}>{name.slice(hintTyped().length).toUpperCase()}</Text>
          </View>
        ))}
      </View>
    </If>
  );
}
