import { t, tn } from "./i18n";
import { batch, signal, Text, View } from "nsh";
import { Button, Caption, Dialog, Input, Select, Switch, Tab, Tabs, toast } from "nsh-omarchy";
import { Pdf } from "ultra-reader-native";
import { filledIn } from "./forms";
import { marksForPdf } from "./notebook";
import { notes } from "./notes";
import { currentPage, currentSpread, documentKind, documentPath, documentTitle, errorText, pages, showsText, textOrigins } from "./store";

type Pages = "all" | "shown" | "some";
type Sides = "one" | "long" | "short";

export const printOpen = signal(false);
const printers = signal<{ name: string; default: boolean }[]>([]);
const printer = signal("");
const which = signal<Pages>("all");
const range = signal("");
const copies = signal(1);
const sides = signal<Sides>("one");
const gray = signal(false);
const withNotes = signal(true);
const problem = signal("");
const busy = signal(false);

/** Only a PDF is printed: that of a text set anew, too. */
export const printable = () => pages().length > 0 && (documentKind() === "pdf" || showsText());
const hasMarks = () => !showsText() && notes().highlights.length > 0;

/** The pages that are shown, as a printer is told them. */
function shownPages() {
  if (showsText())
    return `${(textOrigins()[currentPage() - 1] ?? 0) + 1}`;
  const shown = currentSpread().map((page) => page + 1);
  return shown.length > 1 ? `${shown[0]}-${shown.at(-1)}` : `${shown[0] ?? 1}`;
}

export async function openPrint() {
  if (!printable()) {
    if (pages().length > 0)
      toast({ id: "print", title: t("只能打印 PDF"), timeout: 2500 });
    return;
  }
  batch(() => {
    problem.set("");
    which.set("all");
    printOpen.set(true);
  });
  try {
    const found = JSON.parse(await Pdf.printers()) as { name: string; default: boolean }[];
    batch(() => {
      printers.set(found);
      if (!found.some(({ name }) => name === printer()))
        printer.set((found.find((item) => item.default) ?? found[0])?.name ?? "");
      if (found.length === 0)
        problem.set(t("这台电脑上没有可用的打印机"));
    });
  } catch (error) {
    problem.set(tn(errorText(error)));
  }
}

async function start() {
  if (busy())
    return;
  if (which() === "some" && range().trim() === "") {
    problem.set(t("请写上要打印的页码，例如 1-3,8"));
    return;
  }
  busy.set(true);
  problem.set("");
  const wanted = {
    printer: printer(), copies: copies(), sides: sides(), gray: gray(),
    pages: which() === "all" ? "" : which() === "shown" ? shownPages() : range().replace(/[，、]/g, ",").replace(/[–—－]/g, "-"),
  };
  try {
    await Pdf.print(documentPath(), documentTitle(), JSON.stringify(wanted), withNotes() && hasMarks() ? marksForPdf() : filledIn() ? "[]" : "");
    printOpen.set(false);
    toast({ id: "print", title: t("已交给打印机"), description: printer().replace(/_/g, " "), kind: "success", timeout: 3000 });
  } catch (error) {
    problem.set(tn(errorText(error)));
  } finally {
    busy.set(false);
  }
}

export function PrintDialog() {
  return (
    <Dialog
      title={t("打印")} description={documentTitle()} open={printOpen()} onOpenChange={({ open }) => printOpen.set(open)}
      footer={[
        <Button label={t("取消")} variant="ghost" onPress={() => printOpen.set(false)} />,
        <Button label={t("打印")} accessibilityLabel={t("开始打印")} variant="primary" disabled={busy() || printer() === ""} onPress={() => void start()} />,
      ]}
    >
      <View class="gap-4" testID="print">
        <If when={printers().length > 0}>
          <Select
            accessibilityLabel={t("打印机")} value={printer()} onChange={({ value }) => printer.set(value)}
            items={printers().map(({ name }) => ({ value: name, label: name.replace(/_/g, " ") }))}
          />
        </If>
        <View class="gap-2">
          <Caption>{t("页码")}</Caption>
          <View class="flex-row items-center gap-2">
            <Tabs variant="segmented" accessibilityLabel={t("页码")} value={which()} onChange={({ value }) => which.set(value as Pages)}>
              <Tab value="all" label={t("全部")} />
              <Tab value="shown" label={t("当前页")} />
              <Tab value="some" label={t("指定")} />
            </Tabs>
            <If when={which() === "some"}>
              <View style={{ width: 130 }}>
                <Input size="small" placeholder="1-3,8" accessibilityLabel={t("要打印的页码")} value={range()} onChange={({ value }) => range.set(value)} onSubmit={() => void start()} />
              </View>
            </If>
          </View>
        </View>
        <View class="gap-2">
          <Caption>{t("单双面")}</Caption>
          <View class="flex-row">
            <Tabs variant="segmented" accessibilityLabel={t("单双面")} value={sides()} onChange={({ value }) => sides.set(value as Sides)}>
              <Tab value="one" label={t("单面")} />
              <Tab value="long" label={t("双面，长边翻页")} />
              <Tab value="short" label={t("双面，短边翻页")} />
            </Tabs>
          </View>
        </View>
        <View class="flex-row items-center justify-between">
          <Text class="text-sm text-foreground">{t("份数 {0}", copies())}</Text>
          <View class="flex-row gap-2">
            <Button label="−" size="small" accessibilityLabel={t("少一份")} disabled={copies() <= 1} onPress={() => copies.update((count) => count - 1)} />
            <Button label="+" size="small" accessibilityLabel={t("多一份")} disabled={copies() >= 99} onPress={() => copies.update((count) => count + 1)} />
          </View>
        </View>
        <Switch label={t("黑白打印")} checked={gray()} onChange={({ checked }) => gray.set(checked)} />
        <If when={hasMarks()}>
          <Switch label={t("连同高亮和批注")} checked={withNotes()} onChange={({ checked }) => withNotes.set(checked)} />
        </If>
        <If when={problem() !== ""}><Text testID="print-problem" class="text-xs text-destructive">{problem()}</Text></If>
      </View>
    </Dialog>
  );
}
