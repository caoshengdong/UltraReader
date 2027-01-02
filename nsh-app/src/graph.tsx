import { batch, Canvas, colorScheme, computed, effect, signal, token, View } from "nsh";
import { Caption } from "nsh-omarchy";
import { t } from "./i18n";
import { chosen, KIND_NAMES, TIE_NAMES } from "./knowledge";
import type { Entity, EntityKind, Graph } from "./knowledge";

/** Three colors that everyone can tell apart, and a gray for the rest. Each kind has a shape of its own besides. */
const COLORS = {
  light: { people: "#257de0", events: "#f47230", places: "#00b894", others: "#7c7c86" },
  dark: { people: "#338ced", events: "#e76624", places: "#00a888", others: "#8f8f99" },
};

export function kindColor(kind: EntityKind) {
  const colors = COLORS[colorScheme() === "dark" ? "dark" : "light"];
  return kind === "person" || kind === "group" ? colors.people : kind === "event" ? colors.events : kind === "place" ? colors.places : colors.others;
}

type Context = Parameters<NonNullable<Parameters<typeof Canvas>[0]["draw"]>>[0];

function shape(cx: Context, kind: EntityKind, x: number, y: number, size: number) {
  const corners = (count: number, turn: number, stretch = 1) => {
    for (let corner = 0; corner < count; ++corner) {
      const angle = turn + corner * 2 * Math.PI / count;
      const [toX, toY] = [x + Math.cos(angle) * size * stretch, y + Math.sin(angle) * size * stretch];
      if (corner === 0)
        cx.moveTo(toX, toY);
      else
        cx.lineTo(toX, toY);
    }
    cx.closePath();
  };
  cx.beginPath();
  if (kind === "person" || kind === "group")
    cx.arc(x, y, size, 0, Math.PI * 2);
  else if (kind === "event")
    corners(4, Math.PI / 4, 1.2);
  else if (kind === "place")
    corners(4, 0, 1.2);
  else if (kind === "thing")
    corners(3, -Math.PI / 2, 1.2);
  else if (kind === "work")
    cx.rect(x - size * 0.75, y - size, size * 1.5, size * 2);
  else
    corners(6, 0, 1.08);
}

/** The sign of a kind, as it is in the graph. */
function paint(cx: Context, kind: EntityKind, x: number, y: number, size: number, ground: string) {
  shape(cx, kind, x, y, size);
  cx.fillStyle = kindColor(kind);
  cx.fill();
  if (kind === "group") {
    cx.beginPath();
    cx.arc(x, y, size * 0.5, 0, Math.PI * 2);
    cx.fillStyle = ground;
    cx.fill();
  }
}

export function KindSign(props: { kind: EntityKind; size?: number }) {
  const size = props.size ?? 12;
  return (
    <Canvas
      style={{ width: size, height: size, flexShrink: 0, pointerEvents: "none" }}
      draw={(cx, bounds) => paint(cx, props.kind, bounds.width / 2, bounds.height / 2, bounds.width / 2 - 1.5, token("background"))}
    />
  );
}

const sizeOf = (entity: Entity) => Math.max(6, Math.min(19, 4.5 + Math.sqrt(entity.weight) * 1.7));
const MARGIN = 56;

