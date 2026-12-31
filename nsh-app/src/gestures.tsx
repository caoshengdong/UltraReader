import { t, tn, tr } from "./i18n";
import { batch, Image, Scroll, signal, Storage, Text, View } from "nsh";
import { windowState } from "nsh/desktop";
import { Badge, Button, Caption, Icon, IconButton, Progress, Select, Slider } from "nsh-omarchy";
import { Toggle, TOP_BAR_HEIGHT, WindowButtonsSpace } from "./parts";
import { Gestures } from "ultra-reader-native";
import { activeCamera, followCameraTurn, sendCameraTurn } from "./camera-turn";
import { HandIcon, LiveHand } from "./hand";
import type { HandSign } from "./hand";
import {
  noteRecording, noteTurn, recording, RecordingBadge, recordingError, RecordingPanel, refreshRecordings, stopTest,
} from "./recording";
import {
  changeZoom, turnOn, currentPage, pages, pullPage, releasePage, rightToLeft, screenRotation, scrollDocument, zoom,
} from "./store";
import type { GestureKind, GestureMode, GestureSnapshot, GestureSource } from "./types";

const STORAGE_KEY = "gestures";
const POLL_INTERVAL = 33;
/** Points the document scrolls, and zoom steps it takes, for a hand movement of one palm. */
const SCROLL_PER_PALM = 360;
const ZOOM_STEPS_PER_PALM = 2;
const FEEDBACK_TIME = 1200;
const AUTOMATIC_CAMERA = "auto";

/** `bit` is the gesture's number in `Gestures.allow`. */
const GESTURES: { kind: GestureKind; bit: number; sign: HandSign; title: string; description: string }[] = [
  { kind: "pinch", bit: 1, sign: "pinch", title: tr("双击捏合"), description: tr("拇指和食指快速捏两下：下一页。换成中指：上一页。") },
  { kind: "drag", bit: 2, sign: "pinch", title: tr("捏住拉动"), description: tr("捏住向左拉：下一页。向右拉：上一页。快拉一小段也可以。") },
  { kind: "hold", bit: 8, sign: "palm", title: tr("张手 / 握拳"), description: tr("张手保持约 0.6 秒：下一页。握拳：上一页。") },
  { kind: "scroll", bit: 4, sign: "pinch", title: tr("捏住滚动"), description: tr("捏住后上下拉动，滚动页面。") },
  { kind: "point", bit: 16, sign: "point", title: tr("食指指示"), description: tr("竖起食指，在页面上移动一个光点。") },
  { kind: "zoom", bit: 32, sign: "victory", title: tr("双指缩放"), description: tr("竖起食指和中指，上移放大，下移缩小。") },
];
/** What turns pages reliably. The others are off until the reader wants them. */
const ESSENTIAL: GestureKind[] = ["pinch", "drag"];
/** The test asks for both ways to turn a page, whatever is switched on. */
const TURNING_BITS = 1 + 2;
/** Settings of an older version, which had every gesture on, start over with the essential ones. */
const SETTINGS_VERSION = 2;
const SOURCE_KIND: Record<GestureSource, GestureKind | null> = { none: null, hold: "hold", pinch: "pinch", drag: "drag" };
const MODE_KIND: Record<GestureMode, GestureKind | null> = {
  idle: null, pinching: "pinch", turning: "drag", scrolling: "scroll", pointing: "point", zooming: "zoom",
};

export const gestureSetupOpen = signal(false);
export const gestureEnabled = signal(false);
export const gestureStatus = signal("");
export const gesturePreview = signal<string | null>(null);
export const sensitivity = signal(1);
export const handVisible = signal(false);
/** Where the laser pointer is on the document, 0..1, while the index finger points. */
export const pointer = signal<{ x: number; y: number } | null>(null);

const landmarks = signal<number[]>([]);
const cameras = signal<string[]>([]);
/** The camera the reader chose, or an empty text for the automatic choice. */
const preferredCamera = signal("");
const cameraAspect = signal(4 / 3);
const cameraReady = signal(false);
const mode = signal<GestureMode>("idle");
const holdProgress = signal(0);
const holdDirection = signal(0);
const awaitingSecondPinch = signal(false);
const turnProgress = signal(0);
const feedback = signal("");
const practiced = signal<GestureKind[]>([]);
const switchedOn = signal<GestureKind[]>(ESSENTIAL);

let timer: ReturnType<typeof setInterval> | undefined;
let feedbackTimer: ReturnType<typeof setTimeout> | undefined;
let polling = false;
let pulling = false;
let zoomRemainder = 0;
/** The gestures were turned on once, so the G key does not need the guide again. */
let configured = false;

