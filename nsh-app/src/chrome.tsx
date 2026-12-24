import { openUrl, platform, Scroll, signal, Text, View } from "nsh";
import type { ViewProps } from "nsh";
import { currentWindow, windowState } from "nsh/desktop";
import {
  Button, Caption, Dialog, EmptyState, IconButton, Input, ListItem, Progress, Shortcut, Switch,
  Tab, Tabs, Title, toast, Tooltip as TooltipLabel,
} from "nsh-omarchy";
import { Tooltip } from "nsh/base";
import type { IconName } from "nsh-omarchy";
import {
  canGoBack, changePage, changeZoom, currentPage, currentSpread, documentError, documentTitle, fitMode, goBack,
  jumpToPage, linkRequest, loading, openDocument, openKnown, pageColors, pageLayout, pages, passwordRequest,
  pickPdf, reopenLast, resetScreenRotation, rotateClockwise, rotateCounterclockwise, rotateScreen, rotation, screenRotation,
  setPageLayout, setViewMode, shortcutsOpen, showSidebar, spreadIndexOf, spreads, viewMode, zoom,
} from "./store";
import { forget, forgetAll, recentDocuments } from "./library";
import { closeSearch, openSearch, searchOpen } from "./search";
import { Logo } from "./logo";
import { gestureEnabled, openGestureSetup, toggleGestures } from "./gestures";
import type { FitMode, PageColors, PageLayout, ViewMode } from "./types";

export const settingsOpen = signal(false);

/** What a toolbar button does, below it: above the toolbar the window ends. */
function Hint(props: { label: string; shortcut?: string }) {
  return (
    <Tooltip placement="bottom">
      <TooltipLabel label={props.label} shortcut={props.shortcut} />
    </Tooltip>
  );
}

/** The width the interface has, which is the window's height while it is turned sideways. */
function interfaceWidth() {
  const size = windowState()?.contentBounds.size ?? { width: 1200, height: 800 };
  return screenRotation() % 180 === 0 ? size.width : size.height;
}

function ToolButton(props: {
  icon: IconName;
  label: string;
  shortcut?: string;
  selected?: () => boolean;
  disabled?: () => boolean;
  onPress: () => void;
}) {
  return (
    <IconButton
      icon={props.icon} label={props.label}
      selected={props.selected?.() ?? false} disabled={props.disabled?.() ?? false}
      tooltip={<Hint label={props.label} shortcut={props.shortcut} />}
      onPress={props.onPress}
    />
  );
}

const LAYOUTS: { layout: PageLayout; label: string; shortcut: string; places: boolean[] }[] = [
  { layout: "single", label: "单页", shortcut: "mod-1", places: [true] },
  { layout: "double", label: "双页", shortcut: "mod-2", places: [true, true] },
  { layout: "cover", label: "双页（封面单独一页）", shortcut: "mod-3", places: [false, true] },
];

/** The page layouts, each drawn as the pages it shows. */
function LayoutButtons() {
  return (
    <View class="flex-row items-center">
      {LAYOUTS.map(({ layout, label, shortcut, places }) => {
        const selected = () => pageLayout() === layout;
        return (
          <View
            class={`flex-row items-center justify-center hover:bg-muted ${selected() ? "bg-muted" : ""}`}
            style={{ width: 28, height: 28, gap: 1 }}
            role="button" accessibilityLabel={label} accessibilityState={{ selected: selected() }}
            tooltip={<Hint label={label} shortcut={shortcut} />} onPress={() => setPageLayout(layout)}
          >
            {places.map((filled) => (
              <View
                class={`border ${selected() ? "border-primary" : "border-muted-foreground"}`}
                style={{ width: 8, height: 12, borderStyle: filled ? "solid" : "dashed", opacity: filled ? 1 : 0.5 }}
              />
            ))}
          </View>
        );
      })}
    </View>
  );
}

