import { t } from "./i18n";
import { signal, Text, View } from "nsh";
import { Button, Caption, Dialog, ListItem, Select, toast, Tooltip as TooltipLabel } from "nsh-omarchy";
import { Tooltip } from "nsh/base";
import { chapterAt, chapters, lastShownPage, pagesLeft } from "./chapters";
import { library } from "./library";
import { chapterTitle, everyDay, forgetStats, lastDays, stats, statsOpen, streak, dayKey, timeLeft } from "./stats";
import { currentPage, dailyGoal, GOALS, jumpToPage, openKnown, tidyLabel, pages, pageIsGround, showStatus, STATUS_HEIGHT } from "./store";

/** A time in the words of the interface: minutes, and hours once there are some. */
export function formatTime(seconds: number) {
  const minutes = Math.round(seconds / 60);
  if (minutes < 1)
    return t("不到 1 分钟");
  if (minutes < 60)
    return t("{0} 分钟", minutes);
  return minutes % 60 === 0 ? t("{0} 小时", Math.floor(minutes / 60)) : t("{0} 小时 {1} 分钟", Math.floor(minutes / 60), minutes % 60);
}

/** A time in one short word, for a small box. */
function shortTime(seconds: number) {
  const minutes = Math.round(seconds / 60);
  if (minutes < 60)
    return t("{0} 分钟", minutes);
  return t("{0} 小时", minutes < 600 ? Math.round(minutes / 6) / 10 : Math.round(minutes / 60));
}

const share = () => pages().length === 0 ? 0 : (lastShownPage() + 1) / pages().length;

/** How far the reading has come, below the toolbar. It opens up under the pointer: a press goes there. */
export function ProgressLine() {
  const pointed = signal<number | null>(null);
  let width = 1;
  const pageAt = (x: number) => Math.max(1, Math.min(pages().length, Math.ceil(x / Math.max(1, width) * pages().length)));
  const open = () => pointed() !== null;
  const heading = (page: number) => chapters()[chapterAt(page - 1)]?.title.trim() ?? "";
  return (
    <View
      testID="progress" accessibilityLabel={t("第 {0} 页，共 {1} 页", currentPage(), pages().length)}
      style={{ height: 2, zIndex: 10 }} onLayout={({ bounds }) => { width = bounds.size.width; }}
    >
      <View class="bg-accent" style={{ height: 2 }}>
        <View class="bg-primary" style={{ height: 2, width: `${share() * 100}%` }} />
      </View>
      <View
        testID="progress-hit" class="absolute" focusable={false} style={{ left: 0, right: 0, top: -7, height: 12, cursor: "pointer" }}
        onMouseMove={({ position }) => pointed.set(pageAt(position.x))} onMouseLeave={() => pointed.set(null)}
        onPressDown={() => undefined} onPress={({ position }) => jumpToPage(pageAt(position.x))}
      >
        <If when={open()}>
          <View class="absolute bg-accent" style={{ left: 0, right: 0, top: 4, height: 6, pointerEvents: "none" }}>
            <View class="bg-primary" style={{ height: 6, width: `${share() * 100}%` }} />
            {chapters().map((chapter) => (
              <View class="absolute bg-background" style={{ left: `${chapter.page / pages().length * 100}%`, top: 0, width: 2, height: 6 }} />
            ))}
          </View>
        </If>
      </View>
      <If when={open()}>
        <View
          class="absolute rounded-md border border-border bg-popover px-2 py-1 shadow-md"
          style={{
            top: 8, maxWidth: 320, pointerEvents: "none",
            // The label stays inside the window.
            left: Math.max(8, Math.min(width - 328, ((pointed() ?? 1) - 0.5) / Math.max(1, pages().length) * width - 60)),
          }}
        >
          <If when={heading(pointed() ?? 1) !== ""}>
            <Text class="text-xs font-medium text-foreground" style={{ numberOfLines: 1 }}>{heading(pointed() ?? 1)}</Text>
          </If>
          <Caption>{`${t("第 {0} 页", pointed() ?? 1)} · ${Math.round((pointed() ?? 1) / Math.max(1, pages().length) * 100)}%`}</Caption>
        </View>
      </If>
    </View>
  );
}

/** The chapter, and how much of it and of the document is left, below the pages. */
export function StatusLine() {
  const left = () => {
    const pagesOf = pagesLeft();
    const time = timeLeft();
    const parts: string[] = [];
    if (chapters().length > 1 && pagesOf.chapter !== pagesOf.all) {
      parts.push(pagesOf.chapter === 0 ? t("本章最后一页")
        : time.chapter === undefined ? t("本章还剩 {0} 页", pagesOf.chapter)
        : t("本章还剩 {0} 页 · {1}", pagesOf.chapter, formatTime(time.chapter)));
    }
    if (time.all !== undefined && pagesOf.all > 0)
      parts.push(t("读完还需 {0}", formatTime(time.all)));
    return parts.join("   ");
  };
  return (
    <If when={showStatus()}>
      <View
        testID="status-line" role="button" accessibilityLabel={t("阅读统计")}
        class={`flex-row items-center gap-4 border-t bg-background px-4 hover:bg-foreground/5 ${pageIsGround() ? "border-transparent" : "border-border"}`}
        style={{ height: STATUS_HEIGHT }} onPress={() => statsOpen.set(true)}
      >
        <Text class="flex-1 text-xs text-muted-foreground" style={{ numberOfLines: 1 }}>{chapterTitle()}</Text>
        <Text class="text-xs text-muted-foreground">{`${tidyLabel(currentPage()) || currentPage()} / ${pages().length} · ${Math.round(share() * 100)}%`}</Text>
        <Text class="flex-1 text-xs text-muted-foreground" style={{ numberOfLines: 1, textAlign: "right" }}>{left()}</Text>
      </View>
    </If>
  );
}