const allows = (kind: GestureKind | null) => kind !== null && switchedOn().includes(kind);

/** Gestures that are off are not even looked for, so that they cannot disturb the others. */
function applyChoice() {
  Gestures.allow(GESTURES.reduce((sum, { kind, bit }) => sum + (allows(kind) ? bit : 0), 0));
}

export async function loadGestureSettings() {
  try {
    const saved = JSON.parse(await Storage.getItem(STORAGE_KEY) ?? "{}");
    configured = saved.configured === true;
    if (typeof saved.sensitivity === "number")
      sensitivity.set(Math.max(0.5, Math.min(2, saved.sensitivity)));
    if (typeof saved.camera === "string")
      preferredCamera.set(saved.camera);
    if (saved.version === SETTINGS_VERSION && Array.isArray(saved.switchedOn))
      switchedOn.set(GESTURES.map(({ kind }) => kind).filter((kind) => saved.switchedOn.includes(kind)));
  } catch {
    // Unreadable settings are the same as none.
  }
}

function saveGestureSettings() {
  void Storage.setItem(STORAGE_KEY, JSON.stringify({
    version: SETTINGS_VERSION, configured, sensitivity: sensitivity(), switchedOn: switchedOn(), camera: preferredCamera(),
  })).catch(() => undefined);
}

function showFeedback(text: string) {
  clearTimeout(feedbackTimer);
  feedback.set(text);
  feedbackTimer = setTimeout(() => feedback.set(""), FEEDBACK_TIME);
}

function clearInteraction() {
  if (pulling)
    releasePage();
  pulling = false;
  zoomRemainder = 0;
  batch(() => {
    mode.set("idle");
    pointer.set(null);
    holdProgress.set(0);
    awaitingSecondPinch.set(false);
    turnProgress.set(0);
  });
}

/** The middle of the camera image covers the whole document, so the edges are easy to reach. */
function toDocument(value: number) {
  return Math.max(0, Math.min(1, (value - 0.2) / 0.6));
}

function practice(update: GestureSnapshot) {
  const kind = update.event !== 0 ? SOURCE_KIND[update.source]
    : update.mode === "pointing" || update.mode === "zooming" || update.mode === "scrolling" ? MODE_KIND[update.mode]
    : null;
  if (update.event !== 0)
    noteTurn(update.event);
  if (update.event !== 0 && allows(kind))
    showFeedback(t("识别到：{0}", update.event > 0 ? t("下一页") : t("上一页")));
  if (kind && allows(kind) && !practiced().includes(kind))
    practiced.set([...practiced(), kind]);
}

function control(update: GestureSnapshot) {
  if (update.mode === "turning" && allows("drag")) {
    pulling = true;
    pullPage(update.turnProgress);
  } else if (pulling) {
    pulling = false;
    if (update.event === 0)
      releasePage();
  }
  if (update.scrollDelta !== 0 && allows("scroll"))
    scrollDocument(update.scrollDelta * SCROLL_PER_PALM);
  if (update.mode === "zooming" && allows("zoom")) {
    zoomRemainder += update.zoomDelta * ZOOM_STEPS_PER_PALM;
    const steps = Math.trunc(zoomRemainder);
    if (steps !== 0) {
      zoomRemainder -= steps;
      changeZoom(steps * 0.25);
    }
  } else {
    zoomRemainder = 0;
  }
  pointer.set(update.mode === "pointing" && allows("point")
    ? { x: toDocument(update.pointerX), y: toDocument(update.pointerY) }
    : null);
  // The hand pulls a page to its side: in a book from right to left the next one lies on the left.
  const turn = rightToLeft() ? -update.event : update.event;
  if (turn !== 0) {
    if (allows(SOURCE_KIND[update.source])) {
      if (!turnOn(turn > 0 ? 1 : -1)) {
        releasePage();
        showFeedback(turn > 0 ? t("已经是最后一页") : t("已经是第一页"));
      } else {
        showFeedback(`${turn > 0 ? t("下一页") : t("上一页")} · ${currentPage()} / ${pages().length}`);
      }
    } else {
      releasePage();
    }
  }
}