export function ReaderToolbar() {
  const hasDocument = () => pages().length > 0;
  const wide = () => interfaceWidth() >= 1000;
  const narrow = () => interfaceWidth() < 720;
  return (
    <View>
      <View
        desktop={{ windowDrag: true }}
        class="flex-row items-center gap-3 border-b border-border px-3 py-2"
        style={{ paddingLeft: platform.os === "macos" && screenRotation() === 0 ? 80 : 12 }}
      >
        <View class="flex-1 flex-row items-center gap-2" style={{ minWidth: 0 }}>
          <If when={hasDocument()}>
            <ToolButton
              icon="menu" label="显示或隐藏侧栏" shortcut="mod-t" selected={showSidebar}
              onPress={() => showSidebar.update((shown) => !shown)}
            />
          </If>
          <If when={!narrow()}>
            <Text class="flex-1 text-sm font-semibold text-foreground" style={{ numberOfLines: 1 }}>{documentTitle()}</Text>
          </If>
        </View>
        <If when={hasDocument()}>
          <View class="flex-row items-center gap-1">
            <ToolButton icon="chevron-left" label="上一页" shortcut="left" disabled={() => spreadIndexOf(currentPage()) <= 0} onPress={() => changePage(-1)} />
            <Input
              value={`${currentPage()}`} accessibilityLabel="当前页码" style={{ width: 52 }}
              onSubmit={({ value }) => jumpToPage(Number.parseInt(value, 10))}
            />
            <Caption>{`/ ${pages().length}`}</Caption>
            <ToolButton icon="chevron-right" label="下一页" shortcut="right" disabled={() => spreadIndexOf(currentPage()) >= spreads().length - 1} onPress={() => changePage(1)} />
          </View>
          <If when={!narrow()}>
            <View class="flex-row items-center gap-1">
              <ToolButton icon="minus" label="缩小" shortcut="minus" disabled={() => zoom() <= 0.5} onPress={() => changeZoom(-0.25)} />
              <View class="items-center" style={{ width: 44 }}><Caption>{`${Math.round(zoom() * 100)}%`}</Caption></View>
              <ToolButton icon="plus" label="放大" shortcut="plus" disabled={() => zoom() >= 4} onPress={() => changeZoom(0.25)} />
            </View>
          </If>
          <If when={wide()}><LayoutButtons /></If>
        </If>
        <View class={narrow() ? "flex-row items-center gap-2" : "flex-1 flex-row items-center justify-end gap-2"}>
          <If when={hasDocument()}>
            <ToolButton
              icon="search" label="搜索" shortcut="mod-f" selected={searchOpen}
              onPress={() => searchOpen() ? closeSearch() : openSearch()}
            />
          </If>
          <Button
            label={wide() ? gestureEnabled() ? "手势已开启" : "手势" : "手势"}
            accessibilityLabel={gestureEnabled() ? "关闭手势" : "开启手势"}
            variant={gestureEnabled() ? "primary" : "ghost"} selected={gestureEnabled()}
            tooltip={<Hint label={gestureEnabled() ? "关闭手势" : "开启手势"} shortcut="g" />}
            onPress={toggleGestures}
          />
          <If when={wide()} else={<ToolButton icon="folder" label="打开 PDF…" shortcut="mod-o" onPress={pickPdf} />}>
            <Button label="打开 PDF…" icon="folder" onPress={pickPdf} />
          </If>
          <ToolButton
            icon="settings" label="阅读设置" shortcut="mod-period" selected={settingsOpen}
            onPress={() => settingsOpen.update((open) => !open)}
          />
        </View>
      </View>
      <If when={hasDocument()}>
        <View
          accessibilityLabel={`第 ${currentPage()} 页，共 ${pages().length} 页`}
          class="bg-muted" style={{ height: 2 }}
        >
          <View class="bg-primary" style={{ height: 2, width: `${((currentSpread().at(-1) ?? 0) + 1) / pages().length * 100}%` }} />
        </View>
      </If>
    </View>
  );
}

