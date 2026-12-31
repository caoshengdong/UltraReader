import { t } from "./i18n";
import { signal, Text, View } from "nsh";
import { Button, Caption, Combobox } from "nsh-omarchy";
import { Pdf } from "ultra-reader-native";
import { Section } from "./chrome";
import { Choices, Toggle } from "./parts";
import {
  isChinese, bookTypeset, canHyphenate, FONT_SIZES, INDENTS, LETTER_SPACINGS, LINE_HEIGHTS, MARGINS, PARAGRAPH_GAPS, setOwnTypeset, setTypeset, typeset, TYPESET_DEFAULT, typesetting, WEIGHTS,
} from "./store";
import type { TypesetSettings } from "./types";

interface InstalledFont { name: string; native: string; east: boolean }

/** The fonts of this computer. They are asked for once, when the settings are first opened. */
const fonts = signal<InstalledFont[]>([]);
let asked = false;

async function findFonts() {
  if (asked)
    return;
  asked = true;
  try {
    fonts.set(JSON.parse(await Pdf.fonts()) as InstalledFont[]);
  } catch {
    asked = false;
  }
}

/** Those with Chinese, Japanese or Korean letters first: they set both writings. */
const fontItems = () => [
  { value: "", label: t("跟随上面的选择") },
  ...[...fonts()].sort((a, b) => Number(b.east) - Number(a.east)).map((font) => ({
    value: font.name, label: font.native !== "" ? `${font.native} · ${font.name}` : font.name,
    group: font.east ? t("中日韩字体") : t("西文字体"),
  })),
  // A font that was chosen on another computer, or taken off this one.
  ...(typeset().font !== "" && fonts().length > 0 && !fonts().some(({ name }) => name === typeset().font)
    ? [{ value: typeset().font, label: t("{0}（未安装）", typeset().font) }] : []),
];

type Choice = "lineHeight" | "margin" | "paragraphGap" | "indent" | "letterSpacing" | "weight";

/** A setting with a few steps, named above them. */
function Steps(props: { title: string; name: Choice; steps: (number | null)[]; labels: string[] }) {
  return (
    <View class="gap-1">
      <Caption>{props.title}</Caption>
      <Choices
        label={props.title} value={`${props.steps.indexOf(typeset()[props.name])}`} items={props.labels.map((label, index) => ({ value: `${index}`, label }))}
        onChange={(value) => void setTypeset({ [props.name]: props.steps[Number(value)] } as Partial<TypesetSettings>)}
      />
    </View>
  );
}

const usual = () => (Object.keys(TYPESET_DEFAULT) as (keyof TypesetSettings)[]).every((name) => typeset()[name] === TYPESET_DEFAULT[name]);

/** How the open book is set: its pages are made anew whenever one of these changes. */
export function TypesetSection() {
  void findFonts();
  const more = signal(false);
  const size = () => typeset().fontSize;
  const step = (by: number) => {
    const next = FONT_SIZES[FONT_SIZES.indexOf(size()) + by];
    if (next !== undefined)
      void setTypeset({ fontSize: next });
  };
  return (
    <Section title={t("排版")}>
      <View class="flex-row items-center justify-between">
        <Text class="text-sm text-foreground">{t("字号 {0}", size())}</Text>
        <View class="flex-row gap-2">
          <Button label="A−" accessibilityLabel={t("减小字号")} size="small" disabled={size() === FONT_SIZES[0]} onPress={() => step(-1)} />
          <Button label="A+" accessibilityLabel={t("增大字号")} size="small" disabled={size() === FONT_SIZES.at(-1)} onPress={() => step(1)} />
        </View>
      </View>
        <Choices
          label={t("字体")} value={typeset().family} onChange={(value) => void setTypeset({ family: value === "sans" ? "sans" : "serif" })}
          items={[
            { value: "serif", label: t("衬线字体") },
            { value: "sans", label: t("无衬线字体") },
          ]}
        />
      <Combobox
        items={fontItems()} value={typeset().font === "" ? [] : [typeset().font]} placeholder={t("选择已安装的字体…")}
        accessibilityLabel={t("已安装的字体")} onChange={({ value }) => void setTypeset({ font: value[0] ?? "" })}
      />
      <Steps title={t("字重")} name="weight" steps={WEIGHTS} labels={[t("标准"), t("稍粗"), t("粗体"), t("特粗")]} />
      <Steps title={t("行距")} name="lineHeight" steps={LINE_HEIGHTS} labels={[t("紧凑"), t("适中"), t("宽松")]} />
      <Steps title={t("页边距")} name="margin" steps={MARGINS} labels={[t("窄"), t("中"), t("宽")]} />
      <If when={more()} else={<Button style={{ marginLeft: -8 }} label={t("更多排版选项")} variant="ghost" size="small" onPress={() => more.set(true)} />}>
        <Steps title={t("段落间距")} name="paragraphGap" steps={PARAGRAPH_GAPS} labels={[t("自动"), t("无"), t("半行"), t("一行")]} />
        <Steps title={t("首行缩进")} name="indent" steps={INDENTS} labels={[t("自动"), t("无"), t("一字"), t("两字")]} />
        <Steps title={t("字间距")} name="letterSpacing" steps={LETTER_SPACINGS} labels={[t("标准"), t("稍宽"), t("宽"), t("特宽")]} />
      </If>
      <If when={isChinese()}>
        <View class="gap-1">
          <Caption>{t("简体和繁体")}</Caption>
          <Choices
            label={t("简体和繁体")} value={typeset().characters ?? "own"} onChange={(value) => void setTypeset({ characters: value === "own" ? null : value })}
            items={[{ value: "own", label: t("按原书") }, { value: "simplified", label: t("简体") }, { value: "traditional", label: t("繁体") }]}
          />
        </View>
      </If>
      <Toggle label={t("两端对齐")} checked={typeset().justify} onChange={({ checked }) => void setTypeset({ justify: checked })} />
      <Toggle label={t("长单词在行尾断开")} checked={typeset().hyphenate} onChange={({ checked }) => void setTypeset({ hyphenate: checked })} />
      <If when={typeset().hyphenate && !canHyphenate()}>
        <Caption>{t("系统里没有这本书语言的断词规则。Linux 上可以安装对应的软件包，例如 hyphen-en。")}</Caption>
      </If>
      <If when={!usual()}>
        <Button label={t("恢复默认排版")} variant="ghost" size="small" onPress={() => void setTypeset(TYPESET_DEFAULT)} />
      </If>
      <Toggle label={t("只用于这份文档")} checked={bookTypeset() !== null} onChange={({ checked }) => void setOwnTypeset(checked)} />
      <Caption>{typesetting() ? t("正在重新排版…") : bookTypeset()
        ? t("只对这份文档生效；书签和高亮会跟着文字移动。") : t("对所有电子书生效；书签和高亮会跟着文字移动。")}</Caption>
    </Section>
  );
}
