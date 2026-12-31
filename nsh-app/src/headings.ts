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

/** The part that a page, from 0, belongs to: its place in the list, or -1 before the first. */
export function headingAt(list: OutlineItem[], page: number) {
  let found = -1;
  for (let index = 0; index < list.length && list[index].page <= page; ++index)
    found = index;
  return found;
}
