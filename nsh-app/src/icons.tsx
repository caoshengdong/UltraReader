import { Canvas, Path2D, token, View } from "nsh";
import type { JSX } from "nsh";

/**
 * Icons the component set has none of, drawn as its own are: on a square of 24 with strokes of 2.
 * The hand and those named so below are Lucide's (ISC, see THIRD_PARTY_NOTICES.md).
 */
const HAND = [
  "M18 11V6a2 2 0 0 0-2-2a2 2 0 0 0-2 2",
  "M14 10V4a2 2 0 0 0-2-2a2 2 0 0 0-2 2v2",
  "M10 10.5V6a2 2 0 0 0-2-2a2 2 0 0 0-2 2v8",
  "M18 8a2 2 0 1 1 4 0v6a8 8 0 0 1-8 8h-2c-2.8 0-4.5-.86-5.99-2.34l-3.6-3.6a2 2 0 0 1 2.83-2.82L7 15",
];
const RED = "#e5484d";

/** Speech and its controls, drawn on the same square. */
const LINES = {
  speech: ["M11 5 6 9H3v6h3l5 4Z", "M15.5 9a4.5 4.5 0 0 1 0 6", "M18.5 6a8.5 8.5 0 0 1 0 12"],
  play: ["M7 4.5v15l12-7.5Z"],
  pause: ["M8 5v14", "M16 5v14"],
  back: ["M18 5v14L8 12Z", "M5 5v14"],
  forward: ["M6 5v14l10-7Z", "M19 5v14"],
  close: ["M6 6l12 12", "M18 6 6 18"],
  // Lucide's.
  library: ["m16 6 4 14", "M12 6v14", "M8 8v12", "M4 4v16"],
  book: ["M12 7v14", "M3 18a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h5a4 4 0 0 1 4 4 4 4 0 0 1 4-4h5a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1h-6a3 3 0 0 0-3 3 3 3 0 0 0-3-3z"],
  bookmark: ["m19 21-7-4-7 4V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v16z"],
  contents: ["M3 12h.01", "M3 18h.01", "M3 6h.01", "M8 12h13", "M8 18h13", "M8 6h13"],
  letters: ["M21 14h-5", "M16 16v-3.5a2.5 2.5 0 0 1 5 0V16", "M4.5 13h6", "m3 16 4.5-9 4.5 9"],
  headphones: ["M3 14h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a9 9 0 0 1 18 0v7a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2h3"],
  globe: ["M2 12a10 10 0 1 0 20 0a10 10 0 1 0-20 0", "M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20", "M2 12h20"],
  marker: ["m9 11-6 6v3h9l3-3", "m22 12-4.6 4.6a2 2 0 0 1-2.8 0l-5.2-5.2a2 2 0 0 1 0-2.8L14 4"],
  unread: ["M3 12a9 9 0 1 0 18 0a9 9 0 1 0-18 0"],
  finished: ["M3 12a9 9 0 1 0 18 0a9 9 0 1 0-18 0", "m9 12 2 2 4-4"],
  previous: ["M19 20 9 12l10-8z", "M5 19V5"],
  next: ["m5 4 10 8-10 8z", "M19 5v14"],
  rewind: ["m11 19-9-7 9-7z", "m22 19-9-7 9-7z"],
  ahead: ["m13 19 9-7-9-7z", "m2 19 9-7-9-7z"],
  timer: ["M10 2h4", "M12 14l3-3", "M4 14a8 8 0 1 0 16 0a8 8 0 1 0-16 0"],
  plus: ["M12 5v14", "M5 12h14"],
  left: ["m15 5-7 7 7 7"],
  right: ["m9 5 7 7-7 7"],
  sync: ["M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8", "M21 3v5h-5", "M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16", "M8 16H3v5"],
  search: ["M3 11a8 8 0 1 0 16 0a8 8 0 1 0-16 0", "m21 21-4.3-4.3"],
  copy: ["M10 8h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H10a2 2 0 0 1-2-2V10a2 2 0 0 1 2-2Z", "M4 16a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2"],
  note: ["M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z", "M8 8h8", "M8 12h5"],
  trash: ["M3 6h18", "M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6", "M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2", "M10 11v6", "M14 11v6"],
  sort: ["m3 16 4 4 4-4", "M7 20V4", "m21 8-4-4-4 4", "M17 4v16"],
  graph: ["M9 5a3 3 0 1 0 6 0a3 3 0 1 0-6 0", "M2 18a3 3 0 1 0 6 0a3 3 0 1 0-6 0", "M16 18a3 3 0 1 0 6 0a3 3 0 1 0-6 0", "M10.5 7.6 6.4 15.2", "M13.5 7.6l4.1 7.6", "M8 18h8"],
  keyboard: ["M4 6h16a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2Z", "M6 10h1", "M10 10h1", "M14 10h1", "M17.5 10h.5", "M7 14h10"],
  list: ["M4 6h16", "M4 12h16", "M4 18h10"],
};

export type GlyphName = "hand" | "record" | "recording" | keyof typeof LINES;

export function Glyph(props: { name: GlyphName; size?: number; color?: string }) {
  const size = props.size ?? 16;
  return (
    <Canvas
      style={{ pointerEvents: "none", width: size, height: size }}
      draw={(cx, bounds) => {
        cx.save();
        cx.scale(bounds.width / 24, bounds.height / 24);
        cx.lineWidth = 2;
        cx.lineCap = "round";
        cx.strokeStyle = props.color ?? token("foreground");
        cx.lineJoin = "round";
        if (props.name !== "record" && props.name !== "recording") {
          for (const path of props.name === "hand" ? HAND : LINES[props.name])
            cx.stroke(new Path2D(path));
        } else {
          // The sign of a recording: a dot in a ring, red and full while it runs.
          const on = props.name === "recording";
          cx.strokeStyle = on ? RED : cx.strokeStyle;
          cx.beginPath();
          cx.arc(12, 12, 9, 0, Math.PI * 2);
          cx.stroke();
          cx.fillStyle = on ? RED : props.color ?? token("foreground");
          cx.beginPath();
          cx.arc(12, 12, on ? 5 : 3.5, 0, Math.PI * 2);
          cx.fill();
        }
        cx.restore();
      }}
    />
  );
}

/** A toolbar button of the size of the component set's icon buttons, with an icon of ours. */
export function GlyphButton(props: {
  name: GlyphName;
  label: string;
  selected?: boolean;
  tooltip?: JSX.Element;
  testID?: string;
  onPress: () => void;
}) {
  return (
    <View
      testID={props.testID} role="button" accessibilityLabel={props.label} accessibilityState={{ selected: props.selected ?? false }}
      class={`items-center justify-center rounded-md hover:bg-foreground/10 active:bg-foreground/15 ${props.selected ? "bg-foreground/10" : ""}`}
      style={{ width: 28, height: 28 }} tooltip={props.tooltip} onPress={props.onPress}
    >
      <Glyph name={props.name} color={props.selected && (props.name === "hand" || props.name === "speech") ? token("primary") : undefined} />
    </View>
  );
}
