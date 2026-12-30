import { t } from "./i18n";
import { Scroll } from "nsh";
import { windowState } from "nsh/desktop";
import type { ViewProps } from "nsh";
import { screenRotation } from "./store";

/** A row of choices that may be wider than its panel, in a language of long words: it scrolls sideways. */
export function Sideways(props: { children?: ViewProps["children"] }) {
  return <Scroll horizontal scrollbar={false} style={{ flexGrow: 0 }}>{props.children}</Scroll>;
}

/** The width the interface has, which is the window's height while it is turned sideways. */
export function interfaceWidth() {
  const size = windowState()?.contentBounds.size ?? { width: 1200, height: 800 };
  return screenRotation() % 180 === 0 ? size.width : size.height;
}

/** When something was, in a few words. */
export function formatDay(time: number, now = new Date()) {
  if (time === 0)
    return "";
  const date = new Date(time);
  const midnight = (day: Date) => new Date(day.getFullYear(), day.getMonth(), day.getDate()).getTime();
  const days = Math.round((midnight(now) - midnight(date)) / 86_400_000);
  if (days === 0)
    return t("今天 {0}:{1}", date.getHours(), String(date.getMinutes()).padStart(2, "0"));
  if (days === 1)
    return t("昨天");
  // Each language writes a date its own way: its table orders the month, the day and the year.
  return date.getFullYear() === now.getFullYear() ? t("{0}月{1}日", date.getMonth() + 1, date.getDate())
    : t("{0}年{1}月{2}日", date.getFullYear(), date.getMonth() + 1, date.getDate());
}
