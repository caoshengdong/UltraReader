import { t, tn } from "./i18n";
import { batch, Clipboard, signal, Text, View } from "nsh";
import { drawing } from "./draw";
import { toast } from "nsh-omarchy";
import { Pdf } from "ultra-reader-native";
import { afterLeaving, rotation, documentTitle, errorText, pages, selection } from "./store";
import type { PageRect } from "./types";

/** Pixels for each point of the page: enough to be read on a sharp screen and in print. */
const SCALE = 3;
/** Smaller than this, in the share of the page, is a slip of the hand. */
const SMALLEST = 0.008;

/** The pointer draws a frame around a part of a page instead of selecting text. */
export const capturing = signal(false);
/** The frame while it is drawn: a page from 0, and the part of it. */
export const captureFrame = signal<{ page: number; rect: PageRect } | null>(null);

export function toggleCapture() {
  if (pages().length === 0)
    return;
  batch(() => {
    capturing.update((on) => !on);
    captureFrame.set(null);
    drawing.set("off");
    selection.set(null);
  });
}

afterLeaving.push(() => {
  batch(() => {
    capturing.set(false);
    captureFrame.set(null);
  });
});

export function frameBetween(from: { x: number; y: number }, to: { x: number; y: number }): PageRect {
  return { x: Math.min(from.x, to.x), y: Math.min(from.y, to.y), width: Math.abs(from.x - to.x), height: Math.abs(from.y - to.y) };
}

async function save(uri: string, page: number) {
  try {
    const name = documentTitle().replace(/[\\/:*?"<>|\n]+/g, " ").trim().slice(0, 80);
    const path = await Pdf.pickTarget(t("把图片存为"), `${name} ${page + 1}.png`, "PNG", "png");
    if (path === "")
      return;
    await Pdf.writePicture(path, uri);
    toast({ id: "captured", title: t("图片已保存"), description: path, kind: "success", timeout: 2500 });
  } catch (error) {
    toast({ id: "captured", title: t("无法保存图片"), description: tn(errorText(error)), kind: "error" });
  }
}

/** Takes what is in the frame as a picture onto the clipboard. */
export async function finishCapture() {
  const frame = captureFrame();
  if (!frame || frame.rect.width < SMALLEST || frame.rect.height < SMALLEST) {
    captureFrame.set(null);
    return;
  }
  batch(() => {
    capturing.set(false);
    captureFrame.set(null);
  });
  try {
    const { x, y, width, height } = frame.rect;
    const uri = await Pdf.capture(frame.page, x, y, width, height, SCALE, rotation());
    await Clipboard.writeImage(uri);
    toast({
      id: "captured", title: t("图片已复制"), kind: "success", timeout: 6000,
      action: { label: t("存为文件…"), onAction: () => void save(uri, frame.page) },
    });
  } catch (error) {
    toast({ id: "captured", title: t("无法截取"), description: tn(errorText(error)), kind: "error" });
  }
}

/** Says what to do while a part of a page is to be framed. */
export function CapturePrompt() {
  return (
    <View testID="capture-prompt" class="absolute items-center" style={{ left: 0, right: 0, bottom: 24, pointerEvents: "none" }}>
      <View class="rounded-xl border border-border bg-popover px-3 py-2 shadow-md">
        <Text class="text-xs text-foreground">{t("在页面上拖出一块区域，松开后复制成图片。按 Esc 取消。")}</Text>
      </View>
    </View>
  );
}
