import { t, tr } from "./i18n";
import { batch, Canvas, keymap, signal, Text, View } from "nsh";
import { Button, toast } from "nsh-omarchy";
import { captureFrame, capturing } from "./capture";
import { activeHighlight, toShown } from "./reader";
import { addMark, HIGHLIGHT_NAMES, HIGHLIGHT_PAINT, highlightsOn, notes, updateHighlight, removeHighlight } from "./notes";
import type { Highlight, HighlightColor } from "./notes";
import { afterLeaving, documentKind, ownColors, pageColors, pages, rotation, selection } from "./store";
import type { PageRect } from "./types";

/** What the pointer does on a page instead of selecting text: puts a note there, or draws. */
export const drawing = signal<"off" | "note" | "ink">("off");
const INK_COLORS: readonly HighlightColor[] = ["black", "blue", "pink", "green", "yellow"];
const inkColor = signal<HighlightColor>("blue");
/** In shares of the width of the page. */
const WIDTHS = [{ width: 0.0018, name: tr("细") }, { width: 0.0035, name: tr("中") }, { width: 0.012, name: tr("粗") }];
const inkWidth = signal(WIDTHS[0].width);
/** The line while it is drawn: its places on the page, as x and y in turn. */
const inkNow = signal<{ page: number; line: number[] } | null>(null);
/** Lines drawn soon after one another are one mark: a word, not its letters. */
const PAUSE = 1500;
let latest = { id: "", at: 0 };
/** The marks of the lines drawn since the pen was taken up, a mark once for each. */
const drawnNow = signal<string[]>([]);
/** Closer together than this, two places of a line are one. */
const STEP = 0.0012;

export function toggleDrawing(what: "note" | "ink") {
  if (pages().length === 0)
    return;
  if (documentKind() === "book") {
    toast({ id: "draw", title: t("这里只能标记文字"), description: t("电子书的页面会随字号重排。请选中文字，再高亮并写批注。"), timeout: 3000 });
    return;
  }
  batch(() => {
    drawing.update((now) => now === what ? "off" : what);
    inkNow.set(null);
    capturing.set(false);
    captureFrame.set(null);
    selection.set(null);
    activeHighlight.set("");
  });
  latest = { id: "", at: 0 };
  drawnNow.set([]);
}

afterLeaving.push(() => {
  batch(() => {
    drawing.set("off");
    inkNow.set(null);
  });
});

const rounded = (value: number) => Math.round(value * 10000) / 10000;

export function drawTo(page: number, x: number, y: number) {
  const now = inkNow();
  if (!now || now.page !== page) {
    inkNow.set({ page, line: [rounded(x), rounded(y)] });
    return;
  }
  const [lastX, lastY] = now.line.slice(-2);
  if (Math.hypot(x - lastX, y - lastY) >= STEP)
    inkNow.set({ page, line: [...now.line, rounded(x), rounded(y)] });
}

/** A line with fewer points that nowhere lies further than `most` from it. */
export function thinned(line: number[], most = 0.0004): number[] {
  const count = line.length / 2;
  const keep = new Set([0, count - 1]);
  const parts: [number, number][] = [[0, count - 1]];
  for (let part = parts.pop(); part; part = parts.pop()) {
    const [from, to] = part;
    const [ax, ay, bx, by] = [line[from * 2], line[from * 2 + 1], line[to * 2], line[to * 2 + 1]];
    const length = Math.hypot(bx - ax, by - ay);
    let [far, at] = [most, -1];
    for (let index = from + 1; index < to; ++index) {
      const [x, y] = [line[index * 2] - ax, line[index * 2 + 1] - ay];
      const along = length === 0 ? 0 : Math.max(0, Math.min(1, (x * (bx - ax) + y * (by - ay)) / (length * length)));
      const away = Math.hypot(x - along * (bx - ax), y - along * (by - ay));
      if (away > far)
        [far, at] = [away, index];
    }
    if (at >= 0) {
      keep.add(at);
      parts.push([from, at], [at, to]);
    }
  }
  return [...keep].sort((a, b) => a - b).flatMap((index) => [line[index * 2], line[index * 2 + 1]]);
}

const boundsOf = (lines: number[][]): PageRect => {
  const across = lines.flatMap((line) => line.filter((_, at) => at % 2 === 0));
  const down = lines.flatMap((line) => line.filter((_, at) => at % 2 === 1));
  const [left, top] = [Math.min(...across), Math.min(...down)];
  return { x: left, y: top, width: Math.max(...across) - left, height: Math.max(...down) - top };
};

