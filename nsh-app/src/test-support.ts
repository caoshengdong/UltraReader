import { open, test } from "nsh/test";
import type { App, OpenOptions } from "nsh/test";
import { Gestures } from "ultra-reader-native";
import type { GestureSnapshot } from "./types";

export const PAGE_ONE = "第 1 页，共 2 页";
export const PAGE_TWO = "第 2 页，共 2 页";

/** The native module knows where the project is. */
export const fixturePath = (name: string) =>
  (JSON.parse(Gestures.models()).palm as string).replace(/third_party\/models\/.*$/, `tests/data/${name}`);
export const fixtureUri = (name: string) => `file://${fixturePath(name)}`;

/** Lets the open dialog, which only a real platform shows, answer with a file of `tests/data`. */
export function picking(name: string, modules: OpenOptions["modules"] = {}): OpenOptions["modules"] {
  const native = { ...modules?.["ultra-reader-native"], "Pdf.pick": () => name && fixturePath(name) };
  return { ...modules, "ultra-reader-native": native };
}

export async function openDocument(options: OpenOptions = {}) {
  const app = await open("./App.tsx", {
    width: 1200, height: 800, platform: "linux", locale: "zh-CN", ...options,
    ...(onPlatform ? {} : { modules: picking("two-pages.pdf", options.modules) }),
  });
  if (!onPlatform)
    await app.press("选择文件");
  await app.waitFor(PAGE_ONE);
  return app;
}

/** Opens a file of `tests/data`, as dropping it on the window does. */
export async function openFixture(name: string, options: OpenOptions = {}) {
  const app = await open("./App.tsx", { width: 1200, height: 800, platform: "linux", locale: "zh-CN", ...options });
  await app.waitFor("选择文件");
  await app.dropFiles("id:app", [fixtureUri(name)]);
  return app;
}

/** An open hand, as the camera would report it. */
const HAND = [
  0.5, 0.95, 0.42, 0.87, 0.35, 0.75, 0.3, 0.64, 0.25, 0.56, 0.41, 0.5, 0.4, 0.33, 0.39, 0.22, 0.38, 0.12,
  0.48, 0.47, 0.48, 0.28, 0.48, 0.15, 0.48, 0.05, 0.55, 0.49, 0.57, 0.31, 0.58, 0.2, 0.59, 0.1,
  0.61, 0.55, 0.65, 0.41, 0.67, 0.32, 0.69, 0.25,
];

/** A camera the test plays. What `next` holds is reported once, the rest until it changes. */
export function fakeCamera() {
  const state: GestureSnapshot = {
    event: 0, source: "none", mode: "idle", handVisible: false, handX: 0.5, handY: 0.5, aspect: 4 / 3,
    holdProgress: 0, holdDirection: 0, awaitingSecondPinch: false, turnProgress: 0, scrollDelta: 0,
    zoomDelta: 0, pointerX: 0.5, pointerY: 0.5, landmarks: HAND, status: "正在寻找手", preview: null,
    recording: "", camera: "Studio Display Camera", cameras: ["FaceTime HD Camera", "Studio Display Camera"],
  };
  const camera = {
    state,
    next: null as Partial<GestureSnapshot> | null,
    running: false,
    allowed: 0,
    labels: [] as string[],
    videos: 0,
    /** The angle the camera images are turned back by. */
    turn: 0,
    select(name: string) {
      state.camera = state.cameras.includes(name) ? name : "Studio Display Camera";
    },
    modules: {
      "ultra-reader-native": {
        "Gestures.models": JSON.stringify({ palm: "palm.onnx", landmark: "landmark.onnx" }),
        "Gestures.start": (...args: unknown[]) => {
          camera.running = true;
          camera.select(String(args[4]));
          return true;
        },
        "Gestures.stop": () => {
          camera.running = false;
        },
        "Gestures.selectCamera": (name: unknown) => camera.select(String(name)),
        "Gestures.allow": (kinds: unknown) => {
          camera.allowed = Number(kinds);
        },
        "Gestures.record": (on: unknown) => {
          if (state.recording === "on" && !on)
            camera.videos += 1;
          state.recording = on ? "on" : "";
        },
        "Gestures.label": (label: unknown) => {
          camera.labels.push(String(label));
        },
        "Gestures.recordings": () => JSON.stringify({ videos: camera.videos, bytes: camera.videos * 4e6, directory: "/recordings" }),
        "Gestures.deleteRecordings": () => {
          camera.videos = 0;
        },
        "Gestures.rotation": (degrees: unknown) => {
          camera.turn = Number(degrees);
        },
        // A value, not a function: the app needs the answer at once.
        "Gestures.screenTurn": 0,
        "Gestures.sensitivity": () => undefined,
        "Gestures.poll": () => {
          const update = { ...state, ...camera.next };
          camera.next = null;
          return JSON.stringify(update);
        },
      },
    },
  };
  return camera;
}

/** Tests on a real platform open ULTRAREADER_TEST_FILE. Native modules and storage cannot be replaced there. */
export const onPlatform = Boolean(process.env.ULTRAREADER_TEST_FILE);

export async function saveScreenshot(app: App, name: string) {
  if (onPlatform && process.env.ULTRAREADER_SCREENSHOTS)
    await app.screenshot(`${process.env.ULTRAREADER_SCREENSHOTS}/${name}.png`);
}

/** A test that plays files, storage or the pointer, which only the headless app takes. */
export const headless = (name: string, body: () => Promise<void>) => test(name, async () => {
  if (!onPlatform)
    await body();
});