async function pollGestures() {
  if (polling)
    return;
  polling = true;
  try {
    const update = JSON.parse(await Gestures.poll()) as GestureSnapshot;
    // The camera may have been turned off while the answer was on its way.
    if (!gestureSetupOpen() && !gestureEnabled())
      return;
    batch(() => {
      gestureStatus.set(update.status);
      noteRecording(update.recording);
      handVisible.set(update.handVisible);
      activeCamera.set(update.camera);
      if (update.cameras.join("\n") !== cameras().join("\n"))
        cameras.set(update.cameras);
      landmarks.set(update.handVisible ? update.landmarks : []);
      cameraAspect.set(update.aspect);
      mode.set(update.mode);
      holdProgress.set(update.holdProgress);
      holdDirection.set(update.holdDirection);
      awaitingSecondPinch.set(update.awaitingSecondPinch);
      turnProgress.set(update.turnProgress);
      if (update.handVisible)
        cameraReady.set(true);
      if (update.preview)
        gesturePreview.set(update.preview);
    });
    followCameraTurn(screenRotation());
    if (gestureSetupOpen())
      practice(update);
    else
      control(update);
  } catch (error) {
    gestureStatus.set(String(error));
  } finally {
    polling = false;
  }
}

async function startCamera(preview: boolean) {
  clearInterval(timer);
  clearInteraction();
  batch(() => {
    gestureStatus.set("正在启动摄像头和手部模型…");
    handVisible.set(false);
    landmarks.set([]);
    gesturePreview.set(null);
    feedback.set("");
  });
  const models = JSON.parse(Gestures.models());
  sendCameraTurn(screenRotation());
  applyChoice();
  await Gestures.start(models.palm, models.landmark, sensitivity(), preview, preferredCamera());
  // The controller exists only now: it needs the angle, whatever happened while it started.
  sendCameraTurn(screenRotation());
  if (gestureSetupOpen() || gestureEnabled())
    timer = setInterval(pollGestures, POLL_INTERVAL);
}

/** The G key: turns gestures off, or on. The first time it opens the guide. */
export async function toggleGestures() {
  if (gestureSetupOpen() || gestureEnabled()) {
    await closeGestureSetup(false);
  } else if (configured) {
    gestureEnabled.set(true);
    await startCamera(false);
  } else {
    await openGestureSetup();
  }
}

export async function openGestureSetup() {
  batch(() => {
    gestureEnabled.set(false);
    gestureSetupOpen.set(true);
    cameraReady.set(false);
    practiced.set([]);
  });
  void refreshRecordings();
  await startCamera(true);
}

export async function closeGestureSetup(enable: boolean) {
  stopTest();
  clearInterval(timer);
  timer = undefined;
  batch(() => {
    gestureSetupOpen.set(false);
    gestureEnabled.set(enable);
  });
  clearInteraction();
  if (enable) {
    configured = true;
    saveGestureSettings();
    await startCamera(false);
  } else {
    batch(() => {
      gestureStatus.set("");
      gesturePreview.set(null);
      handVisible.set(false);
      landmarks.set([]);
      feedback.set("");
    });
    await Gestures.stop();
  }
}

/** What the reader's hand is doing, in a few words. */
function describe() {
  if (feedback())
    return feedback();
  if (!handVisible())
    return tn(gestureStatus());
  if (mode() === "turning" && allows("drag"))
    return Math.abs(turnProgress()) >= 1 ? (turnProgress() > 0 ? t("松手翻到下一页") : t("松手翻到上一页"))
      : turnProgress() > 0 ? t("继续向左拉：下一页") : t("继续向右拉：上一页");
  if (mode() === "scrolling" && allows("scroll"))
    return t("正在滚动");
  if (mode() === "zooming" && allows("zoom"))
    return t("缩放 {0}%", Math.round(zoom() * 100));
  if (mode() === "pointing" && allows("point"))
    return t("光点指示");
  if (awaitingSecondPinch() && allows("pinch"))
    return t("再捏一下即可翻页");
  if (holdProgress() > 0.15 && allows("hold"))
    return holdDirection() > 0 ? t("保持张手：下一页") : t("保持握拳：上一页");
  return t("手势已就绪");
}

/** How far the current gesture is from turning the page, 0..1. */
function gestureProgress() {
  if (mode() === "turning")
    return allows("drag") ? Math.min(1, Math.abs(turnProgress())) : 0;
  return allows("hold") && holdProgress() > 0.15 ? holdProgress() : 0;
}

