import { computed } from "nsh";
import { currentPage, currentSpread, goToPage, jumpToPage, outline, pages } from "./store";
import { chaptersOf, headingAt } from "./headings";

export { chaptersOf };

export const chapters = computed(() => chaptersOf(outline()));

/** The chapter that a page, from 0, belongs to: its place in `chapters()`, or -1 before the first. */
export const chapterAt = (page: number) => headingAt(chapters(), page);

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
