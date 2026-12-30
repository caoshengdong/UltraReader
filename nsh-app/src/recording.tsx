import { t, tn, tr } from "./i18n";
import { batch, signal, Text, View } from "nsh";
import { Button, Caption, Dialog, Progress } from "nsh-omarchy";
import { Toggle } from "./parts";
import { Gestures } from "ultra-reader-native";

interface Exercise {
  /** Names the exercise in the recording. `tools/gesture_replay.cpp` reads what it should do from it. */
  label: string;
  title: string;
  prompt: string;
  /** 1 turns to the next page, -1 to the previous one, 0 must not turn a page. */
  turn: number;
  times: number;
  seconds: number;
}

const EXERCISES: Exercise[] = [
  { label: "next-pinch", title: tr("食指捏两下"), prompt: tr("拇指和食指快速捏两下"), turn: 1, times: 10, seconds: 3 },
  { label: "previous-pinch", title: tr("中指捏两下"), prompt: tr("拇指和中指快速捏两下"), turn: -1, times: 10, seconds: 3 },
  { label: "next-pull", title: tr("向左拉"), prompt: tr("捏住向左拉，再松手"), turn: 1, times: 10, seconds: 3 },
  { label: "previous-pull", title: tr("向右拉"), prompt: tr("捏住向右拉，再松手"), turn: -1, times: 10, seconds: 3 },
  { label: "typing", title: tr("打字"), prompt: tr("像平时一样打字"), turn: 0, times: 1, seconds: 20 },
  { label: "pen", title: tr("拿着笔"), prompt: tr("拿着笔写字，偶尔停下来想一想"), turn: 0, times: 1, seconds: 20 },
  { label: "resting", title: tr("托下巴、喝水"), prompt: tr("托下巴、喝水、摸摸脸"), turn: 0, times: 1, seconds: 20 },
  { label: "talking", title: tr("扭头说话"), prompt: tr("看向别处说话，自然地比划"), turn: 0, times: 1, seconds: 20 },
];
/** Time to read what comes next. */
const PREPARATION = 4;
const TOTAL_MINUTES = Math.ceil(EXERCISES.reduce((sum, { times, seconds }) => sum + PREPARATION + times * seconds, 0) / 60);

interface Step { exercise: number; attempt: number; progress: number }
interface Result { right: number; wrong: number; missed: number; turns: number }

/** Whether the camera images are to be kept. It starts off every time the reader opens. */
export const recordingWanted = signal(false);
/** Whether they are being kept right now. */
export const recording = signal(false);
export const recordingError = signal("");
const step = signal<Step | null>(null);
const results = signal<Result[]>([]);
const stored = signal({ videos: 0, bytes: 0, directory: "" });
const confirmingDeletion = signal(false);

export const testRunning = () => step() !== null;

let ticker: ReturnType<typeof setInterval> | undefined;
let endTest: (() => void) | undefined;
let turns: number[] = [];

export function record(on: boolean) {
  recordingWanted.set(on);
  recordingError.set("");
  // The answer is not waited for: when the window closes first, there is nobody left to tell.
  void Promise.resolve(Gestures.record(on)).catch(() => undefined);
  if (!on)
    recording.set(false);
}

/** Takes what `Gestures.poll()` says about the recording: "on", nothing, or what went wrong. */
export function noteRecording(state: string) {
  recording.set(recordingWanted() && state === "on");
  if (recordingWanted() && state !== "" && state !== "on") {
    record(false);
    recordingError.set(state);
  }
}

export async function refreshRecordings() {
  stored.set(JSON.parse(await Gestures.recordings()));
}

async function deleteRecordings() {
  try {
    await Gestures.deleteRecordings();
  } catch (error) {
    recordingError.set(t("无法删除录像：{0}", String(error)));
  }
  await refreshRecordings();
}

/** Counts a recognized page turn for the exercise that is on. */
export function noteTurn(direction: number) {
  const now = step();
  if (now && now.attempt > 0)
    turns.push(direction);
}

function finishAttempt({ exercise }: Step) {
  const { turn } = EXERCISES[exercise];
  const all = [...results()];
  const result = { ...(all[exercise] ?? { right: 0, wrong: 0, missed: 0, turns: 0 }) };
  result.turns += turns.length;
  if (turns.length === 0)
    result.missed += 1;
  else if (turns.length === 1 && turns[0] === turn)
    result.right += 1;
  else
    result.wrong += 1;
  all[exercise] = result;
  results.set(all);
  turns = [];
}

/** Attempt 0 is the time to get ready. */
function begin(exercise: number, attempt: number) {
  turns = [];
  step.set({ exercise, attempt, progress: 0 });
  const { label } = EXERCISES[exercise];
  Gestures.label(attempt === 0 ? "prepare" : `${label} ${attempt}`);
}

/** Leads through every exercise, while the camera images are kept. `onEnd` runs however it ends. */
function startTest(onEnd: () => void) {
  endTest = onEnd;
  results.set([]);
  record(true);
  begin(0, 0);
  let since = Date.now();
  clearInterval(ticker);
  ticker = setInterval(() => {
    const now = step();
    if (!now || !recordingWanted())
      return stopTest();
    const { times, seconds } = EXERCISES[now.exercise];
    const progress = (Date.now() - since) / 1000 / (now.attempt === 0 ? PREPARATION : seconds);
    if (progress < 1)
      return step.set({ ...now, progress });
    since = Date.now();
    if (now.attempt > 0)
      finishAttempt(now);
    if (now.attempt < times)
      begin(now.exercise, now.attempt + 1);
    else if (now.exercise + 1 < EXERCISES.length)
      begin(now.exercise + 1, 0);
    else
      stopTest();
  }, 50);
}