function Section(props: { title: string; children?: ViewProps["children"] }) {
  return (
    <View class="gap-2 border-b border-border px-4 py-4">
      <Caption>{props.title}</Caption>
      {props.children}
    </View>
  );
}

/** The reading settings, beside the document so that every change shows at once. */
export function SettingsPanel() {
  const win = currentWindow();
  const fullScreen = () => win.state()?.mode === "fullScreen";
  return (
    <View
      class="absolute border-l border-border bg-background"
      style={{ top: 0, right: 0, bottom: 0, width: Math.min(320, interfaceWidth()) }}
    >
      <View class="flex-row items-center justify-between border-b border-border px-4 py-2">
        <Title>阅读设置</Title>
        <IconButton icon="x" label="关闭设置" onPress={() => settingsOpen.set(false)} />
      </View>
      <Scroll style={{ flex: 1, minHeight: 0 }}>
        <Section title="页面适配">
          <Tabs
            variant="segmented" accessibilityLabel="页面适配" value={fitMode()}
            onChange={({ value }) => fitMode.set(value as FitMode)}
          >
            <Tab value="auto" label="自动" />
            <Tab value="page" label="整页" />
            <Tab value="width" label="页宽" />
            <Tab value="height" label="页高" />
          </Tabs>
          <View class="flex-row items-center justify-between">
            <Text class="text-sm text-foreground">{`缩放 ${Math.round(zoom() * 100)}%`}</Text>
            <Button label="恢复 100%" size="small" disabled={zoom() === 1} onPress={() => zoom.set(1)} />
          </View>
        </Section>
        <Section title="页面排列">
          <Tabs
            variant="segmented" accessibilityLabel="页面排列" value={pageLayout()}
            onChange={({ value }) => setPageLayout(value as PageLayout)}
          >
            <Tab value="single" label="单页" />
            <Tab value="double" label="双页" />
            <Tab value="cover" label="双页 + 封面" />
          </Tabs>
          <Tabs
            variant="segmented" accessibilityLabel="翻页方式" value={viewMode()}
            onChange={({ value }) => setViewMode(value as ViewMode)}
          >
            <Tab value="single" label="逐页翻阅" />
            <Tab value="continuous" label="连续滚动" />
          </Tabs>
        </Section>
        <Section title="页面颜色">
          <Tabs
            variant="segmented" accessibilityLabel="页面颜色" value={pageColors()}
            onChange={({ value }) => pageColors.set(value as PageColors)}
          >
            <Tab value="original" label="原色" />
            <Tab value="sepia" label="纸色" />
            <Tab value="dark" label="夜间" />
          </Tabs>
        </Section>
        <Section title="窗口">
          <Switch label="侧栏" checked={showSidebar()} onChange={({ checked }) => showSidebar.set(checked)} />
          <Switch label="全屏" checked={fullScreen()} onChange={({ checked }) => win.setMode(checked ? "fullScreen" : "normal")} />
        </Section>
        <Section title={`PDF 内容旋转 · ${rotation()}°`}>
          <View class="flex-row gap-2">
            <Button label="逆时针" accessibilityLabel="PDF 逆时针旋转" size="small" onPress={rotateCounterclockwise} />
            <Button label="顺时针" accessibilityLabel="PDF 顺时针旋转" size="small" onPress={rotateClockwise} />
          </View>
        </Section>
        <Section title={`窗口与界面旋转 · ${screenRotation()}°`}>
          <View class="flex-row gap-2">
            <Button label="逆时针" accessibilityLabel="窗口逆时针旋转" size="small" onPress={() => rotateScreen(-90)} />
            <Button label="顺时针" accessibilityLabel="窗口顺时针旋转" size="small" onPress={() => rotateScreen(90)} />
            <Button label="复位" accessibilityLabel="窗口方向复位" size="small" disabled={screenRotation() === 0} onPress={resetScreenRotation} />
          </View>
          <Caption>侧放笔记本时使用，工具栏和手势方向会一起旋转。</Caption>
        </Section>
        <Section title="启动">
          <Switch label="启动时继续上次的文档" checked={reopenLast()} onChange={({ checked }) => reopenLast.set(checked)} />
        </Section>
        <If when={recentDocuments().length > 0}>
          <Section title="最近打开">
            <RecentDocuments onOpen={() => settingsOpen.set(false)} />
          </Section>
        </If>
        <View class="gap-2 px-4 py-4">
          <Button label="手势设置…" onPress={() => {
            settingsOpen.set(false);
            void openGestureSetup();
          }} />
          <Button label="键盘快捷键" variant="ghost" onPress={() => shortcutsOpen.set(true)} />
        </View>
      </Scroll>
    </View>
  );
}

