import { batch, effect, Storage } from "nsh";
import { FIT_MODES, PAGE_LAYOUTS, remember, VIEW_MODES } from "./library";
import {
  currentPage, documentId, documentPath, documentTitle, fitMode, pageColors, pageLayout, pagePosition, pages,
  reopenLast, rotation, showSidebar, sidebarSize, sidebarTab, viewMode, zoom,
} from "./store";
import type { PageColors, SidebarTab } from "./types";

const STORAGE_KEY = "reading";
const SAVE_DELAY = 400;
const PAGE_COLORS: PageColors[] = ["original", "sepia", "dark"];
const SIDEBAR_TABS: SidebarTab[] = ["pages", "outline"];

function restore<T>(value: unknown, choices: T[], apply: (choice: T) => void) {
  const choice = choices.find((candidate) => candidate === value);
  if (choice !== undefined)
    apply(choice);
}

export async function loadPreferences() {
  try {
    const saved = JSON.parse(await Storage.getItem(STORAGE_KEY) ?? "{}");
    batch(() => {
      restore(saved.fitMode, FIT_MODES, (value) => fitMode.set(value));
      restore(saved.viewMode, VIEW_MODES, (value) => viewMode.set(value));
      restore(saved.pageLayout, PAGE_LAYOUTS, (value) => pageLayout.set(value));
      restore(saved.pageColors, PAGE_COLORS, (value) => pageColors.set(value));
      restore(saved.showSidebar, [true, false], (value) => showSidebar.set(value));
      restore(saved.reopenLast, [true, false], (value) => reopenLast.set(value));
      restore(saved.sidebarTab, SIDEBAR_TABS, (value) => sidebarTab.set(value));
      if (saved.sidebarSize >= 140 && saved.sidebarSize <= 300)
        sidebarSize.set(saved.sidebarSize);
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
    const value = JSON.stringify({
      fitMode: fitMode(), viewMode: viewMode(), pageLayout: pageLayout(), pageColors: pageColors(),
      showSidebar: showSidebar(), sidebarSize: Math.round(sidebarSize()),
      sidebarTab: sidebarTab() === "outline" ? "outline" : "pages", reopenLast: reopenLast(),
    });
    preferences.schedule(() => Storage.setItem(STORAGE_KEY, value).catch(() => undefined));
  });
  let lastId = "";
  effect(() => {
    const item = {
      id: documentId(), title: documentTitle(), path: documentPath(), page: currentPage(),
      pageCount: pages().length, zoom: zoom(), rotation: rotation(), position: pagePosition(),
      view: { fitMode: fitMode(), viewMode: viewMode(), pageLayout: pageLayout() },
    };
    if (item.id === "")
      return;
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
