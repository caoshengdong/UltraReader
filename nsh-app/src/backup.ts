import { t } from "./i18n";
import { Storage } from "nsh";
import { toast } from "nsh-omarchy";
import { Pdf } from "ultra-reader-native";
import { joinAnswers } from "./answers";
import { joinCatalogs, plainAddress } from "./catalogs";
import { joinDictionaries } from "./dictionary";
import { joinLibrary, library } from "./library";
import { joinMarks } from "./marks";
import { joinNotes } from "./notes";
import { loadPreferences } from "./preferences";
import { joinShelf } from "./shelf";
import { joinStats } from "./stats";
import { errorText } from "./store";

const FORMAT = "ultrareader-backup";
/** What is kept, by its key in the storage: the records first, then how the reader likes things. */
const RECORDS = ["library", "notes", "marks", "stats", "shelf", "dictionaries", "forms", "catalogs"] as const;
const SETTINGS = ["reading", "theme", "language", "speech", "autoread", "gestures", "keys"] as const;

type Backup = Partial<Record<typeof RECORDS[number] | typeof SETTINGS[number], string>>;

/** Everything the reader keeps, as the text of a file. */
export async function backupText(now = new Date()) {
  const kept: Backup = {};
  for (const key of [...RECORDS, ...SETTINGS]) {
    const value = await Storage.getItem(key);
    if (value !== null)
      kept[key] = value;
  }
  // A file that is passed on tells nobody a password.
  const catalogs = parsed(kept.catalogs ?? "null") as { sources?: { url: string; search?: string }[] } | null;
  if (Array.isArray(catalogs?.sources)) {
    kept.catalogs = JSON.stringify({ ...catalogs, sources: catalogs.sources.map((it) => ({
      ...it, url: plainAddress(it.url), ...(it.search ? { search: plainAddress(it.search) } : {}),
    })) });
  }
  return JSON.stringify({ format: FORMAT, version: 1, made: now.toISOString(), kept });
}

function parsed(text: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    return null;
  }
}

/** Joins what a backup holds to what is known now: nothing that is here goes. Returns how many documents it told of. */
export async function restore(text: string) {
  const backup = parsed(text) as { format?: unknown; version?: unknown; kept?: unknown } | null;
  if (backup?.format !== FORMAT || typeof backup.kept !== "object" || backup.kept === null)
    throw new Error(t("这不是 UltraReader 的备份文件"));
  if (backup.version !== 1)
    throw new Error(t("这份备份来自更新的版本，请先更新 UltraReader"));
  const kept = backup.kept as Record<string, unknown>;
  const part = (key: string) => typeof kept[key] === "string" ? parsed(kept[key]) : null;
  // On a new computer the reader has made no choices yet.
  const fresh = library().length === 0;
  const documents = joinLibrary(part("library"));
  joinNotes(part("notes"));
  joinMarks(part("marks"));
  joinStats(part("stats"));
  joinShelf(part("shelf"));
  joinDictionaries(part("dictionaries"));
  joinAnswers(part("forms"));
  if (part("catalogs") !== null)
    joinCatalogs(part("catalogs"));
  // Settings are only taken where the reader has made none, as on a new computer. Most count from the next start.
  for (const key of SETTINGS) {
    const value = kept[key];
    if (typeof value === "string" && (await Storage.getItem(key) === null || (fresh && key === "reading")))
      await Storage.setItem(key, value);
  }
  if (fresh)
    await loadPreferences();
  return documents;
}

export async function saveBackup() {
  try {
    const day = new Date().toISOString().slice(0, 10);
    const path = await Pdf.save(t("备份阅读记录"), `UltraReader ${day}.json`, t("备份文件"), "json", await backupText());
    if (path !== "")
      toast({ id: "backup", title: t("已备份阅读记录"), description: path, kind: "success", timeout: 2500 });
  } catch (error) {
    toast({ id: "backup", title: t("无法备份"), description: errorText(error), kind: "error" });
  }
}

export async function openBackup() {
  try {
    const text = await Pdf.pickText(t("恢复阅读记录"), t("备份文件"), "json");
    if (text === "")
      return;
    const documents = await restore(text);
    toast({ id: "backup", title: t("已恢复阅读记录"), description: t("{0} 份文档的记录已并入", documents), kind: "success", timeout: 3000 });
  } catch (error) {
    toast({ id: "backup", title: t("无法恢复"), description: errorText(error), kind: "error" });
  }
}