/** When something was, in a few words. */
export function formatDay(time: number, now = new Date()) {
  if (time === 0)
    return "";
  const date = new Date(time);
  const midnight = (day: Date) => new Date(day.getFullYear(), day.getMonth(), day.getDate()).getTime();
  const days = Math.round((midnight(now) - midnight(date)) / 86_400_000);
  if (days === 0)
    return `今天 ${date.getHours()}:${String(date.getMinutes()).padStart(2, "0")}`;
  if (days === 1)
    return "昨天";
  const day = `${date.getMonth() + 1}月${date.getDate()}日`;
  return date.getFullYear() === now.getFullYear() ? day : `${date.getFullYear()}年${day}`;
}

function RecentDocuments(props: { onOpen?: () => void }) {
  return (
    <View>
      {recentDocuments().map((item) => (
        <ListItem accessibilityLabel={`打开 ${item.title}`} style={{ height: 48 }} onPress={() => {
          props.onOpen?.();
          void openKnown(item);
        }}>
          <View class="flex-1 gap-1" style={{ minWidth: 0 }}>
            <Text class="text-sm text-foreground" style={{ numberOfLines: 1 }}>{item.title}</Text>
            <Caption>{[`第 ${item.page} / ${item.pageCount} 页`, formatDay(item.readAt)].filter(Boolean).join(" · ")}</Caption>
          </View>
          <IconButton icon="x" size="small" label={`从最近打开中移除 ${item.title}`} onPress={() => forget(item.id)} />
        </ListItem>
      ))}
      <View class="flex-row justify-end pt-2">
        <Button label="清除阅读记录" size="small" variant="ghost" onPress={() => {
          const undo = forgetAll();
          toast({ id: "forgotten", title: "已清除阅读记录", action: { label: "撤销", onAction: undo } });
        }} />
      </View>
    </View>
  );
}

/** Asks for the password of a protected document. */
export function PasswordDialog() {
  const password = signal("");
  const close = () => {
    password.set("");
    passwordRequest.set(null);
  };
  const submit = () => {
    const request = passwordRequest();
    const value = password();
    if (!request || value === "")
      return;
    password.set("");
    void openDocument(request.source, value);
  };
  return (
    <Dialog
      title="这个 PDF 有密码保护" open={passwordRequest() !== null}
      description={passwordRequest()?.message || "输入密码后打开。密码不会被保存。"}
      onOpenChange={({ open }) => {
        if (!open)
          close();
      }}
      footer={[
        <Button label="取消" variant="ghost" onPress={close} />,
        <Button label="打开" variant="primary" disabled={password() === ""} onPress={submit} />,
      ]}
    >
      <Input
        masked autoFocus accessibilityLabel="PDF 密码" placeholder="密码" value={password()}
        invalid={passwordRequest()?.message !== ""}
        onChange={({ value }) => password.set(value)} onSubmit={submit}
      />
    </Dialog>
  );
}

/** A document can lead anywhere, so the reader sees the address first. */
export function LinkDialog() {
  return (
    <Dialog
      title="打开这个链接？" description={linkRequest()} open={linkRequest() !== ""}
      onOpenChange={({ open }) => {
        if (!open)
          linkRequest.set("");
      }}
      footer={[
        <Button label="取消" variant="ghost" onPress={() => linkRequest.set("")} />,
        <Button label="在浏览器中打开" variant="primary" onPress={() => {
          void openUrl(linkRequest());
          linkRequest.set("");
        }} />,
      ]}
    />
  );
}

