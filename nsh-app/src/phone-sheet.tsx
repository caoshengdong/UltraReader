import { safeArea, Text, View } from "nsh";
import type { JSX } from "nsh";
import { t } from "./i18n";
import { Glyph } from "./icons";
import { panel } from "./phone";

/** What comes up from the bottom of the screen. */
export function Sheet(props: { title: string; testID?: string; toTheEdge?: boolean; onClose?: () => void; children: JSX.Element }) {
  const close = () => props.onClose ? props.onClose() : panel.set("");
  return (
    <View testID={props.testID} class="absolute inset-0 justify-end">
      <View class="absolute inset-0 bg-black/30" accessibilityLabel={t("完成")} onPress={close} />
      <View class="rounded-t-3xl bg-background" style={{ paddingLeft: safeArea().left, paddingRight: safeArea().right, paddingBottom: props.toTheEdge ? 0 : safeArea().bottom + 8, maxHeight: "86%" }}>
        <View class="flex-row items-center justify-between px-5 pb-2 pt-5">
          <Text class="text-lg font-semibold text-foreground">{props.title}</Text>
          <View role="button" accessibilityLabel={t("完成")} hitSlop={12} class="active:opacity-50" onPress={close}><Glyph name="close" size={20} /></View>
        </View>
        {props.children}
      </View>
    </View>
  );
}

export function Choice(props: { label: string; selected: boolean; onPress: () => void; children?: JSX.Element }) {
  return (
    <View
      role="button" accessibilityLabel={props.label} accessibilityState={{ selected: props.selected }}
      class={`flex-1 items-center justify-center rounded-xl border-2 bg-muted active:opacity-60 ${props.selected ? "border-primary" : "border-transparent"}`}
      style={{ height: 48 }} onPress={props.onPress}
    >
      {props.children ?? <Text class="text-base text-foreground">{props.label}</Text>}
    </View>
  );
}
