import { batch, effect, Storage, untracked } from "nsh";
import { keepRecord } from "./keep";
import { FIT_MODES, PAGE_LAYOUTS, placeTime, recall, remember, VIEW_MODES } from "./library";
import {
  currentPage, likedColors, ownColors, setOwnColors, dailyGoal, documentId, documentVersion, GOALS, ink, INKS, rightToLeft, documentPath, documentTitle, fitMode, pageColors,
  calmBars, presenting, pageLayout, partIndex, documentKind, pagePlaces, pagePosition, pages, reopenLast, bookTypeset, commonTypeset, knownTypeset, lastTabs, openDocuments, rotation, rustEngine, sourceEditor, showSidebar, showStatus, sidebarSize, sidebarTab, viewMode, zoom, showsText, textOrigins, plainId,
} from "./store";
import type { PageColors, SidebarTab } from "./types";

const STORAGE_KEY = "reading";
const SAVE_DELAY = 400;
const PAGE_COLORS: PageColors[] = ["original", "sepia", "green", "gray", "dark", "black", "own"];
const SIDEBAR_TABS: SidebarTab[] = ["pages", "outline", "notes", "knowledge"];

function restore<T>(value: unknown, choices: T[], apply: (choice: T) => void) {
  const choice = choices.find((candidate) => candidate === value);
  if (choice !== undefined)
    apply(choice);
}

export async function loadPreferences() {
  try {
    const saved = JSON.parse(await Storage.getItem(STORAGE_KEY) ?? "{}");
    // The drawing is told of them also where they are the ones to begin with.
    await setOwnColors({ ...ownColors(), ...saved.ownColors });
    batch(() => {
      restore(saved.fitMode, FIT_MODES, (value) => fitMode.set(value));
      restore(saved.viewMode, VIEW_MODES, (value) => viewMode.set(value));
      restore(saved.pageLayout, PAGE_LAYOUTS, (value) => pageLayout.set(value));
      restore(saved.likedColors?.paper, PAGE_COLORS, (paper) => likedColors.update((liked) => ({ ...liked, paper })));
      restore(saved.likedColors?.night, PAGE_COLORS, (night) => likedColors.update((liked) => ({ ...liked, night })));
      restore(saved.pageColors, PAGE_COLORS, (value) => pageColors.set(value));
      restore(saved.showSidebar, [true, false], (value) => showSidebar.set(value));
      restore(saved.showStatus, [true, false], (value) => showStatus.set(value));
      restore(saved.ink, INKS, (value) => ink.set(value));
      restore(saved.dailyGoal, GOALS, (value) => dailyGoal.set(value));
      restore(saved.reopenLast, [true, false], (value) => reopenLast.set(value));
      if (typeof saved.sourceEditor === "string")
        sourceEditor.set(saved.sourceEditor.slice(0, 500));
      restore(saved.calmBars, [true, false], (value) => calmBars.set(value));
      restore(saved.rustEngine, [true, false], (value) => rustEngine.set(value));
      restore(saved.sidebarTab, SIDEBAR_TABS, (value) => sidebarTab.set(value));
      if (saved.sidebarSize >= 140 && saved.sidebarSize <= 300)
        sidebarSize.set(saved.sidebarSize);
      commonTypeset.set(knownTypeset(saved.typeset));
      lastTabs.open(saved.tabs, saved.shown);
    });
  } catch {
    // Unreadable preferences are the same as none.
  }
}

/** Runs `save` a moment after the last change. Returns a function that saves what is left at once. */
function saveLater() {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let pending: (() => Promise<void>) | undefined;
  const flush = () => {
    clearTimeout(timer);
    const save = pending;
    pending = undefined;
    return save?.();
  };
  return {
    flush,
    schedule(save: () => Promise<void>) {
      pending = save;
      clearTimeout(timer);
      timer = setTimeout(() => void flush(), SAVE_DELAY);
    },
  };
}

/** Saves the reader's preferences and place as they change. Call it once the saved ones are loaded. */
export function keepPreferences() {
  const preferences = saveLater();
  const place = saveLater();
  effect(() => {
    // A presentation has a view of its own, which is not the reader's choice.
    if (presenting())
      return;
    const value = {
      fitMode: fitMode(), viewMode: viewMode(), pageLayout: pageLayout(), pageColors: pageColors(),
      ownColors: ownColors(), likedColors: likedColors(),
      showSidebar: showSidebar(), showStatus: showStatus(), calmBars: calmBars(), sidebarSize: Math.round(sidebarSize()),
      sidebarTab: sidebarTab() === "search" ? "pages" : sidebarTab(), reopenLast: reopenLast(),
      rustEngine: rustEngine(), dailyGoal: dailyGoal(), ink: ink(), typeset: commonTypeset(), sourceEditor: sourceEditor(),
      tabs: openDocuments().map(({ id, path, title }) => ({ id: plainId(id), path, title })), shown: plainId(documentId()),
    };
    preferences.schedule(() => keepRecord(STORAGE_KEY, value));
  });
  let lastId = "";
  /** The page the document was opened or laid out anew at, or turned to last, and since when. */
  let stands = { id: "", version: -1, page: 0, at: 0 };
  const placeAt = (id: string, page: number) => {
    const version = documentVersion();
    if (stands.id !== id || stands.version !== version) {
      const known = recall(id);
      stands = { id, version, page, at: known ? placeTime(known) : 0 };
    } else if (stands.page !== page) {
      stands = { id, version, page, at: Date.now() };
    }
    return stands.at;
  };
  effect(() => {
    if (presenting() && !showsText()) {
      // The place counts, the way the page is shown does not.
      const id = documentId();
      const now = { page: currentPage(), position: 0, place: pagePlaces()[currentPage() - 1], placeAt: placeAt(id, currentPage()) };
      const known = recall(id);
      if (known && known.page !== now.page)
        place.schedule(() => remember({ ...known, ...now, readAt: Date.now() }));
      return;
    }
    const item = {
      id: documentId(), title: documentTitle(), path: documentPath(), page: currentPage(),
      pageCount: pages().length, zoom: zoom(), rotation: rotation(), position: pagePosition(),
      view: { fitMode: fitMode(), viewMode: viewMode(), pageLayout: pageLayout(), rightToLeft: rightToLeft() },
      place: pagePlaces()[currentPage() - 1], placeAt: placeAt(documentId(), currentPage()), 
      // The pages of a PDF have no layout of their own, but its text may have.
      typeset: documentKind() === "book" ? bookTypeset() ?? undefined : untracked(() => recall(documentId())?.typeset), part: partIndex() || undefined,
    };
    if (item.id === "")
      return;
    if (showsText()) {
      // Its pages are none of the PDF's: only how far the reader is counts for it.
      const known = recall(plainId());
      const page = (textOrigins()[currentPage() - 1] ?? 0) + 1;
      if (known && known.page !== page)
        place.schedule(() => remember({ ...known, page, position: 0, readAt: Date.now(), placeAt: Date.now() }));
      return;
    }
    // The last change of the previous document would be lost with its timer.
    if (item.id !== lastId)
      void place.flush();
    lastId = item.id;
    place.schedule(() => remember({ ...item, readAt: Date.now() }));
  });
  return async () => {
    await Promise.all([preferences.flush(), place.flush()]);
  };
}
