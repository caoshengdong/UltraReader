import { Canvas, token } from "nsh";

/** The bones between the 21 MediaPipe landmarks. */
const BONES = [
  [0, 1], [1, 2], [2, 3], [3, 4],
  [0, 5], [5, 6], [6, 7], [7, 8],
  [5, 9], [9, 10], [10, 11], [11, 12],
  [9, 13], [13, 14], [14, 15], [15, 16],
  [13, 17], [0, 17], [17, 18], [18, 19], [19, 20],
];
const TIPS = [4, 8, 12, 16, 20];

export type HandSign = "pinch" | "palm" | "fist" | "point" | "victory";

const RAISED: Record<HandSign, boolean[]> = {
  pinch: [false, true, true, true],
  palm: [true, true, true, true],
  fist: [false, false, false, false],
  point: [true, false, false, false],
  victory: [true, true, false, false],
};

/** Landmarks of a drawn hand, 0..1 of a square. */
function signLandmarks(sign: HandSign) {
  const points = [[0.5, 0.95], [0.36, 0.87], [0.25, 0.75], [0.17, 0.64], [0.09, 0.56]];
  const knuckles = [[0.34, 0.5], [0.45, 0.47], [0.56, 0.49], [0.66, 0.55]];
  const lengths = [0.38, 0.43, 0.39, 0.3];
  const spread = [-0.06, -0.01, 0.04, 0.09];
  RAISED[sign].forEach((raised, finger) => {
    const [x, y] = knuckles[finger];
    const reach = raised ? [0.45, 0.75, 1] : [0.14, 0.12, 0.04];
    points.push([x, y], ...reach.map((part) => [x + spread[finger] * Math.max(part, 0), y - lengths[finger] * part]));
  });
  if (sign === "pinch") {
    points[3] = [0.15, 0.55];
    points[4] = [0.16, 0.41];
    points[6] = [0.27, 0.34];
    points[7] = [0.2, 0.31];
    points[8] = [0.15, 0.36];
  } else if (sign !== "palm") {
    points[3] = [0.33, 0.62];
    points[4] = [0.47, 0.6];
  }
  // Room for the fingertips at the edges.
  return points.flat().map((value) => 0.05 + value * 0.9);
}

function HandCanvas(props: {
  landmarks: () => number[];
  width: number;
  height: number;
  line: number;
  tips?: number[];
  highlight?: () => boolean;
}) {
  return (
    <Canvas
      style={{ pointerEvents: "none", width: props.width, height: props.height }}
      draw={(cx, size) => {
        const points = props.landmarks();
        if (points.length < 42)
          return;
        const x = (index: number) => points[index * 2] * size.width;
        const y = (index: number) => points[index * 2 + 1] * size.height;
        const active = props.highlight?.() ?? false;
        cx.lineWidth = props.line;
        cx.lineCap = "round";
        cx.strokeStyle = active ? token("primary") : token("muted-foreground");
        for (const [from, to] of BONES) {
          cx.beginPath();
          cx.moveTo(x(from), y(from));
          cx.lineTo(x(to), y(to));
          cx.stroke();
        }
        cx.fillStyle = token("primary");
        for (const tip of props.tips ?? TIPS) {
          cx.beginPath();
          cx.arc(x(tip), y(tip), props.line * 1.3, 0, Math.PI * 2);
          cx.fill();
        }
      }}
    />
  );
}

/** A hand making a sign, for the gesture guide. */
export function HandIcon(props: { sign: HandSign; size?: number; active?: () => boolean }) {
  const size = props.size ?? 40;
  const landmarks = signLandmarks(props.sign);
  const tips = props.sign === "pinch" ? [4, 8] : TIPS.filter((_, finger) => finger === 0
    ? props.sign === "palm" : RAISED[props.sign][finger - 1]);
  return (
    <HandCanvas
      landmarks={() => landmarks} width={size} height={size} line={size / 22}
      tips={tips} highlight={props.active}
    />
  );
}

/** The hand the camera sees, drawn over an area with the camera's shape. */
export function LiveHand(props: { landmarks: () => number[]; width: number; height: number; active?: () => boolean }) {
  return (
    <HandCanvas
      landmarks={props.landmarks} width={props.width} height={props.height}
      line={Math.max(1.5, props.width / 130)} highlight={props.active}
    />
  );
}