export function ReaderEmpty() {
  return (
    <View class="flex-1 items-center justify-center gap-6 p-6">
      <If when={loading()}><Progress indeterminate label="正在打开 PDF" /></If>
      <If when={!loading() && documentError() !== ""}>
        <EmptyState icon="circle-alert" title="无法打开 PDF" description={documentError()}>
          <Button label="重新选择…" onPress={pickPdf} />
        </EmptyState>
      </If>
      <If when={!loading() && documentError() === ""}><StartScreen /></If>
    </View>
  );
}

function StartScreen() {
  return (
    <View class="items-center gap-6">
      <Logo size={72} />
      <View class="items-center gap-2">
        <Title>选择一个 PDF 开始阅读</Title>
        <Caption>也可以把文件拖到这里。按 G 开启手势：捏两下翻页，捏住页面拖动。</Caption>
      </View>
      {/* A button hugs the start of a column unless told otherwise. */}
      <Button
        class="self-center" label="打开 PDF…" accessibilityLabel="选择 PDF 文件" icon="folder" variant="primary"
        onPress={pickPdf}
      >
        <Shortcut keys="mod-o" />
      </Button>
      <If when={recentDocuments().length > 0}>
        <View class="gap-2" style={{ width: Math.min(420, interfaceWidth() - 48) }}>
          <Caption>最近打开</Caption>
          <RecentDocuments />
        </View>
      </If>
    </View>
  );
}

const SHORTCUTS: [title: string, rows: [keys: string, action: string][]][] = [
  ["翻页", [
    ["right", "下一页（或 PageDown）"], ["left", "上一页（或 PageUp）"],
    ["space", "向下阅读，到页尾时翻页（↓ 小幅滚动）"], ["shift-space", "向上阅读，到页首时翻页（↑ 小幅滚动）"],
    ["home", "第一页（End 为最后一页）"], ["mod-[", "回到跳转前的页面"],
  ]],
  ["查找", [
    ["mod-f", "搜索文档"], ["mod-g", "下一个结果"], ["mod-shift-g", "上一个结果"], ["mod-c", "复制选中的文字"],
  ]],
  ["显示", [
    ["f", "切换页面适配"], ["plus", "放大"], ["minus", "缩小"], ["mod-1", "单页"],
    ["mod-2", "双页"], ["mod-3", "双页，封面单独一页"], ["mod-shift-m", "逐页翻阅 / 连续滚动"], ["n", "原色 / 纸色 / 夜间"],
    ["mod-t", "显示 / 隐藏侧栏"], ["mod-shift-f", "切换全屏"],
  ]],
  ["旋转", [
    ["r", "PDF 顺时针旋转"], ["shift-r", "PDF 逆时针旋转"], ["mod-r", "窗口逆时针旋转"],
    ["mod-shift-r", "窗口顺时针旋转"], ["mod-0", "窗口方向复位"],
  ]],
  ["其他", [["mod-o", "打开 PDF"], ["g", "开启 / 关闭手势"], ["mod-period", "阅读设置"]]],
];

export function ShortcutsDialog() {
  return (
    <Dialog
      title="键盘快捷键" open={shortcutsOpen()}
      onOpenChange={({ open }) => shortcutsOpen.set(open)}
      footer={<Button label="知道了" variant="primary" onPress={() => shortcutsOpen.set(false)} />}
    >
      <Scroll style={{ maxHeight: 440 }}>
        <View class="gap-4">
          {SHORTCUTS.map(([title, rows]) => (
            <View class="gap-2">
              <Caption>{title}</Caption>
              {rows.map(([keys, action]) => (
                <View class="flex-row items-center justify-between gap-8">
                  <Text class="text-sm text-foreground">{action}</Text><Shortcut keys={keys} />
                </View>
              ))}
            </View>
          ))}
        </View>
      </Scroll>
    </Dialog>
  );
}