/** The graph itself: it is moved with a finger or the pointer, and enlarged with the wheel or two fingers. */
export function GraphView(props: { graph: Graph; onPick: (id: string) => void; onOpen: (id: string) => void }) {
  const area = signal({ width: 0, height: 0 });
  const view = signal({ x: 0, y: 0, scale: 1 });
  /** Those that were put elsewhere by hand. */
  const moved = signal<Record<string, { x: number; y: number }>>({});
  const under = signal("");
  /** The graph is about as wide as high. It is drawn out to the shape of its window, though not beyond recognition. */
  const drawnOut = signal({ x: 1, y: 1 });
  const placeOf = (entity: Entity) => moved()[entity.id] ?? { x: (entity.x ?? 0) * drawnOut().x, y: (entity.y ?? 0) * drawnOut().y };
  const byId = computed(() => new Map(props.graph.entities.map((entity) => [entity.id, entity])));
  const fit = () => {
    const { width, height } = area();
    if (width === 0 || props.graph.entities.length === 0)
      return;
    const side = Math.min(MARGIN, width * 0.1);
    const span = (all: number[]) => Math.max(60, Math.max(...all) - Math.min(...all));
    const wide = (width - side * 2) / span(props.graph.entities.map(({ x }) => x ?? 0));
    const high = (height - MARGIN * 2) / span(props.graph.entities.map(({ y }) => y ?? 0));
    drawnOut.set({ x: Math.max(1, Math.min(1.8, wide / high)), y: Math.max(1, Math.min(1.8, high / wide)) });
    const places = props.graph.entities.map(placeOf);
    const [left, right] = [Math.min(...places.map(({ x }) => x)), Math.max(...places.map(({ x }) => x))];
    const [top, bottom] = [Math.min(...places.map(({ y }) => y)), Math.max(...places.map(({ y }) => y))];
    const scale = Math.min(1.6, (width - side * 2) / Math.max(1, right - left), (height - MARGIN * 2) / Math.max(1, bottom - top));
    view.set({ x: width / 2 - (left + right) / 2 * scale, y: height / 2 - (top + bottom) / 2 * scale, scale: Math.max(0.2, scale) });
  };
  effect(() => {
    void props.graph;
    void area();
    queueMicrotask(() => batch(() => {
      if (Object.keys(moved()).some((id) => !byId().has(id)))
        moved.set({});
      fit();
    }));
  });
  const zoom = (by: number, x: number, y: number) => view.update((now) => {
    const scale = Math.max(0.2, Math.min(4, now.scale * by));
    const change = scale / now.scale;
    return { x: x - (x - now.x) * change, y: y - (y - now.y) * change, scale };
  });
  const at = (x: number, y: number) => {
    const { scale } = view();
    let best = { id: "", away: 16 };
    for (const entity of props.graph.entities) {
      const place = placeOf(entity);
      const away = Math.hypot(place.x * scale + view().x - x, place.y * scale + view().y - y) - sizeOf(entity) * Math.sqrt(scale);
      if (away < best.away)
        best = { id: entity.id, away };
    }
    return best.id;
  };
  /** The one all the others stand back for. */
  const lit = () => under() || (byId().has(chosen()) ? chosen() : "");
  const near = computed(() => {
    const one = lit();
    return one === "" ? null : new Set([one, ...props.graph.relations.flatMap(({ from, to }) => from === one ? [to] : to === one ? [from] : [])]);
  });

  let last: { x: number; y: number } | null = null;
  let taken = "";
  let dragged = false;
  return (
    <View
      testID="graph" class="flex-1 overflow-hidden" accessibilityLabel={t("知识图谱")} style={{ minHeight: 0, minWidth: 0, cursor: under() === "" ? "grab" : "pointer" }}
      onLayout={({ bounds }) => queueMicrotask(() => {
        if (bounds.size.width !== area().width || bounds.size.height !== area().height)
          area.set({ width: bounds.size.width, height: bounds.size.height });
      })}
      onWheel={({ delta, position }) => zoom(delta.y < 0 ? 1.1 : 1 / 1.1, position.x, position.y)}
      onPinch={({ delta, position }) => zoom(1 + delta, position.x, position.y)}
      onMouseMove={({ position, pressedButton }) => {
        const id = pressedButton ? under() : at(position.x, position.y);
        if (id !== under())
          under.set(id);
      }}
      onMouseLeave={() => under.set("")}
      onTouchStart={(event) => {
        last = { x: event.locationX, y: event.locationY };
        taken = at(last.x, last.y);
        dragged = false;
      }}
      onTouchMove={(event) => {
        if (!last)
          return;
        const now = { x: event.locationX, y: event.locationY };
        dragged ||= Math.hypot(now.x - last.x, now.y - last.y) > 3;
        if (!dragged)
          return;
        const [x, y] = [now.x - last.x, now.y - last.y];
        const entity = byId().get(taken);
        if (entity) {
          const place = placeOf(entity);
          moved.update((all) => ({ ...all, [taken]: { x: place.x + x / view().scale, y: place.y + y / view().scale } }));
        } else {
          view.update((before) => ({ ...before, x: before.x + x, y: before.y + y }));
        }
        last = now;
      }}
      onTouchEnd={() => { last = null; }}
      onPress={({ position, clickCount }) => {
        if (dragged)
          return;
        const id = at(position.x, position.y);
        if (id !== "" && clickCount === 2)
          props.onOpen(id);
        else
          props.onPick(id);
      }}
    >
      <Canvas
        class="absolute" style={{ left: 0, top: 0, right: 0, bottom: 0, pointerEvents: "none" }}
        draw={(cx) => {
          const { x: offX, y: offY, scale } = view();
          const [ground, ink, quiet] = [token("background"), token("foreground"), token("muted-foreground")];
          const bright = near();
          const where = (entity: Entity) => {
            const place = placeOf(entity);
            return { x: place.x * scale + offX, y: place.y * scale + offY };
          };
          const grown = Math.sqrt(Math.min(1.5, scale));
          const words: { text: string; x: number; y: number; away: number; color: string; size: number; quiet: boolean }[] = [];
          type Box = [number, number, number, number];
          const signs: Box[] = [];
          for (const relation of props.graph.relations) {
            const [from, to] = [byId().get(relation.from), byId().get(relation.to)];
            if (!from || !to)
              continue;
            const [a, b] = [where(from), where(to)];
            const touched = lit() !== "" && (relation.from === lit() || relation.to === lit());
            cx.globalAlpha = touched ? 0.9 : bright ? 0.1 : 0.32;
            cx.strokeStyle = quiet;
            cx.lineWidth = touched ? 1.6 : 1;
            // What was concluded and is said nowhere is a broken line.
            cx.setLineDash(relation.concluded ? [5, 4] : []);
            cx.beginPath();
            cx.moveTo(a.x, a.y);
            cx.lineTo(b.x, b.y);
            cx.stroke();
            if ((touched || props.graph.relations.length <= 8) && relation.tie !== "takes_part" && relation.tie !== "at")
              words.push({ text: relation.label || t(TIE_NAMES[relation.tie]), x: (a.x + b.x) / 2, y: (a.y + b.y) / 2, away: 0, color: quiet, size: 10, quiet: true });
          }
          cx.setLineDash([]);
          for (const entity of props.graph.entities) {
            const { x, y } = where(entity);
            const size = sizeOf(entity) * grown;
            signs.push([x - size, y - size, x + size, y + size]);
            const back = bright !== null && !bright.has(entity.id);
            cx.globalAlpha = 1;
            // A ring of the ground keeps the lines and those behind it apart.
            shape(cx, entity.kind, x, y, size + 2);
            cx.fillStyle = ground;
            cx.fill();
            cx.globalAlpha = back ? 0.25 : 1;
            paint(cx, entity.kind, x, y, size, ground);
            if (entity.id === chosen()) {
              cx.beginPath();
              cx.arc(x, y, size + 6, 0, Math.PI * 2);
              cx.strokeStyle = ink;
              cx.lineWidth = 1.5;
              cx.stroke();
            }
            if (!back)
              words.push({ text: entity.name, x, y, away: size, color: ink, size: 11 + Math.min(3, Math.sqrt(entity.weight) / 4), quiet: false });
          }
          // The weightiest have their names; others where there is room for them.
          cx.globalAlpha = 1;
          cx.textAlign = "center";
          cx.textBaseline = "middle";
          const taken: Box[] = [];
          for (const word of [...words.filter((one) => !one.quiet), ...words.filter((one) => one.quiet)]) {
            const text = word.text.length > 18 ? `${word.text.slice(0, 17)}…` : word.text;
            const wide = [...text].reduce((sum, letter) => sum + (letter > "\u2e7f" ? 1 : 0.58), 0) * word.size;
            const boxAt = ([x, y]: [number, number]): Box => [x - wide / 2 - 2, y - word.size * 0.65, x + wide / 2 + 2, y + word.size * 0.65];
            const isFree = (box: Box, others: Box[]) => !others.some((other) => box[0] < other[2] && box[2] > other[0] && box[1] < other[3] && box[3] > other[1]);
            // Under its sign, or else where it covers no other one.
            const under: [number, number] = [word.x, word.y + (word.quiet ? 0 : word.away + 11)];
            const spots: [number, number][] = word.quiet ? [under] : [under, [word.x, word.y - word.away - 10], [word.x + word.away + wide / 2 + 5, word.y], [word.x - word.away - wide / 2 - 5, word.y]];
            const spot = spots.find((one) => isFree(boxAt(one), taken) && isFree(boxAt(one), signs)) ?? (isFree(boxAt(under), taken) && !word.quiet && word.away > 9 * grown ? under : undefined);
            if (!spot)
              continue;
            taken.push(boxAt(spot));
            cx.font = `${word.size}px system-ui`;
            cx.strokeStyle = ground;
            cx.lineWidth = 3;
            cx.strokeText(text, spot[0], spot[1]);
            cx.fillStyle = word.color;
            cx.fillText(text, spot[0], spot[1]);
          }
        }}
      />
      <If when={under() !== "" && (byId().get(under())?.about ?? "") !== ""}>
        <View class="absolute rounded-lg border border-border bg-card px-3 py-2 shadow-sm" style={{ left: 12, bottom: 12, maxWidth: 360, pointerEvents: "none" }}>
          <Caption>{`${t(KIND_NAMES[byId().get(under())?.kind ?? "person"])} · ${byId().get(under())?.name ?? ""}`}</Caption>
          <Caption>{byId().get(under())?.about ?? ""}</Caption>
        </View>
      </If>
    </View>
  );
}
