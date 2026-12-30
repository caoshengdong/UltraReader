import { computed } from "nsh";
import { currentPage, currentSpread, goToPage, jumpToPage, outline, pages } from "./store";
import type { OutlineItem } from "./types";

/** More headings than this are too many to walk through or to mark on a line. */
const MOST_CHAPTERS = 60;

/**
 * The headings that part the document: the outline down to the deepest level that still leaves few
 * enough of them. A page has one, the first that starts on it.
 */
export function chaptersOf(items: OutlineItem[]): OutlineItem[] {
  const known = items.filter((item) => item.page >= 0);
  const levels = [...new Set(known.map((item) => item.depth))].sort((a, b) => a - b);
  let best: OutlineItem[] = [];
  for (const level of levels) {
    const down = new Map<number, OutlineItem>();
    for (const item of known) {
      if (item.depth <= level && !down.has(item.page))
        down.set(item.page, item);
    }
    const found = [...down.values()].sort((a, b) => a.page - b.page);
    if (best.length >= 2 && found.length > MOST_CHAPTERS)
      break;
    best = found;
  }
  return best;
}

export const chapters = computed(() => chaptersOf(outline()));

/** The chapter that a page, from 0, belongs to: its place in `chapters()`, or -1 before the first. */
export function chapterAt(page: number) {
  const list = chapters();
  let found = -1;
  for (let index = 0; index < list.length && list[index].page <= page; ++index)
    found = index;
  return found;
}

/** The last page shown, from 0: of two beside each other the second. */
export const lastShownPage = () => currentSpread().at(-1) ?? Math.max(0, currentPage() - 1);

/** How many pages are left to the end of this chapter, and of the document. */
export function pagesLeft() {
  const page = lastShownPage();
  const next = chapters()[chapterAt(page) + 1];
  const all = Math.max(0, pages().length - 1 - page);
  return { chapter: next ? Math.max(0, next.page - 1 - page) : all, all };
}

/** To the next chapter, or to the start of this one and then to the one before, as players skip titles. */
export function changeChapter(direction: 1 | -1) {
  const list = chapters();
  if (list.length === 0) {
    goToPage(direction > 0 ? pages().length : 1);
    return;
  }
  if (direction > 0) {
    const next = list[chapterAt(lastShownPage()) + 1];
    if (next)
      jumpToPage(next.page + 1);
    return;
  }
  const first = currentSpread()[0] ?? currentPage() - 1;
  const here = chapterAt(first);
  const target = list[here]?.page === first ? list[here - 1] : list[here];
  jumpToPage((target?.page ?? 0) + 1);
}