export function finishLine() {
  const drawn = inkNow();
  inkNow.set(null);
  if (!drawn || drawn.line.length < 2)
    return;
  const now = { page: drawn.page, line: thinned(drawn.line) };
  const before = notes().highlights.find(({ id }) => id === latest.id);
  if (before?.lines && before.page === now.page && before.color === inkColor() && before.width === inkWidth() && Date.now() - latest.at < PAUSE) {
    const lines = [...before.lines, now.line];
    updateHighlight(before.id, { lines, rects: [boundsOf(lines)] });
    latest.at = Date.now();
    drawnNow.update((ids) => [...ids, before.id]);
    return;
  }
  latest = { id: addMark({ page: now.page, rects: [boundsOf([now.line])], color: inkColor(), style: "ink", lines: [now.line], width: inkWidth() }), at: Date.now() };
  drawnNow.update((ids) => [...ids, latest.id]);
}

/** Takes the line back that was drawn last, back to when the pen was taken up. */
function takeBack() {
  // One that was rubbed out since has nothing to take back.
  const ids = drawnNow().filter((id) => notes().highlights.some((item) => item.id === id));
  const last = notes().highlights.find(({ id }) => id === ids.at(-1));
  drawnNow.set(ids.slice(0, -1));
  if (!last?.lines)
    return;
  const lines = last.lines.slice(0, -1);
  if (lines.length === 0)
    removeHighlight(last.id);
  else
    updateHighlight(last.id, { lines, rects: [boundsOf(lines)] });
}

/** Puts a note at a place of the page and opens it for writing. */
export function putNote(page: number, x: number, y: number) {
  const id = addMark({ page, rects: [{ x: rounded(x), y: rounded(y), width: 0, height: 0 }], color: "yellow", style: "note" });
  batch(() => {
    drawing.set("off");
    activeHighlight.set(id);
  });
}

/** How far a place is from the nearest part of a line, where the page is `size` large. */
function distance(line: number[], x: number, y: number, size: { width: number; height: number }) {
  let nearest = Infinity;
  const [px, py] = [x * size.width, y * size.height];
  for (let at = 0; at < line.length; at += 2) {
    const [ax, ay] = [line[at] * size.width, line[at + 1] * size.height];
    const [bx, by] = at + 3 < line.length ? [line[at + 2] * size.width, line[at + 3] * size.height] : [ax, ay];
    const along = Math.hypot(bx - ax, by - ay) ** 2;
    const share = along === 0 ? 0 : Math.max(0, Math.min(1, ((px - ax) * (bx - ax) + (py - ay) * (by - ay)) / along));
    nearest = Math.min(nearest, Math.hypot(px - ax - share * (bx - ax), py - ay - share * (by - ay)));
  }
  return nearest;
}

/** Half the side of a note on the page, in points. */
const NOTE = 10;

/** The note or the drawing under a place of the page as it lies. `size` is that of the page as it lies. */
export function drawnUnder(page: number, point: { x: number; y: number }, size: { width: number; height: number }) {
  return highlightsOn(page).filter((item) => item.style === "note"
    ? Math.hypot((item.rects[0].x - point.x) * size.width, (item.rects[0].y - point.y) * size.height) <= NOTE * 1.4
    : item.style === "ink" && (item.lines ?? []).some((line) => distance(line, point.x, point.y, size) <= Math.max(6, (item.width ?? 0) * size.width))).at(-1);
}

/** The colour of a mark on the page as it is shown: what is black is so on white paper only. */
export function paintOf(color: HighlightColor) {
  if (color !== "black")
    return HIGHLIGHT_PAINT[color].swatch;
  const colors = pageColors();
  return colors === "own" ? ownColors().ink : colors === "dark" || colors === "black" ? "#e5e5ea" : HIGHLIGHT_PAINT.black.swatch;
}

