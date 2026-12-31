import { computed, effect, signal, Storage, untracked } from "nsh";
import { toast } from "nsh-omarchy";
import { t } from "./i18n";
import { keepRecord } from "./keep";
import { currentPage, dailyGoal, documentVersion, pagePosition, pages, plainId } from "./store";
import { chapterAt, chapters, lastShownPage, pagesLeft } from "./chapters";

const STORAGE_KEY = "stats";
/** A page looked at for longer counts as this much: the reader may have left. In seconds. */
const LONGEST_LOOK = 120;
/** A page passed faster was leafed through, not read. */
const SHORTEST_LOOK = 2;
/** What has to be known of the reader's pace before it is told: seconds, and pages. */
const ENOUGH = { seconds: 60, pages: 5 };
const MOST_DAYS = 730;
const TICK = 20_000;

export interface ReadingTime {
  seconds: number;
  /** Pages read, counted each time. */
  pages: number;
}

export interface DocumentStats extends ReadingTime {
  /** How much of the document was read, 1 for all of it: pages of a book change with its type size. */
  share: number;
  /** The days it was read on. */
  days: number;
  lastDay: string;
}

export interface Stats {
  /** By day, as `dayKey` names it. */
  days: Record<string, ReadingTime>;
  /** By `DocumentInfo.id`. */
  documents: Record<string, DocumentStats>;
  /** The day the reader cleared them last: what other computers told of before is left out. */
  since?: string;
}

export const stats = signal<Stats>({ days: {}, documents: {} });

/** The file of a document was written anew: the time spent on it goes on. */
export function renameStats(from: string, to: string) {
  const { [from]: own, ...documents } = stats().documents;
  const other = documents[to];
  if (own && from !== to)
    stats.set({ ...stats(), documents: { ...documents, [to]: !other ? own : {
      seconds: own.seconds + other.seconds, pages: own.pages + other.pages, share: own.share + other.share, days: Math.max(own.days, other.days),
      lastDay: own.lastDay > other.lastDay ? own.lastDay : other.lastDay,
    } } });
}
export const statsOpen = signal(false);

export function dayKey(date: Date) {
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
}

const count = (value: unknown) => typeof value === "number" && Number.isFinite(value) && value > 0 ? value : 0;

function read(value: unknown): Stats {
  const saved = value as Partial<Stats> | null;
  const days = Object.entries(saved?.days ?? {}).filter(([day]) => /^\d{4}-\d\d-\d\d$/.test(day))
    .map(([day, item]) => [day, { seconds: count(item?.seconds), pages: count(item?.pages) }] as const);
  const documents = Object.entries(saved?.documents ?? {}).map(([id, item]) => [id, {
    seconds: count(item?.seconds), pages: count(item?.pages), share: count(item?.share), days: count(item?.days),
    lastDay: typeof item?.lastDay === "string" ? item.lastDay : "",
  }] as const);
  const since = typeof saved?.since === "string" ? { since: saved.since } : {};
  return { days: Object.fromEntries(days), documents: Object.fromEntries(documents), ...since };
}

export async function loadStats() {
  try {
    stats.set(read(JSON.parse(await Storage.getItem(STORAGE_KEY) ?? "{}")));
  } catch {
    // Unreadable statistics are the same as none.
  }
}

export const readStats = read;
/** What was read on the reader's other computers. */
export const elsewhere = signal<Stats[]>([]);
/** By day, what was read on all computers together. */
export const everyDay = computed(() => {
  const days = { ...stats().days };
  for (const other of elsewhere()) {
    for (const [day, { seconds, pages }] of Object.entries(other.days)) {
      if (day <= (stats().since ?? ""))
        continue;
      // The very same time was taken over by a backup, not read twice.
      if (days[day]?.seconds !== seconds)
        days[day] = { seconds: (days[day]?.seconds ?? 0) + seconds, pages: (days[day]?.pages ?? 0) + pages };
    }
  }
  return days;
});

/** Joins the statistics of a backup: of a day or a document that both know, the longer time counts, as one mostly holds the other. */
export function joinStats(saved: unknown) {
  if (typeof saved !== "object" || saved === null)
    return;
  const other = read(saved);
  const join = <T extends ReadingTime>(own: Record<string, T>, more: Record<string, T>) => ({
    ...own, ...Object.fromEntries(Object.entries(more).filter(([key, item]) => item.seconds > (own[key]?.seconds ?? -1))),
  });
  stats.set({ ...stats(), days: join(stats().days, other.days), documents: join(stats().documents, other.documents) });
  void saveStats();
}

let saving: ReturnType<typeof setTimeout> | undefined;

export function saveStats() {
  clearTimeout(saving);
  saving = undefined;
  return keepRecord(STORAGE_KEY, stats());
}

