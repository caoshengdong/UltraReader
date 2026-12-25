import { Canvas, Path2D, token } from "nsh";

/**
 * The mark of `share/ultrareader.svg` without the icon's tile: a page of 1 : √2 whose corner turns
 * along a circle of radius width / φ, on a square of 1024. One shape in one color.
 */
const PAGE = "M288.25 195.57H735.75V551.86A276.57 276.57 0 0 1 459.18 828.43H288.25Z";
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
        cx.fillStyle = token("primary");
        cx.fill(new Path2D(PAGE));
        cx.restore();
      }}
    />
  );
}