/** The notes and the drawings of a page. */
export function Drawings(props: { index: () => number; size: () => { width: number; height: number } }) {
  const inks = () => highlightsOn(props.index()).filter(({ style }) => style === "ink");
  const now = () => inkNow()?.page === props.index() ? inkNow() : null;
  return (
    <View class="absolute" style={{ left: 0, top: 0, right: 0, bottom: 0, pointerEvents: "none" }}>
      <If when={inks().length > 0 || now() !== null}>
        <Canvas
          testID="ink" class="absolute" style={{ left: 0, top: 0, width: props.size().width, height: props.size().height, pointerEvents: "none" }}
          draw={(cx, size) => {
            const across = rotation() % 180 === 0 ? size.width : size.height;
            const at = (line: number[], index: number) => {
              const { x, y } = toShown({ x: line[index], y: line[index + 1], width: 0, height: 0 }, rotation());
              return [x * size.width, y * size.height] as const;
            };
            const draw = (line: number[], color: HighlightColor, width: number) => {
              const [x, y] = at(line, 0);
              cx.lineWidth = Math.max(1, width * across);
              cx.strokeStyle = paintOf(color);
              // What is drawn broad is a marker: the text stays readable below it.
              cx.globalAlpha = width > 0.008 ? 0.4 : 1;
              cx.beginPath();
              cx.moveTo(x, y);
              if (line.length === 2)
                cx.lineTo(x + 0.1, y);
              for (let index = 2; index < line.length; index += 2) {
                const [toX, toY] = at(line, index);
                if (index + 2 < line.length) {
                  const [nextX, nextY] = at(line, index + 2);
                  cx.quadraticCurveTo(toX, toY, (toX + nextX) / 2, (toY + nextY) / 2);
                } else
                  cx.lineTo(toX, toY);
              }
              cx.stroke();
            };
            cx.lineCap = "round";
            cx.lineJoin = "round";
            for (const item of inks())
              (item.lines ?? []).forEach((line) => draw(line, item.color, item.width ?? WIDTHS[0].width));
            const line = now()?.line;
            if (line)
              draw(line, inkColor(), inkWidth());
          }}
        />
      </If>
      {highlightsOn(props.index()).filter(({ style }) => style === "note").map((item) => {
        const place = () => toShown(item.rects[0], rotation());
        return (
          <View
            testID={item.id === activeHighlight() ? "active-note" : "note"} class="absolute items-center justify-center rounded-sm border shadow-sm"
            style={{
              left: place().x * props.size().width - NOTE, top: place().y * props.size().height - NOTE, width: 2 * NOTE, height: 2 * NOTE,
              backgroundColor: HIGHLIGHT_PAINT[item.color].swatch, borderColor: item.id === activeHighlight() ? "#1c1c1e" : "#00000040",
            }}
          >
            <View class="gap-0.5">
              {[10, 10, 6].map((width) => <View style={{ width, height: 1.5, backgroundColor: "#1c1c1eb0" }} />)}
            </View>
          </View>
        );
      })}
    </View>
  );
}

/** What the pen is like, or what to do for a note. */
export function DrawBar() {
  keymap.bind("mod+z", takeBack);
  return (
    <View class="absolute items-center" style={{ left: 0, right: 0, bottom: 24, pointerEvents: "box-none" }}>
      <View testID="draw-bar" class="flex-row items-center gap-3 rounded-xl border border-border bg-popover px-3 py-2 shadow-lg">
        <If when={drawing() === "ink"} else={<Text class="text-xs text-foreground">{t("点一下页面，在那里贴一张便签。按 Esc 取消。")}</Text>}>
          <View class="flex-row items-center gap-1">
            {INK_COLORS.map((color) => (
              <View
                role="button" accessibilityLabel={t("用{0}的笔", t(HIGHLIGHT_NAMES[color]))} accessibilityState={{ selected: inkColor() === color }}
                class={`items-center justify-center rounded-full border ${inkColor() === color ? "border-foreground" : "border-transparent"} hover:border-muted-foreground`}
                style={{ width: 24, height: 24 }} onPress={() => inkColor.set(color)}
              >
                <View class="rounded-full border border-border" style={{ width: 16, height: 16, backgroundColor: HIGHLIGHT_PAINT[color].swatch }} />
              </View>
            ))}
          </View>
          <View class="flex-row items-center gap-1">
            {WIDTHS.map(({ width, name }, index) => (
              <View
                role="button" accessibilityLabel={t("笔的粗细：{0}", t(name))} accessibilityState={{ selected: inkWidth() === width }}
                class={`items-center justify-center hover:bg-accent ${inkWidth() === width ? "bg-accent" : ""}`} style={{ width: 28, height: 24 }}
                onPress={() => inkWidth.set(width)}
              >
                <View class="rounded-full bg-foreground" style={{ width: 16, height: [1.5, 3, 8][index], opacity: index === 2 ? 0.5 : 1 }} />
              </View>
            ))}
          </View>
          <Button class="self-center" label={t("撤销一笔")} variant="ghost" size="small" onPress={takeBack} />
          <Button class="self-center" label={t("完成")} variant="ghost" size="small" onPress={() => drawing.set("off")} />
        </If>
      </View>
    </View>
  );
}