const DAYS_SHOWN = 14;

/**
 * The time read on each of the last days, a bar for each. They take the whole width: an axis at one side
 * would push them to the other. How long it was is told under the pointer.
 */
function DaysRead() {
  const days = () => lastDays(everyDay(), DAYS_SHOWN);
  const most = () => Math.max(60, ...days().map(({ seconds }) => seconds));
  return (
    <View testID="days-read" class="flex-row gap-1" style={{ height: 120 }}>
      {days().map(({ date, seconds }) => (
        <View
          class="flex-1 gap-1" accessibilityLabel={`${date.getDate()}: ${t("{0} 分钟", Math.round(seconds / 60))}`}
          tooltip={<Tooltip placement="top"><TooltipLabel label={t("{0} 分钟", Math.round(seconds / 60))} /></Tooltip>}
        >
          <View class="flex-1 justify-end bg-accent/50">
            <View class="bg-primary" style={{ height: seconds === 0 ? 0 : `${Math.max(2, seconds / most() * 100)}%` }} />
          </View>
          <Text class="text-xs text-muted-foreground" style={{ textAlign: "center", numberOfLines: 1 }}>{`${date.getDate()}`}</Text>
        </View>
      ))}
    </View>
  );
}

function Figure(props: { value: string; label: string }) {
  return (
    <View class="flex-1 gap-1 rounded-xl bg-foreground/5 p-3" style={{ minWidth: 0 }}>
      <Text class="text-lg font-semibold text-foreground" style={{ numberOfLines: 1 }}>{props.value}</Text>
      <Caption>{props.label}</Caption>
    </View>
  );
}

/** What was read, when, and for how long. It stays on this computer, as everything the reader keeps. */
export function StatsDialog() {
  const all = () => Object.values(everyDay());
  const total = () => all().reduce((sum, day) => sum + day.seconds, 0);
  const today = () => everyDay()[dayKey(new Date())]?.seconds ?? 0;
  const read = () => library()
    .flatMap((item) => stats().documents[item.id] ? [{ item, time: stats().documents[item.id] }] : [])
    .sort((a, b) => b.time.seconds - a.time.seconds).slice(0, 8);
  return (
    <Dialog
      title={t("阅读统计")} description={t("只保存在这台电脑上。")} open={statsOpen()}
      onOpenChange={({ open }) => statsOpen.set(open)}
      footer={[
        <Button label={t("清除统计")} variant="ghost" disabled={total() === 0} onPress={() => {
          const undo = forgetStats();
          toast({ id: "stats-forgotten", title: t("已清除阅读统计"), action: { label: t("撤销"), onAction: undo } });
        }} />,
        <Button label={t("知道了")} variant="primary" onPress={() => statsOpen.set(false)} />,
      ]}
    >
      <View class="gap-4" testID="stats">
        <View class="flex-row gap-2">
          <Figure value={shortTime(today())} label={t("今天")} />
          <Figure value={t("{0} 天", streak(everyDay()))} label={t("连续阅读")} />
          <Figure value={shortTime(total())} label={t("总共")} />
        </View>
        <View class="flex-row items-center gap-3">
          <Select class="self-center"
            size="small" accessibilityLabel={t("每日目标")} value={`${dailyGoal()}`}
            items={GOALS.map((minutes) => ({ value: `${minutes}`, label: minutes === 0 ? t("没有每日目标") : t("每天读 {0} 分钟", minutes) }))}
            onChange={({ value }) => dailyGoal.set(Number(value))}
          />
          <If when={dailyGoal() > 0}>
            <View testID="goal" class="flex-1 bg-accent" style={{ height: 4 }}>
              <View class="bg-primary" style={{ height: 4, width: `${Math.min(1, today() / 60 / Math.max(1, dailyGoal())) * 100}%` }} />
            </View>
            <Caption>{`${Math.min(100, Math.floor(today() / 60 / Math.max(1, dailyGoal()) * 100))}%`}</Caption>
          </If>
        </View>
        <If when={lastDays(everyDay(), DAYS_SHOWN).some(({ seconds }) => seconds >= 30)}><DaysRead /></If>
        <If when={read().length > 0}>
          {/* A list item is wider than its text: the text stands below what is above it. */}
          <View style={{ marginHorizontal: -9 }}>
            {read().map(({ item, time }) => (
              <ListItem accessibilityLabel={t("打开 {0}", item.title)} style={{ height: 44 }} onPress={() => {
                statsOpen.set(false);
                if (item.path !== "")
                  void openKnown(item);
              }}>
                <View class="flex-1" style={{ minWidth: 0 }}>
                  <Text class="text-sm text-foreground" style={{ numberOfLines: 1 }}>{item.title}</Text>
                  <Caption>{`${formatTime(time.seconds)} · ${t("{0} 天", time.days)} · ${Math.round(item.page / Math.max(1, item.pageCount) * 100)}%`}</Caption>
                </View>
              </ListItem>
            ))}
          </View>
        </If>
      </View>
    </Dialog>
  );
}
