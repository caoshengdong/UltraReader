import { readAnew, readsFrom, speech, stopSpeech } from "./aloud";
import { chapters } from "./chapters";
import { afterLeaving, afterLayout, autoRead, currentPage, currentSpread, documentId, goToPage, pages, revealSoon, selection, showPart } from "./store";

/** Reading aloud in the windows of the computer's app. */

export * from "./aloud";

readsFrom({
  id: documentId,
  pageCount: () => pages().length,
  chapters,
  from: () => {
    const part = selection()?.parts[0];
    return { page: part?.page ?? currentSpread()[0] ?? currentPage() - 1, rect: part?.rects[0] };
  },
  begins: () => autoRead.set("off"),
  begun: () => selection.set(null),
  show: (page, rect, still) => {
    if (!currentSpread().includes(page))
      goToPage(page + 1);
    if (!rect)
      return;
    showPart(page, rect);
    revealSoon(page, rect, still);
  },
});

/** Its voice does not read on after the document is gone. */
afterLeaving.push(() => {
  if (speech() !== "off")
    stopSpeech();
});

// The sentences are on other pages once a book is set in another size: they are read from the shown page on.
afterLayout.push(readAnew);
