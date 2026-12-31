import { t, tr } from "./i18n";
import { effect, signal, Text, View } from "nsh";
import type { ViewProps } from "nsh";
import { Button, Caption } from "nsh-omarchy";
import { PagePapers } from "./papers";
import { Choices, Toggle } from "./parts";
import {
  calmBars, changeZoom, documentKind, FONT_SIZES, pageColors, pageLayout, pages, setPageColors, setPageLayout, setTypeset, setViewMode, typeset, TYPESET_DEFAULT,
  viewMode, zoom,
} from "./store";
import { PAPER, PAPER_INK } from "./types";
import type { PageColors, TypesetSettings } from "./types";

/** The card with what is changed most while reading: the size of the letters, and how the pages look. */
export const appearanceOpen = signal(false);

/** A look of a book: its paper and its letters together. */
interface Look { id: string; name: string; colors: Exclude<PageColors, "own">; set: Pick<TypesetSettings, "family" | "weight" | "lineHeight" | "margin"> }

const LOOKS: Look[] = [
  { id: "plain", name: tr("原版"), colors: "original", set: { family: "serif", weight: 0, lineHeight: 1.55, margin: 42 } },
  { id: "still", name: tr("静夜"), colors: "dark", set: { family: "serif", weight: 0, lineHeight: 1.55, margin: 42 } },
  { id: "paper", name: tr("书页"), colors: "sepia", set: { family: "serif", weight: 0, lineHeight: 1.55, margin: 42 } },
  { id: "strong", name: tr("醒目"), colors: "original", set: { family: "sans", weight: 0.024, lineHeight: 1.55, margin: 42 } },
  { id: "gentle", name: tr("舒缓"), colors: "green", set: { family: "serif", weight: 0, lineHeight: 1.8, margin: 42 } },
  { id: "focus", name: tr("专注"), colors: "gray", set: { family: "sans", weight: 0, lineHeight: 1.8, margin: 60 } },
];

const isLook = (look: Look) => pageColors() === look.colors && typeset().font === ""
  && (Object.keys(look.set) as (keyof Look["set"])[]).every((name) => typeset()[name] === look.set[name]);

function LookTile(props: { look: Look }) {
  const { look } = props;
  const chosen = () => isLook(look);
  return (
    <View
      role="button" accessibilityLabel={t("外观：{0}", t(look.name))} accessibilityState={{ selected: chosen() }} class="flex-1 items-center justify-center gap-1 rounded-xl"
      style={{ height: 72, minWidth: 90, backgroundColor: PAPER[look.colors], borderWidth: 2, borderColor: chosen() ? "#2f6fec" : "rgba(128,128,128,0.22)" }}
      onPress={() => {
        setPageColors(look.colors);
        void setTypeset({ ...look.set, font: "" });
      }}
    >
      <Text class={look.set.family === "serif" ? "font-serif" : ""} style={{ color: PAPER_INK[look.colors], fontSize: 22, lineHeight: 28, fontWeight: look.set.weight > 0 ? "700" : "400" }}>{t("文")}</Text>
      <Text style={{ color: PAPER_INK[look.colors], fontSize: 11, opacity: 0.8 }}>{t(look.name)}</Text>
    </View>
  );
}

/** Two halves of one button: less and more. */
function LessMore(props: { less: string; more: string; small: ViewProps["children"]; large: ViewProps["children"]; canLess: () => boolean; canMore: () => boolean; onLess: () => void; onMore: () => void }) {
  const half = "flex-1 items-center justify-center hover:bg-foreground/5 active:bg-foreground/10";
  return (
    <View class="flex-row overflow-hidden rounded-xl bg-foreground/5" style={{ height: 40 }}>
      <View role="button" accessibilityLabel={props.less} class={half} style={{ opacity: props.canLess() ? 1 : 0.35 }} onPress={() => props.canLess() && props.onLess()}>{props.small}</View>
      <View class="self-center bg-foreground/10" style={{ width: 1, height: 20 }} />
      <View role="button" accessibilityLabel={props.more} class={half} style={{ opacity: props.canMore() ? 1 : 0.35 }} onPress={() => props.canMore() && props.onMore()}>{props.large}</View>
    </View>
  );
}

const letter = (size: number) => <Text class="font-medium text-foreground" style={{ fontSize: size, lineHeight: size + 8 }}>A</Text>;

export function AppearanceCard(props: { onMore: () => void }) {
  const isBook = () => documentKind() === "book";
  const step = (by: number) => {
    const next = FONT_SIZES[FONT_SIZES.indexOf(typeset().fontSize) + by];
    if (next !== undefined)
      void setTypeset({ fontSize: next });
  };
  // It belongs to the document it was opened on.
  effect(() => {
    if (pages().length === 0)
      queueMicrotask(() => appearanceOpen.set(false));
  });
  return (
    <>
      <View class="absolute" focusable={false} style={{ left: 0, top: 0, right: 0, bottom: 0, zIndex: 30 }} onPressDown={() => appearanceOpen.set(false)} />
      <View
        testID="appearance" class="absolute gap-4 rounded-2xl border border-border bg-popover p-4 shadow-xl"
        style={{ top: 6, right: 12, width: 336, zIndex: 31 }}
      >
        <If when={isBook()} else={
          <LessMore
            less={t("缩小")} more={t("放大")} canLess={() => zoom() > 0.5} canMore={() => zoom() < 4} onLess={() => changeZoom(-0.25)} onMore={() => changeZoom(0.25)}
            small={<Text class="text-lg text-foreground">−</Text>} large={<Text class="text-lg text-foreground">＋</Text>}
          />
        }>
          <LessMore
            less={t("减小字号")} more={t("增大字号")} canLess={() => typeset().fontSize !== FONT_SIZES[0]} canMore={() => typeset().fontSize !== FONT_SIZES.at(-1)}
            onLess={() => step(-1)} onMore={() => step(1)} small={letter(14)} large={letter(22)}
          />
        </If>
        <If when={isBook()} else={<PagePapers />}>
          <View class="gap-2">
            {[LOOKS.slice(0, 3), LOOKS.slice(3)].map((row) => <View class="flex-row gap-2">{row.map((look) => <LookTile look={look} />)}</View>)}
          </View>
        </If>
        <View class="flex-row flex-wrap items-center justify-between gap-2">
          <Choices
            label={t("页面排列")} value={pageLayout()} onChange={(value) => setPageLayout(value)}
            items={[{ value: "single", label: t("单页") }, { value: "double", label: t("双页") }, ...(isBook() ? [] : [{ value: "cover" as const, label: t("双页 + 封面") }])]}
          />
          <Choices
            label={t("翻页方式")} value={viewMode()} onChange={(value) => setViewMode(value)}
            items={[{ value: "single", label: t("逐页翻阅") }, { value: "continuous", label: t("连续滚动") }]}
          />
        </View>
        <Toggle label={t("看书时收起工具栏")} checked={calmBars()} onChange={({ checked }) => calmBars.set(checked)} />
        <Button class="self-stretch" label={t("更多阅读设置…")} onPress={() => {
          appearanceOpen.set(false);
          props.onMore();
        }} />
        <If when={isBook() && typeset().fontSize !== TYPESET_DEFAULT.fontSize}><Caption>{t("字号 {0}", typeset().fontSize)}</Caption></If>
      </View>
    </>
  );
}
