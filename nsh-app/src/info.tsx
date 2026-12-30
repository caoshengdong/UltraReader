import { t, tn, tr } from "./i18n";
import { signal, Text, View } from "nsh";
import { Button, Dialog, toast } from "nsh-omarchy";
import { Pdf } from "ultra-reader-native";
import { currentPage, documentKind, documentPath, documentTitle, errorText, pages, tidyLabel, sourceEditor } from "./store";

export const infoOpen = signal(false);
const told = signal<[name: string, text: string][]>([]);
const size = signal(0);

const NAMES: Record<string, string> = {
  Author: tr("作者"), Subject: tr("主题"), Keywords: tr("关键词"), Language: tr("语言"), Creator: tr("制作程序"), Producer: tr("PDF 生成程序"),
  CreationDate: tr("创建时间"), ModDate: tr("修改时间"), Version: tr("PDF 版本"),
};

/** `D:20240102030405+08'00'`, as PDFs write a time, in the order of year, month and day. */
export function pdfDate(text: string) {
  const parts = /^(?:D:)?(\d{4})(\d\d)?(\d\d)?(\d\d)?(\d\d)?/.exec(text);
  if (!parts)
    return text;
  const [, year, month, day, hour, minute] = parts;
  return [[year, month, day].filter(Boolean).join("-"), hour && minute ? `${hour}:${minute}` : ""].filter(Boolean).join(" ");
}

export function formatBytes(bytes: number) {
  return bytes < 1024 * 1024 ? `${Math.max(1, Math.round(bytes / 1024))} KB` : `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

const PAPERS: [name: string, width: number, height: number][] = [
  ["A3", 297, 420], ["A4", 210, 297], ["A5", 148, 210], ["B5", 176, 250], ["Letter", 216, 279], ["Legal", 216, 356],
];

/** The size of a page in millimetres, with the name of the paper that has it. */
export function paperSize(width: number, height: number) {
  const [wide, high] = [width, height].map((points) => Math.round(points / 72 * 25.4));
  const [short, long] = wide < high ? [wide, high] : [high, wide];
  const paper = PAPERS.find(([, a, b]) => Math.abs(a - short) <= 1 && Math.abs(b - long) <= 1);
  return `${wide} × ${high} mm${paper ? ` (${paper[0]})` : ""}`;
}

export async function openInfo() {
  told.set([]);
  size.set(0);
  infoOpen.set(true);
  try {
    told.set(JSON.parse(await Pdf.about()) as [string, string][]);
    size.set((JSON.parse(await Pdf.stamp(documentPath())) as [number, number])[1]);
  } catch {
    // What is known without the file is shown.
  }
}

/** Shows the document's file in its folder, or opens it with the program the system has for it. */
export function openOutside(show: boolean) {
  Pdf.openOutside(documentPath(), show).catch((error: unknown) => {
    toast({ id: "outside", title: t("无法打开"), description: tn(errorText(error)), kind: "error" });
  });
}

/** Opens the LaTeX source of a place of a page in the reader's editor. */
export async function openSource(place: { page: number; x: number; y: number }) {
  try {
    const at = await Pdf.editSource(documentPath(), place.page, place.x, place.y, sourceEditor());
    toast({ id: "source", title: t("已在编辑器中打开"), description: at, timeout: 2500 });
  } catch (error) {
    toast({ id: "source", title: t("无法打开源文件"), description: tn(errorText(error)), kind: "error" });
  }
}

/** What the open document says of itself. */
export function InfoDialog() {
  const rows = (): [name: string, text: string][] => {
    const page = pages()[currentPage() - 1];
    return [
      [t("标题"), documentTitle()],
      ...told().filter(([name]) => NAMES[name]).map(([name, text]): [string, string] => [t(NAMES[name]), name.endsWith("Date") ? pdfDate(text) : text]),
      [t("页数"), `${pages().length}`],
      ...(page && documentKind() === "pdf" ? [[t("本页大小"), paperSize(page.width, page.height)] as [string, string]] : []),
      ...(tidyLabel(currentPage()) === "" ? [] : [[t("本页页码"), tidyLabel(currentPage())] as [string, string]]),
      ...(size() > 0 ? [[t("文件大小"), formatBytes(size())] as [string, string]] : []),
      [t("位置"), documentPath()],
    ];
  };
  return (
    <Dialog
      title={t("文档信息")} open={infoOpen()} onOpenChange={({ open }) => infoOpen.set(open)}
      footer={[
        <Button label={t("用其他程序打开")} variant="ghost" onPress={() => openOutside(false)} />,
        <Button label={t("在文件夹中显示")} variant="ghost" onPress={() => openOutside(true)} />,
        <Button label={t("知道了")} variant="primary" onPress={() => infoOpen.set(false)} />,
      ]}
    >
      <View testID="document-info" class="gap-2">
        {rows().map(([name, text]) => (
          <View class="flex-row gap-4">
            <Text class="text-sm text-muted-foreground" style={{ width: 110 }}>{name}</Text>
            <Text class="flex-1 text-sm text-foreground" style={{ numberOfLines: 4 }}>{text}</Text>
          </View>
        ))}
      </View>
    </Dialog>
  );
}