/** The small live view of the hand over the document. It never shows the camera image. */
export function GestureHud() {
  return (
    <If when={gestureEnabled()}>
      <View
        testID="gesture-hud"
        class="absolute flex-row items-center gap-3 rounded-xl border border-border bg-popover px-3 py-2"
        style={{ pointerEvents: "none", right: 16, bottom: 16, opacity: handVisible() || feedback() ? 0.96 : 0.75 }}
      >
        <If when={handVisible()}>
          <LiveHand
            landmarks={landmarks} width={Math.round(48 * cameraAspect())} height={48}
            active={() => mode() !== "idle" || awaitingSecondPinch() || feedback() !== ""}
          />
        </If>
        <View class="gap-2" style={{ minWidth: 132 }}>
          <RecordingBadge />
          <If when={recordingError() !== ""}><Caption>{tn(recordingError())}</Caption></If>
          <Text class={feedback() ? "text-sm font-semibold text-primary" : "text-sm text-foreground"}>{describe()}</Text>
          <If when={gestureProgress() > 0}>
            <Progress value={gestureProgress() * 100} tone={gestureProgress() >= 1 ? "success" : "accent"} />
          </If>
        </View>
      </View>
    </If>
  );
}

/** The laser pointer, over an area that covers the document. */
export function GesturePointer() {
  return (
    <If when={pointer() !== null}>
      <View
        testID="gesture-pointer"
        class="absolute items-center justify-center rounded-full"
        style={{
          pointerEvents: "none", left: `${(pointer()?.x ?? 0) * 100}%`, top: `${(pointer()?.y ?? 0) * 100}%`,
          width: 34, height: 34, marginLeft: -17, marginTop: -17, backgroundColor: "#ff2d2040",
        }}
      >
        <View class="rounded-full" style={{ width: 12, height: 12, backgroundColor: "#ff2d20" }} />
      </View>
    </If>
  );
}

function chooseCamera(value: string) {
  preferredCamera.set(value === AUTOMATIC_CAMERA ? "" : value);
  batch(() => {
    cameraReady.set(false);
    handVisible.set(false);
    landmarks.set([]);
    gesturePreview.set(null);
  });
  Gestures.selectCamera(preferredCamera());
  saveGestureSettings();
}

function CameraChoice() {
  const items = () => {
    const missing = preferredCamera() !== "" && !cameras().includes(preferredCamera());
    return [
      {
        value: AUTOMATIC_CAMERA,
        label: preferredCamera() === "" && activeCamera() ? t("自动选择（{0}）", activeCamera()) : t("自动选择"),
      },
      ...cameras().map((name) => ({ value: name, label: name })),
      ...(missing ? [{ value: preferredCamera(), label: t("{0}（未连接）", preferredCamera()) }] : []),
    ];
  };
  return (
    <View class="gap-2">
      <Text class="text-sm font-semibold text-foreground">{t("摄像头")}</Text>
      <View class="flex-row items-center gap-2">
        <Select
          class="flex-1" accessibilityLabel={t("摄像头")} items={items()}
          value={preferredCamera() || AUTOMATIC_CAMERA} onChange={({ value }) => chooseCamera(value)}
        />
        <Button class="self-center" label={t("重新检测")} accessibilityLabel={t("重新检测摄像头")} variant="ghost" onPress={() => startCamera(true)} />
      </View>
      <If when={preferredCamera() !== "" && activeCamera() !== "" && activeCamera() !== preferredCamera()}>
        <Caption>{t("所选摄像头未连接，暂用 {0}。", activeCamera())}</Caption>
      </If>
    </View>
  );
}

function CameraPreview(props: { width: number }) {
  const height = () => Math.round(props.width / cameraAspect());
  return (
    <View
      class="items-center justify-center border border-border"
      style={{ width: props.width, height: height(), backgroundColor: "#000000", overflow: "hidden" }}
    >
      <If when={gesturePreview() ?? undefined} else={<Caption>{tn(gestureStatus())}</Caption>}>
        <Image src={gesturePreview() ?? undefined} style={{ width: props.width, height: height(), objectFit: "contain" }} />
      </If>
      <If when={handVisible()}>
        <View class="absolute" style={{ left: 0, top: 0 }}>
          <LiveHand landmarks={landmarks} width={props.width} height={height()} active={() => true} />
        </View>
      </If>
    </View>
  );
}

function GestureRow(props: { gesture: (typeof GESTURES)[number] }) {
  const { kind, sign, title, description } = props.gesture;
  const done = () => practiced().includes(kind);
  return (
    <View class="flex-row items-center gap-3 border-b border-border py-2">
      <HandIcon sign={sign} active={done} />
      <View class="flex-1 gap-1">
        <View class="flex-row items-center gap-2">
          <Text class="text-sm font-semibold text-foreground">{t(title)}</Text>
          <If when={done()}><Badge label={t("已完成")} variant="success" /></If>
        </View>
        <Caption>{t(description)}</Caption>
      </View>
      <Toggle
        label="" accessibilityLabel={t("启用{0}", t(title))} checked={allows(kind)}
        onChange={({ checked }) => {
          switchedOn.set(checked ? [...switchedOn(), kind] : switchedOn().filter((other) => other !== kind));
          applyChoice();
          saveGestureSettings();
        }}
      />
    </View>
  );
}

