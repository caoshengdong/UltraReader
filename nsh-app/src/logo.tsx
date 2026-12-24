import { Canvas, Path2D, token } from "nsh";

/**
 * The page and its turning corner from `share/ultrapdf.svg`, without the icon's background: a page of
 * 1 : √2 and circles of radius width / φ, on a square of 1024.
 */
const PAGE = "M288.25 195.57H735.75V539.2A289.23 289.23 0 0 0 446.52 828.43H288.25Z";
const LEAF = "M735.75 551.86A276.57 276.57 0 0 1 459.18 828.43A276.57 276.57 0 0 1 735.75 551.86Z";
const TOP = 195.57;
const HEIGHT = 632.86;

export function Logo(props: { size: number }) {
  return (
    <Canvas
      style={{ pointerEvents: "none", width: props.size, height: props.size }}
      draw={(cx, size) => {
        const scale = size.height / HEIGHT;
        cx.save();
        cx.translate(size.width / 2, 0);
        cx.scale(scale, scale);
        cx.translate(-512, -TOP);
        cx.fillStyle = token("foreground");
        cx.fill(new Path2D(PAGE));
        cx.fillStyle = "#f5b82e";
        cx.fill(new Path2D(LEAF));
        cx.restore();
      }}
    />
  );
}
