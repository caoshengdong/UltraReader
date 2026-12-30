import { Storage } from "nsh";
import { keepRecord } from "./keep";

const STORAGE_KEY = "forms";
const MOST_DOCUMENTS = 50;

/** What is filled into a field of a form. */
export type Answer = { text: string } | { checked: boolean } | { chosen: number[] };

/** By document, what was filled in, under `page:field`, in its order. It is kept beside the file, like the notes. */
let all: Record<string, Record<string, Answer>> = {};

const isAnswer = (value: unknown): value is Answer => {
  const answer = value as { text?: unknown; checked?: unknown; chosen?: unknown } | null;
  return typeof answer?.text === "string" || typeof answer?.checked === "boolean" ||
    Array.isArray(answer?.chosen) && answer.chosen.every((index) => Number.isInteger(index) && index >= 0);
};

const read = (saved: unknown): typeof all => typeof saved !== "object" || saved === null || Array.isArray(saved) ? {}
  : Object.fromEntries(Object.entries(saved).map(([id, answers]) => [
    id, Object.fromEntries(Object.entries((answers ?? {}) as object).filter(([key, answer]) => /^\d+:\d+$/.test(key) && isAnswer(answer))) as Record<string, Answer>,
  ]));

export async function loadAnswers() {
  try {
    all = read(JSON.parse(await Storage.getItem(STORAGE_KEY) ?? "{}"));
  } catch {
    // Unreadable answers are the same as none.
  }
}

const save = () => keepRecord(STORAGE_KEY, all);

export const answersOf = (id: string) => Object.entries(all[id] ?? {}).map(([key, answer]) => {
  const [page, field] = key.split(":").map(Number);
  return { page, field, answer };
});

/** Takes in the forms of a backup that nothing is filled into here. */
export function joinAnswers(saved: unknown) {
  all = Object.fromEntries([...Object.entries(read(saved)).filter(([id]) => !(id in all)), ...Object.entries(all)].slice(-MOST_DOCUMENTS));
  void save();
}

/** The file of a document was written anew: what was filled in stays with it. */
export function renameAnswers(from: string, to: string) {
  const { [from]: own, ...others } = all;
  if (!own || from === to)
    return;
  all = { ...others, [to]: { ...others[to], ...own } };
  void save();
}

/** Keeps an answer as the latest one. */
export function keepAnswer(id: string, page: number, field: number, answer: Answer) {
  const { [id]: own, ...others } = all;
  const { [`${page}:${field}`]: _before, ...rest } = own ?? {};
  all = Object.fromEntries([...Object.entries(others), [id, { ...rest, [`${page}:${field}`]: answer }] as const].slice(-MOST_DOCUMENTS));
  void save();
}

export function forgetAnswers(id: string) {
  const { [id]: _own, ...others } = all;
  all = others;
  void save();
}
