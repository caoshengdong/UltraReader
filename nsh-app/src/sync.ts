import { toast } from "nsh-omarchy";
import { saveWords } from "./dictionary";
import { t } from "./i18n";
import { keepsFor } from "./in-step";
import { isBehind } from "./keep";
import { elsewhere, readStats, stats } from "./stats";
import { currentPage, goToPlace, plainId, settleNotes } from "./store";
import { lookedUp, MOST_WORDS } from "./words";
import type { Looked } from "./words";

/** What the computer's app keeps in step with others: its words too, and the time spent reading. */

export * from "./in-step";

const isWord = (item: unknown): item is Looked =>
  typeof (item as Looked | null)?.word === "string" && typeof (item as Looked).book === "string" && Number.isFinite((item as Looked).at);

keepsFor({
  isBehind: () => isBehind("dictionaries"),
  items: () => Object.fromEntries(lookedUp().map((item) => [`w:${item.word.toLowerCase()}`, item])),
  isItem: (key, item) => key.startsWith("w:") && isWord(item),
  isFull: (key) => key.startsWith("w:") && lookedUp().length >= MOST_WORDS,
  change: (put, drop) => {
    const away = new Set([...drop, ...Object.keys(put)].filter((key) => key.startsWith("w:")));
    if (away.size === 0)
      return;
    const words = Object.entries(put).flatMap(([key, item]) => key.startsWith("w:") && isWord(item) ? [item] : []);
    lookedUp.update((before) => [...before.filter(({ word }) => !away.has(`w:${word.toLowerCase()}`)), ...words].sort((a, b) => b.at - a.at));
    saveWords();
  },
  open: plainId,
  // Offers to go where the reader was in the open document.
  tell: (document) => {
    if (document.page !== currentPage() || (document.place ?? "") !== "")
      toast({
        id: "elsewhere", title: t("在另一台设备上读到了第 {0} 页", document.page), timeout: 12_000,
        action: { label: t("跳过去"), onAction: () => void goToPlace(document.page, document.place) },
      });
  },
  settle: settleNotes,
  stats,
  hear: (others) => elsewhere.set(others.map(readStats)),
});
