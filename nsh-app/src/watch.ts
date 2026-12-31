import { Pdf } from "ultra-reader-native";
import { renameMarks } from "./marks";
import { renameStats } from "./stats";
import { effect, untracked } from "nsh";
import { afterLeaving, AS_TEXT, documentId, documentPath, plainId, reloadDocument } from "./store";

const INTERVAL = 2000;

/** Shows the open document as its file is now. */
export async function reload() {
  const before = plainId();
  await reloadDocument();
  if (documentId() !== "") {
    renameStats(before, plainId());
    renameMarks(before, plainId());
    renameMarks(before + AS_TEXT, plainId() + AS_TEXT);
  }
}

/**
 * Shows the open document anew when its file is written, as a program that makes PDFs does again
 * and again. A file is read once it stays as it is: before, it may be half written.
 */
export function watchDocument() {
  let path = "";
  let shown = "";
  let before = "";
  let looking = false;
  const timer = setInterval(async () => {
    if (looking)
      return;
    looking = true;
    try {
      const at = documentPath();
      const stamp = at === "" ? "" : await Pdf.stamp(at);
      if (at !== path) {
        path = at;
        shown = before = stamp;
      } else if (stamp !== shown && stamp === before && !stamp.endsWith(",0]")) {
        shown = stamp;
        await reload();
      }
      before = stamp;
    } catch {
      // What cannot be looked at now may be there the next time.
    } finally {
      looking = false;
    }
  }, INTERVAL);
  return () => clearInterval(timer);
}

/** Puts away what belonged to the last document when another one is shown, or none. */
export function watchLeaving() {
  let id = untracked(documentId);
  effect(() => {
    const now = documentId();
    if (now !== id)
      queueMicrotask(() => afterLeaving.forEach((put) => put()));
    id = now;
  });
}