export function stopTest() {
  if (!testRunning())
    return;
  clearInterval(ticker);
  step.set(null);
  Gestures.label("");
  if (recordingWanted())
    record(false);
  // The video is complete a moment after the last image.
  setTimeout(refreshRecordings, 800);
  endTest?.();
  endTest = undefined;
}

function describeResult({ turn }: Exercise, result: Result) {
  if (turn === 0)
    return result.turns === 0 ? t("没有误翻") : t("误翻 {0} 次", result.turns);
  const total = result.right + result.wrong + result.missed;
  return t("成功 {0} / {1}{2}{3}", result.right, total, result.missed ? t(" · 没反应 {0}", result.missed) : "", result.wrong ? t(" · 翻错 {0}", result.wrong) : "");
}

function formatSize(bytes: number) {
  return bytes < 1e9 ? `${Math.max(1, Math.round(bytes / 1e6))} MB` : `${(bytes / 1e9).toFixed(1)} GB`;
}

/** Shown wherever the camera is in use, for as long as its images are kept. */
export function RecordingBadge() {
  return (
    <If when={recording()}>
      <View class="flex-row items-center gap-2" accessibilityLabel={t("正在录制摄像头画面")}>
        <View class="rounded-full" style={{ width: 8, height: 8, backgroundColor: "#ff2d20" }} />
        <Text class="text-sm font-semibold" style={{ color: "#ff2d20" }}>{t("录制中")}</Text>
      </View>
    </If>
  );
}

function TestStep() {
  const exercise = () => EXERCISES[step()?.exercise ?? 0];
  const attempt = () => step()?.attempt ?? 0;
  return (
    <View class="gap-2 border border-primary p-4" testID="gesture-test">
      <Caption>
        {attempt() === 0 ? t("准备") : exercise().times > 1 ? t("现在做 · 第 {0} / {1} 次", attempt(), exercise().times) : t("现在做，直到进度条走完")}
      </Caption>
      <Text class="text-lg font-semibold text-foreground">{t(exercise().prompt)}</Text>
      <Progress value={Math.min(1, step()?.progress ?? 0) * 100} tone={attempt() === 0 ? "accent" : "success"} />
      <View class="flex-row justify-end"><Button label={t("停止测试")} variant="ghost" onPress={stopTest} /></View>
    </View>
  );
}

/** Records the reader's own gestures, so that the recognition can be tuned with them. */
export function RecordingPanel(props: { ready: () => boolean; onStart: () => void; onEnd: () => void }) {
  return (
    <View class="gap-2">
      <Text class="text-sm font-semibold text-foreground">{t("录制样本")}</Text>
      <If when={testRunning()} else={
        <View class="gap-2">
          <Caption>{t("跟着提示做动作，约 {0} 分钟。画面会存在这台电脑上，用来改进识别；不录声音，不上传。", TOTAL_MINUTES)}</Caption>
          <Button
            class="self-start" label={t("开始录制测试")} variant="primary" disabled={!props.ready()}
            onPress={() => {
              props.onStart();
              startTest(props.onEnd);
            }}
          />
          <Toggle
            label={t("阅读时也录制（关闭阅读器后停止）")} checked={recordingWanted()}
            onChange={({ checked }) => record(checked)}
          />
        </View>
      }>
        <TestStep />
      </If>
      <If when={recordingError() !== ""}><Caption class="text-destructive">{tn(recordingError())}</Caption></If>
      <If when={!testRunning() && results().length > 0}>
        <View class="gap-1 border border-border p-3" testID="gesture-results">
          {() => results().map((result, index) => (
            <View class="flex-row justify-between gap-3">
              <Text class="text-sm text-foreground">{t(EXERCISES[index].title)}</Text>
              <Text class="text-sm text-muted-foreground">{describeResult(EXERCISES[index], result)}</Text>
            </View>
          ))}
        </View>
      </If>
      <If when={!recordingWanted() && stored().videos > 0}>
        <View class="gap-1">
          <Caption>{t("已保存 {0} 段录像，{1}", stored().videos, formatSize(stored().bytes))}</Caption>
          <Caption>{stored().directory}</Caption>
          <Button class="self-start" label={t("删除全部录像…")} variant="ghost" onPress={() => confirmingDeletion.set(true)} />
        </View>
      </If>
      <Dialog
        open={confirmingDeletion()} onOpenChange={({ open }) => confirmingDeletion.set(open)}
        title={t("删除全部录像？")} description={t("{0} 段录像和对应的识别数据会被永久删除，无法恢复。", stored().videos)}
        footer={[
          <Button label={t("取消")} variant="ghost" onPress={() => confirmingDeletion.set(false)} />,
          <Button label={t("永久删除")} variant="primary" onPress={() => {
            confirmingDeletion.set(false);
            void deleteRecordings();
          }} />,
        ]}
      />
    </View>
  );
}
