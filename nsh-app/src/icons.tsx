import { Canvas, Path2D, token, View } from "nsh";
import type { JSX } from "nsh";

/**
 * Icons the component set has none of, drawn as its own are: on a square of 24 with strokes of 2.
 * The hand is Lucide's (ISC, see THIRD_PARTY_NOTICES.md).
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
  onPress: () => void;
}) {
  return (
    <View
      role="button" accessibilityLabel={props.label} accessibilityState={{ selected: props.selected ?? false }}
      class={`items-center justify-center hover:bg-accent ${props.selected ? "bg-accent" : ""}`}
      style={{ width: 28, height: 28 }} tooltip={props.tooltip} onPress={props.onPress}
    >
      <Glyph name={props.name} color={props.selected && (props.name === "hand" || props.name === "speech") ? token("primary") : undefined} />
    </View>
  );
}
