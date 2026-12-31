import { t } from "./i18n";
import { keepRecord } from "./keep";
import { keymap, signal, Storage, Text, View } from "nsh";
import { Shortcut, toast } from "nsh-omarchy";
import { Pdf } from "ultra-reader-native";
import { afterLeaving, currentPage, documentId, jumpToPage, pagePlaces, pages } from "./store";

const STORAGE_KEY = "marks";
const MOST_DOCUMENTS = 200;
const LETTERS = [..."abcdefghijklmnopqrstuvwxyz"];

/** A page from 1, and in a book the place in its text, which stays when the book is laid out anew. */
interface Mark { page: number; place?: string }

/** By the id of the document and the letter. */
let marks: Record<string, Record<string, Mark>> = {};
/** What the next letter does. */
export const marking = signal<"off" | "set" | "go">("off");

const read = (saved: unknown): typeof marks => typeof saved !== "object" || saved === null ? {} : Object.fromEntries(
  Object.entries(saved as typeof marks).filter(([, own]) => typeof own === "object" && own !== null)
    .map(([id, own]) => [id, Object.fromEntries(Object.entries(own).filter(([, mark]) => Number.isInteger(mark?.page) && mark.page > 0))]));

export async function loadMarks() {
  try {
    marks = read(JSON.parse(await Storage.getItem(STORAGE_KEY) ?? "{}"));
  } catch {
    // Unreadable marks are none.
  }
}

/** Joins the marks of a backup to those there are, which stay. */
export function joinMarks(saved: unknown) {
  const others = read(saved);
  for (const [id, own] of Object.entries(marks))
    others[id] = { ...others[id], ...own };
  marks = others;
  void keepRecord(STORAGE_KEY, marks);
}

/** The file of a document was written anew: its marks stay with it. */
export function renameMarks(from: string, to: string) {
  const { [from]: own, ...others } = marks;
  if (!own || from === to)
    return;
  marks = { ...others, [to]: { ...others[to], ...own } };
  void keepRecord(STORAGE_KEY, marks);
}

export const startMark = (what: "set" | "go") => {
  if (pages().length > 0)
    marking.set(what);
};

function setMark(letter: string) {
  const id = documentId();
  const { [id]: own, ...others } = marks;
  const place = pagePlaces()[currentPage() - 1];
  // The document marked last comes last, so that the oldest go first.
  marks = Object.fromEntries([...Object.entries(others), [id, { ...own, [letter]: { page: currentPage(), ...(place ? { place } : {}) } }] as const].slice(-MOST_DOCUMENTS));
  void keepRecord(STORAGE_KEY, marks);
  toast({ id: "mark", title: t("已记下位置 {0}", letter), timeout: 1500 });
}

async function goToMark(letter: string) {
  const mark = marks[documentId()]?.[letter];
  if (!mark) {
    toast({ id: "mark", title: t("没有位置 {0}", letter), kind: "warning", timeout: 1500 });
    return;
  }
  const found = mark.place ? await Pdf.locate(JSON.stringify({ position: mark.place, bookmarks: [], highlights: [] })).catch(() => "") : "";
  jumpToPage(found === "" ? mark.page : (JSON.parse(found) as { page: number }).page + 1);
}

afterLeaving.push(() => marking.set("off"));

/** Waits for the letter of a mark. */
export function MarkPrompt() {
  for (const letter of LETTERS) {
    keymap.bind(letter, () => {
      // The other of the two keys may have been pressed since.
      const what = marking();
      marking.set("off");
      if (what === "set")
        setMark(letter);
      else
        void goToMark(letter);
    });
  }
  const known = () => Object.entries(marks[documentId()] ?? {}).sort(([a], [b]) => a.localeCompare(b));
  return (
    <View class="absolute items-center" style={{ left: 0, right: 0, bottom: 24, pointerEvents: "none" }}>
      <View testID="mark-prompt" class="flex-row items-center gap-3 rounded-xl border border-border bg-popover px-4 py-2 shadow-lg">
        <Text class="text-sm text-foreground">{marking() === "set" ? t("按一个字母，记下现在的位置") : t("按一个字母，回到记下的位置")}</Text>
        {marking() === "go" ? known().slice(0, 12).map(([letter, { page }]) => (
          <View class="flex-row items-center gap-1"><Shortcut keys={letter} /><Text class="text-xs text-muted-foreground">{`${page}`}</Text></View>
        )) : null}
      </View>
    </View>
  );
}