export function GestureSetupPage() {
  const size = () => {
    const bounds = windowState()?.contentBounds.size ?? { width: 1200, height: 800 };
    return screenRotation() % 180 === 0 ? bounds : { width: bounds.height, height: bounds.width };
  };
  const wide = () => size().width >= 900;
  const previewWidth = () => wide()
    ? Math.min(480, Math.round(size().width * 0.42))
    : Math.min(400, size().width - 64);
  const practicedCount = () => practiced().filter(allows).length;
  const instruction = () => !cameraReady()
    ? t("把手举到摄像头前，直到画面里出现手部骨架。")
    : feedback() ? feedback()
    : practicedCount() === 0
      ? t("已识别到手。照着清单练习，此时不会翻动文档。")
      : t("已完成 {0} / {1} 个练习，可以随时启用。", practicedCount(), switchedOn().length);
  return (
    <View class="flex-1 bg-background">
      <View
        desktop={{ windowDrag: true }} class="flex-row items-center gap-3 border-b border-border px-3"
        style={{ height: TOP_BAR_HEIGHT }}
      >
        <WindowButtonsSpace side="left" />
        <Text class="text-sm font-semibold text-foreground">{t("手势控制")}</Text>
        <Text class="flex-1 text-xs text-muted-foreground" style={{ numberOfLines: 2, minWidth: 0 }}>
          {recording() ? t("正在录制：画面保存在这台电脑上，不会上传。") : t("画面只在本机内存中处理，不保存，也不上传。")}
        </Text>
        <RecordingBadge />
        <IconButton class="self-center" icon="x" label={t("返回阅读")} onPress={() => closeGestureSetup(false)} />
        <WindowButtonsSpace side="right" />
      </View>
      <Scroll style={{ flex: 1, minHeight: 0 }} contentClass="grow items-center p-6">
        <View class={wide() ? "flex-row items-start gap-8" : "items-center gap-6"}>
          <View class="gap-3" style={{ width: previewWidth() }}>
            <CameraPreview width={previewWidth()} />
            <View class="flex-row items-center gap-2">
              <Icon name={cameraReady() ? "circle-check" : "info"} class={cameraReady() ? "text-primary" : "text-muted-foreground"} />
              <Text class="flex-1 text-sm text-foreground">{instruction()}</Text>
            </View>
            <If when={!handVisible()}><Caption>{tn(gestureStatus())}</Caption></If>
            <RecordingPanel
              ready={cameraReady}
              onStart={() => Gestures.allow(TURNING_BITS)}
              onEnd={applyChoice}
            />
            <CameraChoice />
            <Text class="text-sm font-semibold text-foreground">{t("识别灵敏度")}</Text>
            <Slider
              value={sensitivity()} min={0.5} max={2} step={0.1} showValue
              accessibilityLabel={t("识别灵敏度")}
              onChange={({ value }) => {
                if (typeof value === "number") {
                  sensitivity.set(value);
                  Gestures.sensitivity(value);
                }
              }}
              onChangeEnd={saveGestureSettings}
            />
            <Caption>{t("灵敏度越高，反应越快，也越容易误触。建议距离摄像头 40–80 厘米。")}</Caption>
          </View>
          <View style={{ width: wide() ? 400 : previewWidth() }}>
            <Text class="text-sm font-semibold text-foreground">{t("翻页")}</Text>
            {GESTURES.filter(({ kind }) => ESSENTIAL.includes(kind)).map((gesture) => <GestureRow gesture={gesture} />)}
            <View class="gap-1 py-2">
              <Caption>{t("手举起来、稳住再捏。打字、放在桌上或挥动中的手不会翻页。")}</Caption>
            </View>
            <Text class="pt-4 text-sm font-semibold text-foreground">{t("更多手势")}</Text>
            <Caption>{t("默认关闭。开得越多，越容易误触。")}</Caption>
            {GESTURES.filter(({ kind }) => !ESSENTIAL.includes(kind)).map((gesture) => <GestureRow gesture={gesture} />)}
          </View>
        </View>
      </Scroll>
      <View class="flex-row justify-end gap-2 border-t border-border px-6 py-3">
        <Button label={t("取消")} variant="ghost" onPress={() => closeGestureSetup(false)} />
        <Button
          label={t("启用手势")} variant="primary" disabled={!cameraReady()}
          onPress={() => closeGestureSetup(true)}
        />
      </View>
    </View>
  );
}
