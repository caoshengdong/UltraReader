import { t, tr } from "./i18n";
import { signal, Text, View } from "nsh";
import { Caption, Input } from "nsh-omarchy";
import { ownColors, pageColors, setOwnColors, setPageColors } from "./store";
import { PAPER } from "./types";
import type { OwnColors, PageColors } from "./types";

const PAPERS: { colors: Exclude<PageColors, "own">; name: string; ink: string }[] = [
  { colors: "original", name: tr("原色"), ink: "#18181a" },
  { colors: "sepia", name: tr("纸色"), ink: "#43362a" },
  { colors: "green", name: tr("淡绿"), ink: "#26362a" },
  { colors: "gray", name: tr("浅灰"), ink: "#2a2c32" },
  { colors: "dark", name: tr("夜间"), ink: "#d6d8dc" },
  { colors: "black", name: tr("纯黑"), ink: "#bcbdc2" },
];

function Paper(props: { colors: PageColors; name: string; paper: string; ink: string }) {
  const chosen = () => pageColors() === props.colors;
  return (
    <View
      role="button" accessibilityLabel={t("页面颜色：{0}", props.name)} accessibilityState={{ selected: chosen() }} class="items-center gap-1"
      style={{ width: 66 }} onPress={() => setPageColors(props.colors)}
    >
      <View
        class={`items-center justify-center border ${chosen() ? "border-primary" : "border-border hover:border-muted-foreground"}`}
        style={{ width: 44, height: 44, borderWidth: chosen() ? 2 : 1, backgroundColor: props.paper }}
      >
        <Text class="text-base font-semibold" style={{ color: props.ink }}>{t("文")}</Text>
      </View>
      <Text class={`text-xs ${chosen() ? "text-foreground" : "text-muted-foreground"}`} style={{ numberOfLines: 2, textAlign: "center" }}>{props.name}</Text>
    </View>
  );
}

/** `f6ecd9` and `#F6E` as `#rrggbb`, or an empty text for what is no color. */
export function readColor(text: string) {
  const digits = text.trim().replace(/^#/, "").toLowerCase();
  if (/^[0-9a-f]{3}$/.test(digits))
    return `#${[...digits].map((digit) => digit + digit).join("")}`;
  return /^[0-9a-f]{6}$/.test(digits) ? `#${digits}` : "";
}

/** How well a text can be told from its paper, 1 to 21, as the web's rules count it. */
export function contrast({ paper, ink }: OwnColors) {
  const light = (color: string) => {
    const [red, green, blue] = [1, 3, 5].map((at) => parseInt(color.slice(at, at + 2), 16) / 255)
      .map((value) => value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4);
    return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
  };
  const [a, b] = [light(paper), light(ink)];
  return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
}

function ColorField(props: { part: keyof OwnColors; name: string }) {
  const typed = signal<string | null>(null);
  return (
    <View class="flex-1 gap-1">
      <Caption>{props.name}</Caption>
      <Input
        size="small" accessibilityLabel={t("自选颜色：{0}", props.name)} value={typed() ?? ownColors()[props.part]}
        onChange={({ value }) => {
          typed.set(value);
          const color = readColor(value);
          if (color !== "")
            void setOwnColors({ ...ownColors(), [props.part]: color });
        }}
        invalid={typed() !== null && readColor(typed() ?? "") === ""} onSubmit={() => typed.set(null)}
      />
    </View>
  );
}

/** The paper the pages are shown on, one of the usual ones or the reader's own. */
export function PagePapers() {
  return (
    <View class="gap-3">
      <View class="flex-row flex-wrap" style={{ columnGap: 8, rowGap: 10 }}>
        {PAPERS.map((item) => <Paper colors={item.colors} name={t(item.name)} paper={PAPER[item.colors]} ink={item.ink} />)}
        <Paper colors="own" name={t("自选")} paper={ownColors().paper} ink={ownColors().ink} />
      </View>
      <If when={pageColors() === "own"}>
        <View class="flex-row gap-3">
          <ColorField part="paper" name={t("纸的颜色")} />
          <ColorField part="ink" name={t("字的颜色")} />
        </View>
        <Caption>{contrast(ownColors()) < 4.5 ? t("两种颜色太接近，字会看不清。") : t("填颜色代码，例如 #f6ecd9。")}</Caption>
      </If>
    </View>
  );
}
