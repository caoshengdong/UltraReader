import { t } from "./i18n";
import { Image, keymap, signal, View } from "nsh";
import { Caption, IconButton, toast } from "nsh-omarchy";
import { Pdf } from "ultra-reader-native";
import { interfaceWidth } from "./parts";
import { errorText, readerSize } from "./store";

interface Shown { uri: string; width: number; height: number }

export const shownPicture = signal<Shown | null>(null);
/** Times the size at which it fits. */
const enlarged = signal(1);
const offset = signal({ x: 0, y: 0 });
const LARGEST = 8;

/** Opens the picture at a point of a page of a book. Returns whether there is one. */
export async function openPicture(page: number, point: { x: number; y: number }) {
  try {
    const picture = JSON.parse(await Pdf.picture(page, point.x, point.y)) as Shown | null;
    if (!picture)
      return false;
    enlarged.set(1);
    offset.set({ x: 0, y: 0 });
    shownPicture.set(picture);
    return true;
  } catch (error) {
    toast({ id: "picture", title: t("无法显示图片"), description: errorText(error), kind: "error" });
    return false;
  }
}

export const closePicture = () => shownPicture.set(null);

function enlarge(factor: number) {
  const before = enlarged();
  const now = Math.max(1, Math.min(LARGEST, before * factor));
  enlarged.set(now);
  // What is in the middle stays there; a picture that fits lies in the middle.
  offset.set(now === 1 ? { x: 0, y: 0 } : { x: offset().x * now / before, y: offset().y * now / before });
}

/** A picture of a book by itself, over everything: the wheel enlarges it, and it is dragged about. */
export function PictureView() {
  keymap.bind("plus", () => enlarge(1.25));
  keymap.bind("minus", () => enlarge(0.8));
  keymap.bind("0", () => enlarge(0));
  const area = signal({ width: Math.max(1, interfaceWidth()), height: Math.max(1, readerSize().height) });
  const size = () => {
    const picture = shownPicture() ?? { width: 1, height: 1 };
    const fits = Math.min((area().width - 48) / picture.width, (area().height - 96) / picture.height);
    return { width: picture.width * fits * enlarged(), height: picture.height * fits * enlarged() };
  };
  let last: { x: number; y: number } | null = null;
  let moved = false;
  return (
    <View
      testID="picture" class="absolute overflow-hidden" role="dialog" accessibilityLabel={t("图片")}
      style={{ left: 0, top: 0, right: 0, bottom: 0, backgroundColor: "rgba(12, 12, 14, 0.94)", cursor: enlarged() > 1 ? "grab" : "default" }}
      onLayout={({ bounds }) => queueMicrotask(() => area.set({ width: bounds.size.width, height: bounds.size.height }))}
      onWheel={({ delta }) => enlarge(delta.y < 0 ? 1.12 : 1 / 1.12)}
      onPinch={({ delta }) => enlarge(1 + delta)}
      onTouchStart={(event) => {
        last = { x: event.locationX, y: event.locationY };
        moved = false;
      }}
      onTouchMove={(event) => {
        if (!last)
          return;
        const at = { x: event.locationX, y: event.locationY };
        moved ||= Math.hypot(at.x - last.x, at.y - last.y) > 3;
        if (moved && enlarged() > 1) {
          offset.set({ x: offset().x + at.x - last.x, y: offset().y + at.y - last.y });
          last = at;
        }
      }}
      onTouchEnd={() => { last = null; }}
      onPress={() => {
        if (!moved)
          closePicture();
      }}
    >
      <Image
        src={shownPicture()?.uri}
        style={{
          position: "absolute", width: size().width, height: size().height,
          left: (area().width - size().width) / 2 + offset().x, top: (area().height - size().height) / 2 + offset().y,
        }}
      />
      <View class="absolute flex-row items-center gap-1 rounded-xl border border-border bg-popover p-1" style={{ right: 16, top: 16 }}>
        <IconButton class="self-center" icon="minus" label={t("缩小图片")} onPress={() => enlarge(0.8)} />
        <Caption>{`${Math.round(enlarged() * 100)}%`}</Caption>
        <IconButton class="self-center" icon="plus" label={t("放大图片")} onPress={() => enlarge(1.25)} />
        <IconButton class="self-center" icon="x" label={t("关闭图片")} onPress={closePicture} />
      </View>
    </View>
  );
}