/** Adds what was read of a document to its count and to the day's. */
export function addReading(id: string, seconds: number, read: number, pageCount: number, now = new Date()) {
  if (id === "" || (seconds <= 0 && read <= 0))
    return;
  const day = dayKey(now);
  const { days, documents } = stats();
  const today = days[day] ?? { seconds: 0, pages: 0 };
  const known = documents[id] ?? { seconds: 0, pages: 0, share: 0, days: 0, lastDay: "" };
  const kept = Object.keys(days).sort().slice(-MOST_DAYS);
  stats.set({
    ...stats(),
    days: {
      ...Object.fromEntries(kept.map((key) => [key, days[key]])),
      [day]: { seconds: today.seconds + seconds, pages: today.pages + read },
    },
    documents: {
      ...documents,
      [id]: {
        seconds: known.seconds + seconds, pages: known.pages + read, share: known.share + read / Math.max(1, pageCount),
        days: known.days + (known.lastDay === day ? 0 : 1), lastDay: day,
      },
    },
  });
  const goal = dailyGoal() * 60;
  if (goal > 0 && today.seconds < goal && today.seconds + seconds >= goal)
    toast({ id: "goal", title: t("今天的目标达成了：{0} 分钟", dailyGoal()), kind: "success", timeout: 4000 });
  saving ??= setTimeout(() => void saveStats(), 5000);
}

export function forgetStats() {
  const before = stats();
  stats.set({ days: {}, documents: {}, since: dayKey(new Date()) });
  void saveStats();
  return () => {
    stats.set(before);
    void saveStats();
  };
}

/** The seconds that reading `left` pages takes this reader in this document, or undefined while that is not known. */
export function secondsFor(left: number) {
  const known = stats().documents[plainId()];
  if (!known || known.seconds < ENOUGH.seconds || known.pages < ENOUGH.pages || known.share <= 0)
    return undefined;
  return left / Math.max(1, pages().length) * known.seconds / known.share;
}

/** The time left in this chapter and in the document, in seconds. */
export function timeLeft() {
  const left = pagesLeft();
  return { chapter: secondsFor(left.chapter), all: secondsFor(left.all) };
}

/** The days in a row the reader read on, up to today or yesterday. */
export function streak(days: Stats["days"], now = new Date()) {
  const day = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const read = () => (days[dayKey(day)]?.seconds ?? 0) >= 60;
  if (!read())
    day.setDate(day.getDate() - 1);
  let found = 0;
  while (read()) {
    ++found;
    day.setDate(day.getDate() - 1);
  }
  return found;
}

/** The last `length` days, the oldest first. */
export function lastDays(days: Stats["days"], length: number, now = new Date()) {
  return Array.from({ length }, (_, index) => {
    const date = new Date(now.getFullYear(), now.getMonth(), now.getDate() - (length - 1 - index));
    return { date, seconds: days[dayKey(date)]?.seconds ?? 0, pages: days[dayKey(date)]?.pages ?? 0 };
  });
}

/** Counts the reading of the open document while the app runs. Returns a function that saves what is left. */
export function keepStats(clock = () => Date.now()) {
  const nothing = { id: "", page: -1, version: -1, shown: 1, count: 1, since: 0, counted: 0, seen: 0 };
  let looking = { ...nothing };
  /** Adds the time since it was last added, and `read` pages that are done. */
  const settle = (read: number) => {
    const now = clock();
    const seconds = Math.max(looking.counted, Math.min(LONGEST_LOOK, (now - looking.since) / 1000));
    const more = seconds - looking.counted;
    if (looking.id === "" || looking.seen + more < SHORTEST_LOOK)
      return;
    looking.counted = seconds;
    looking.seen += more;
    addReading(looking.id, more, read, looking.count, new Date(now));
  };
  effect(() => {
    const id = plainId();
    const page = currentPage();
    const version = documentVersion();
    const count = pages().length;
    const shown = Math.max(1, lastShownPage() - page + 2);
    untracked(() => {
      if (id === looking.id && page === looking.page && version === looking.version)
        return;
      // A page counts once it is left for another one of the same layout.
      settle(id === looking.id && version === looking.version ? looking.shown : 0);
      looking = { id, page, version, shown, count, since: clock(), counted: 0, seen: 0 };
    });
  });
  effect(() => {
    // Scrolling on a page shows that the reader is still there.
    pagePosition();
    untracked(() => {
      settle(0);
      looking.since = clock();
      looking.counted = 0;
    });
  });
  const timer = setInterval(() => settle(0), TICK);
  return async () => {
    clearInterval(timer);
    settle(0);
    await saveStats();
  };
}

/** The chapter the reader is in, by its heading. */
export const chapterTitle = () => chapters()[chapterAt(lastShownPage())]?.title.trim() ?? "";
