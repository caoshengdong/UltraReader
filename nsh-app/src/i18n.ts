import { localeSettings, signal, Storage } from "nsh";
import { TABLES } from "./locales";

/**
 * The interface is written in Simplified Chinese, and its text is the key of every other
 * language's table (`locales/<code>.json`). `tools/locales.py` lists the text and checks the tables.
 */
export const SOURCE_LANGUAGE = "zh-Hans";

/** The languages of the interface, each by its own name. */
export const LANGUAGES: { code: string; name: string }[] = [
  { code: "zh-Hans", name: "简体中文" }, { code: "zh-Hant", name: "繁體中文" }, { code: "en", name: "English" },
  { code: "ja", name: "日本語" }, { code: "ko", name: "한국어" }, { code: "es", name: "Español" },
  { code: "fr", name: "Français" }, { code: "de", name: "Deutsch" }, { code: "it", name: "Italiano" },
  { code: "pt-BR", name: "Português (Brasil)" }, { code: "nl", name: "Nederlands" }, { code: "pl", name: "Polski" },
  { code: "ru", name: "Русский" }, { code: "uk", name: "Українська" }, { code: "tr", name: "Türkçe" },
  { code: "id", name: "Bahasa Indonesia" }, { code: "vi", name: "Tiếng Việt" }, { code: "th", name: "ไทย" },
  { code: "hi", name: "हिन्दी" },
].filter(({ code }) => code === SOURCE_LANGUAGE || code in TABLES);

const STORAGE_KEY = "language";
/** The language the reader chose, or "auto" for the system's. */
export const languageChoice = signal("auto");

/** The interface language nearest to a BCP 47 tag, if there is one. */
export function languageFor(tag: string) {
  const parts = tag.toLowerCase().split("-");
  let code = parts[0];
  if (code === "zh")
    code = parts.includes("hant") || ["tw", "hk", "mo"].some((region) => parts.includes(region)) ? "zh-Hant" : "zh-Hans";
  if (code === "pt")
    code = "pt-BR";
  return LANGUAGES.find((language) => language.code === code)?.code;
}

/** The language shown: the chosen one, else the first of the system's that the interface speaks, else English. */
export function language() {
  if (languageChoice() !== "auto")
    return languageChoice();
  for (const tag of localeSettings().languages) {
    const code = languageFor(tag);
    if (code)
      return code;
  }
  return "en";
}

export async function loadLanguage() {
  const saved = await Storage.getItem(STORAGE_KEY).catch(() => null);
  if (saved && LANGUAGES.some(({ code }) => code === saved))
    languageChoice.set(saved);
}

export function setLanguage(code: string) {
  languageChoice.set(code === "auto" || LANGUAGES.some((item) => item.code === code) ? code : "auto");
  void Storage.setItem(STORAGE_KEY, languageChoice()).catch(() => undefined);
}

/** Languages that count nothing, and not only one thing, in the singular. */
const ZERO_IS_SINGULAR = ["fr", "pt-BR", "hi"];

/**
 * `text` in the language shown, with `{0}`, `{1}`… filled in. A translation gives a word that
 * depends on a number as `{0:day|days}`: the singular, then the plural. Languages with more
 * forms than two word such text so that it needs none ("Дней: {0}").
 * It reads the language, so what shows it follows a change of language. Text a table lacks is
 * shown in English, else as written.
 */
export function t(text: string, ...values: (string | number)[]) {
  const shown = language();
  const found = shown === SOURCE_LANGUAGE ? text : TABLES[shown]?.[text] ?? TABLES.en?.[text] ?? text;
  if (values.length === 0)
    return found;
  return found.replace(/\{(\d+)(?::([^{}|]*)\|([^{}|]*))?\}/g, (_, index, one?: string, many?: string) => {
    const value = values[Number(index)] ?? "";
    if (one === undefined)
      return String(value);
    return Number(value) === 1 || (Number(value) === 0 && ZERO_IS_SINGULAR.includes(shown)) ? one : many ?? "";
  });
}

/** Marks text of a table that is read before the language is known: `t()` translates it where it is shown. */
export const tr = (text: string) => text;

/**
 * A message of the native side, which writes in the source language: translated whole, or up to
 * the colon that the cause of a failure follows.
 */
export function tn(message: string) {
  const colon = message.indexOf("：");
  const known = (text: string) => language() === SOURCE_LANGUAGE || text in (TABLES[language()] ?? {}) || text in (TABLES.en ?? {});
  if (known(message) || colon < 0)
    return t(message);
  const head = message.slice(0, colon + 1);
  return known(head) ? t(head) + message.slice(colon + 1) : message;
}
