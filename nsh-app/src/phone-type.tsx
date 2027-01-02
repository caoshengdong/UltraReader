import { Text, View } from "nsh";
import { t, tr } from "./i18n";
import { change, FONT_SIZES, LINE_HEIGHTS, settings } from "./phone";
import type { PhoneSettings } from "./phone";
import { Choice } from "./phone-sheet";
import { PAPER, PAPER_INK } from "./types";

const PAPERS: [PhoneSettings["paper"], string, string, string][] = [["auto", PAPER.original, PAPER_INK.original, tr("原色")], ["sepia", PAPER.sepia, PAPER_INK.sepia, tr("纸色")], ["dark", PAPER.dark, PAPER_INK.dark, tr("夜间")]];

/** How books look on a phone. The pages of a PDF have their own letters: there `letters` is false, and only the paper is offered. */
export function TypeControls(props: { letters: boolean }) {
  const step = (by: 1 | -1) => change({ fontSize: FONT_SIZES[Math.max(0, Math.min(FONT_SIZES.length - 1, FONT_SIZES.indexOf(settings().fontSize) + by))] });
  return (
    <View class="gap-4">
      <If when={props.letters}>
        <View class="flex-row items-center gap-3">
          <Choice label={t("减小字号")} selected={false} onPress={() => step(-1)}><Text class="text-foreground" style={{ fontSize: 15 }}>A</Text></Choice>
          <Text accessibilityLabel={t("字号 {0}", settings().fontSize)} class="text-center text-base text-muted-foreground" style={{ width: 32 }}>{`${settings().fontSize}`}</Text>
          <Choice label={t("增大字号")} selected={false} onPress={() => step(1)}><Text class="text-foreground" style={{ fontSize: 24 }}>A</Text></Choice>
        </View>
        <View class="flex-row gap-3">
          <Choice label={t("衬线字体")} selected={settings().family === "serif"} onPress={() => change({ family: "serif" })} />
          <Choice label={t("无衬线字体")} selected={settings().family === "sans"} onPress={() => change({ family: "sans" })} />
        </View>
        <View class="flex-row gap-3">
          {LINE_HEIGHTS.map((height, index) => (
            <Choice label={`${t("行距")} ${height}`} selected={settings().lineHeight === height} onPress={() => change({ lineHeight: height })}>
              <View style={{ gap: 3 + index * 3 }}>
                {[0, 1, 2].map(() => <View class="rounded-full bg-foreground" style={{ width: 24, height: 2 }} />)}
              </View>
            </Choice>
          ))}
        </View>
      </If>
      <View class="flex-row gap-3">
        {PAPERS.map(([name, color, letters, label]) => (
          <View
            role="button" accessibilityLabel={`${t("页面颜色")}: ${t(label)}`} accessibilityState={{ selected: settings().paper === name }}
            class={`flex-1 items-center justify-center rounded-xl border-2 active:opacity-60 ${settings().paper === name ? "border-primary" : "border-foreground/10"}`}
            style={{ height: 56, backgroundColor: color }} onPress={() => change({ paper: name })}
          >
            <Text style={{ fontSize: 20, color: letters }}>Aa</Text>
          </View>
        ))}
      </View>
    </View>
  );
}
