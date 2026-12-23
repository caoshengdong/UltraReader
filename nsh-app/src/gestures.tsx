import { Image, Scroll, signal, Text, View } from "nsh";
import {
  Body, Button, Caption, Heading, Progress, Slider,
} from "nsh-omarchy";
import { Gestures } from "ultra-pdf-reader-native";
import { changePage } from "./store";
import { screenRotation } from "./store";
import type { GestureSnapshot, SetupStep } from "./types";

export const gestureSetupOpen = signal(false);
export const gestureEnabled = signal(false);
export const gestureStatus = signal("手势翻页已关闭");
export const gesturePreview = signal<string | null>(null);
export const setupStep = signal<SetupStep>(0);
export const sensitivity = signal(1);
export const handVisible = signal(false);
export const handPosition = signal({ x: 0.5, y: 0.5 });
export const holdProgress = signal(0);
export const lastGesture = signal("");

let timer: number | undefined;
let polling = false;
let handSince = 0;

function resetTrajectory() {
  Gestures.reset();
}

async function pollGestures() {
  if (polling)
    return;
  polling = true;
  try {
    const update = JSON.parse(await Gestures.poll()) as GestureSnapshot;
    gestureStatus.set(update.status);
    handVisible.set(update.handVisible);
    handPosition.set({ x: update.handX, y: update.handY });
    if (update.preview)
      gesturePreview.set(update.preview);

    if (gestureSetupOpen()) {
      if (setupStep() === 0) {
        if (!update.handVisible) {
          handSince = 0;
          holdProgress.set(0);
        } else {
          if (!handSince)
            handSince = Date.now();
          const progress = Math.min(1, (Date.now() - handSince) / 800);
          holdProgress.set(progress);
          if (progress >= 1) {
            setupStep.set(1);
            resetTrajectory();
          }
        }
      } else if (setupStep() === 1 && update.event === 1) {
        setupStep.set(2);
        resetTrajectory();
      } else if (setupStep() === 2 && update.event === -1) {
        setupStep.set(3);
        resetTrajectory();
      }
    } else if (gestureEnabled() && update.event !== 0) {
      changePage(update.event);
      lastGesture.set(update.event === 1 ? "张手：下一页" : "握拳：上一页");
    }
  } catch (error) {
    gestureStatus.set(String(error));
  } finally {
    polling = false;
  }
}

export async function openGestureSetup() {
  if (gestureSetupOpen()) {
    await closeGestureSetup(false);
    return;
  }
  if (gestureEnabled()) {
    await closeGestureSetup(false);
    return;
  }
  clearInterval(timer);
  gestureSetupOpen.set(true);
  gestureEnabled.set(false);
  setupStep.set(0);
  holdProgress.set(0);
  handSince = 0;
  gestureStatus.set("正在启动摄像头和手部模型…");
  gesturePreview.set(null);
  const models = JSON.parse(Gestures.models());
  Gestures.rotation(screenRotation());
  await Gestures.start(models.palm, models.landmark, sensitivity(), true);
  timer = setInterval(pollGestures, 100);
}

export async function closeGestureSetup(enable: boolean) {
  clearInterval(timer);
  timer = undefined;
  gestureSetupOpen.set(false);
  gestureEnabled.set(enable);
  gesturePreview.set(null);
  if (enable) {
    const models = JSON.parse(Gestures.models());
    Gestures.rotation(screenRotation());
    await Gestures.start(models.palm, models.landmark, sensitivity(), false);
    gestureStatus.set("手势翻页已启用");
    resetTrajectory();
    timer = setInterval(pollGestures, 100);
  } else {
    await Gestures.stop();
    gestureStatus.set("手势翻页已关闭");
    handVisible.set(false);
  }
}

export function GestureSetupDialog() {
  const stepText = () => {
    if (setupStep() === 0) return "先将手放入画面，让摄像头稳定看到完整手掌。";
    if (setupStep() === 1) return "张开手掌并保持约 0.6 秒。这一步对应下一页，测试期间不会翻动文档。";
    if (setupStep() === 2) return "张手已识别。现在握拳并保持约 0.6 秒。这一步对应上一页。松手或移开手掌后，下一次手势才会重新待命。";
    return "两个方向都已通过测试。点击“完成并启用”后，手势才会开始翻页。";
  };
  return (
    <View class="flex-1 gap-4 bg-background p-6">
      <View class="flex-row items-start justify-between gap-4">
        <View class="gap-2">
          <Heading>设置空中翻页</Heading>
          <Caption>先校准，再启用。摄像头图像只在本机内存中处理，不保存、不上传。</Caption>
        </View>
        <Button label="返回阅读" onPress={() => closeGestureSetup(false)} />
      </View>
      <Scroll style={{ maxHeight: 460 }}>
        <View class="gap-4" style={{ width: 380 }}>
        <View class="flex-row gap-4">
          <Body>1  定位</Body>
          <Body>2  张手</Body>
          <Body>3  握拳</Body>
        </View>
        <Text class="text-sm text-muted-foreground">{stepText()}</Text>
        <If when={setupStep() === 0}>
          <Progress value={holdProgress() * 100} label="手掌稳定进度" showValue />
        </If>
        <View class="h-[220px] w-[340px] items-center justify-center self-center bg-black">
          <If when={gesturePreview() ?? undefined} else={<Caption>正在等待摄像头画面…</Caption>}>
            <Image src={gesturePreview() ?? undefined} style={{ width: 340, height: 220, objectFit: "contain" }} />
          </If>
          <If when={handVisible()}>
            <View
              class="absolute size-4 rounded-full border-2 border-white bg-primary"
              style={{ left: `${handPosition().x * 100}%`, top: `${handPosition().y * 100}%` }}
            />
          </If>
          <If when={setupStep() === 1 || setupStep() === 2}>
            <View class="absolute items-center justify-center rounded-full bg-black/60 p-6">
              <Text class="text-xl text-primary">{setupStep() === 1 ? "张开手掌" : "握拳"}</Text>
            </View>
          </If>
        </View>
        <Caption>{gestureStatus()}</Caption>
        <Caption>距离摄像头约 40–80 厘米，保持光线充足。如果画面过暗，请先检查摄像头物理遮罩。</Caption>
        <View class="gap-2">
          <Caption>识别灵敏度</Caption>
          <Slider
            value={sensitivity()} min={0.5} max={2} step={0.1} showValue
            accessibilityLabel="识别灵敏度"
            onChange={({ value }) => {
              if (typeof value === "number") {
                sensitivity.set(value);
                Gestures.sensitivity(value);
              }
            }}
          />
        </View>
        </View>
      </Scroll>
      <View class="flex-row justify-end gap-2">
        <Button label="取消" onPress={() => closeGestureSetup(false)} />
        <Button label="重新开始" onPress={openGestureSetup} />
        <Button label="完成并启用" variant="primary" disabled={setupStep() !== 3} onPress={() => closeGestureSetup(true)} />
      </View>
    </View>
  );
}
