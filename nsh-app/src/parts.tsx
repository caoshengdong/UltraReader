import { t } from "./i18n";
import { colorScheme, Text, View } from "nsh";
import { currentWindow, windowState } from "nsh/desktop";
import type { ViewProps } from "nsh";
import { Caption } from "nsh-omarchy";
import { screenRotation } from "./store";

/** One of a few things: they stand in a row, and in more than one where a language has long words. */
export function Choices<T extends string>(props: {
  label: string; value: T; items: { value: T; label: string }[]; onChange: (value: T) => void; small?: boolean;
  /** They choose what is shown below. */
  tabs?: boolean;
}) {
  return (
    <View role={props.tabs ? "tablist" : "radiogroup"} accessibilityLabel={props.label} class="flex-row flex-wrap self-start rounded-lg bg-foreground/5 p-0.5" style={{ maxWidth: "100%" }}>
      {props.items.map((item) => {
        const chosen = () => props.value === item.value;
        return (
          <View
            role={props.tabs ? "tab" : "radio"} accessibilityLabel={item.label} accessibilityState={props.tabs ? { selected: chosen() } : { checked: chosen() }}
            class={`justify-center rounded-md ${props.small ? "px-2" : "px-3"} ${chosen() ? colorScheme() === "dark" ? "bg-foreground/15" : "bg-background shadow-sm" : "hover:bg-foreground/5"}`} style={{ height: props.small ? 22 : 28 }}
            onPress={() => {
              if (!chosen())
                props.onChange(item.value);
            }}
          >
            <Text class={`text-xs ${chosen() ? "text-foreground" : "text-muted-foreground"}`} style={{ numberOfLines: 1 }}>{item.label}</Text>
          </View>
        );
      })}
    </View>
  );
}

/** Something that is on or off. Its name may take more than one line. */
export function Toggle(props: { label: string; accessibilityLabel?: string; checked: boolean; disabled?: boolean; onChange: (event: { checked: boolean }) => void }) {
  return (
    <View
      role="switch" accessibilityLabel={props.accessibilityLabel ?? props.label} accessibilityState={{ checked: props.checked, disabled: props.disabled ?? false }}
      class="flex-row items-center gap-3 py-1" style={{ opacity: props.disabled ? 0.5 : 1 }}
      onPress={() => {
        if (!props.disabled)
          props.onChange({ checked: !props.checked });
      }}
    >
      <View
        class={`flex-row rounded-full p-0.5 transition-colors duration-150 ${props.checked ? "bg-primary" : "bg-foreground/15"}`}
        style={{ width: 38, height: 22, flexShrink: 0, justifyContent: props.checked ? "flex-end" : "flex-start" }}
      >
        <View class="rounded-full shadow-sm" style={{ width: 18, height: 18, backgroundColor: "#ffffff" }} />
      </View>
      <Text class="flex-1 text-sm text-foreground" style={{ minWidth: 0 }}>{props.label}</Text>
    </View>
  );
}

/** The width the interface has, which is the window's height while it is turned sideways. */
export function interfaceWidth() {
  const size = windowState()?.contentBounds.size ?? { width: 1200, height: 800 };
  return screenRotation() % 180 === 0 ? size.width : size.height;
}

/** The height of the bar at the window's top. The system's window buttons are centred in it. */
export const TOP_BAR_HEIGHT = 44;

/**
 * The room the system's window buttons take at one end of the top bar: none in full screen, where they
 * are gone, and none while the interface is turned, when they are not over its bar.
 * It is a view of its own, not padding, so that what is in the middle of the bar stays in the window's middle.
 */
export function WindowButtonsSpace(props: { side: "left" | "right" }) {
  const win = currentWindow();
  const room = () => screenRotation() === 0 ? win.titleBar()[props.side] : 0;
  return <If when={room() > 0}><View testID={`window-buttons-${props.side}`} style={{ width: Math.max(0, room() - 12), flexShrink: 0 }} /></If>;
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

/** Settings that belong together. */
export function Section(props: { title: string; children?: ViewProps["children"] }) {
  return (
    <View class="gap-2 border-b border-border px-4 py-4">
      <Caption>{props.title}</Caption>
      {props.children}
    </View>
  );
}
