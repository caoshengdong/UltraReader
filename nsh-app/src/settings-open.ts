import { signal } from "nsh";

/** The pages of the settings. */
export type SettingsPage = "general" | "reading" | "model" | "voice" | "library" | "records" | "gestures" | "shortcuts" | "advanced";

export const settingsOpen = signal(false);
export const settingsPage = signal<SettingsPage>("general");
/** What changes the look of the pages, beside them, so that every change shows at once. */
export const panelOpen = signal(false);

let after: (() => void) | undefined;

/** Opens the settings at a page. Who needs one thing of them gives `then`: with that chosen they close, and it goes on. */
export function openSettings(page?: SettingsPage, then?: () => void) {
  if (page)
    settingsPage.set(page);
  after = then;
  panelOpen.set(false);
  settingsOpen.set(true);
}

export function closeSettings() {
  after = undefined;
  settingsOpen.set(false);
}

export const toggleSettings = () => settingsOpen() ? closeSettings() : openSettings();

/** What was asked for is chosen now. */
export function settled() {
  const then = after;
  if (!then)
    return;
  closeSettings();
  then();
}
