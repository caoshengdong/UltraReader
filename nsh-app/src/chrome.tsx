import { platform, Scroll, signal, Text, View } from "nsh";
import type { ViewProps } from "nsh";
import { currentWindow, windowState } from "nsh/desktop";
import {
  Button, Caption, Dialog, EmptyState, IconButton, Input, Progress, Shortcut, Switch,
  Tab, Tabs, Title, Tooltip,
} from "nsh-omarchy";
import type { IconName } from "nsh-omarchy";
import {
  changePage, changeZoom, currentPage, documentError, documentTitle, fitMode, goToPage, loading,
  pages, pickPdf, resetScreenRotation, rotateClockwise, rotateCounterclockwise, rotateScreen,
  rotation, screenRotation, shortcutsOpen, showSidebar, viewMode, zoom,
} from "./store";
import { gestureEnabled, openGestureSetup, toggleGestures } from "./gestures";
import type { FitMode, ViewMode } from "./types";

export const settingsOpen = signal(false);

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
      tooltip={<Tooltip label={props.label} shortcut={props.shortcut} />}
      onPress={props.onPress}
    />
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
              icon="menu" label="显示或隐藏缩略图" shortcut="mod-t" selected={showSidebar}
              onPress={() => showSidebar.update((shown) => !shown)}
            />
          </If>
          <If when={!narrow()}>
            <Text class="flex-1 text-sm font-semibold text-foreground" style={{ numberOfLines: 1 }}>{documentTitle()}</Text>
          </If>
        </View>
        <If when={hasDocument()}>
          <View class="flex-row items-center gap-1">
            <ToolButton icon="chevron-left" label="上一页" shortcut="up" disabled={() => currentPage() <= 1} onPress={() => changePage(-1)} />
            <Input
              value={`${currentPage()}`} accessibilityLabel="当前页码" style={{ width: 52 }}
              onSubmit={({ value }) => goToPage(Number.parseInt(value, 10))}
            />
            <Caption>{`/ ${pages().length}`}</Caption>
            <ToolButton icon="chevron-right" label="下一页" shortcut="down" disabled={() => currentPage() >= pages().length} onPress={() => changePage(1)} />
          </View>
          <If when={!narrow()}>
            <View class="flex-row items-center gap-1">
              <ToolButton icon="minus" label="缩小" shortcut="minus" disabled={() => zoom() <= 0.5} onPress={() => changeZoom(-0.25)} />
              <View class="items-center" style={{ width: 44 }}><Caption>{`${Math.round(zoom() * 100)}%`}</Caption></View>
              <ToolButton icon="plus" label="放大" shortcut="plus" disabled={() => zoom() >= 4} onPress={() => changeZoom(0.25)} />
            </View>
          </If>
        </If>
        <View class={narrow() ? "flex-row items-center gap-2" : "flex-1 flex-row items-center justify-end gap-2"}>
          <Button
            label={wide() ? gestureEnabled() ? "手势已开启" : "手势" : "手势"}
            accessibilityLabel={gestureEnabled() ? "关闭手势" : "开启手势"}
            variant={gestureEnabled() ? "primary" : "ghost"} selected={gestureEnabled()}
            tooltip={<Tooltip label={gestureEnabled() ? "关闭手势" : "开启手势"} shortcut="g" />}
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
          <View class="bg-primary" style={{ height: 2, width: `${currentPage() / pages().length * 100}%` }} />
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
        <Section title="阅读方式">
          <Tabs
            variant="segmented" accessibilityLabel="阅读方式" value={viewMode()}
            onChange={({ value }) => viewMode.set(value as ViewMode)}
          >
            <Tab value="single" label="单页阅读" />
            <Tab value="continuous" label="连续滚动" />
          </Tabs>
          <Switch label="页面缩略图" checked={showSidebar()} onChange={({ checked }) => showSidebar.set(checked)} />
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

export function ReaderEmpty() {
  if (loading())
    return <View class="flex-1 items-center justify-center gap-4"><Progress indeterminate label="正在打开 PDF" /></View>;
  if (documentError())
    return <EmptyState icon="circle-alert" title="无法打开 PDF" description={documentError()}><Button label="重新选择…" onPress={pickPdf} /></EmptyState>;
  return (
    <EmptyState
      icon="file" title="选择一个 PDF 开始阅读"
      description="按 G 开启手势：捏两下翻页，捏住页面拖动，或用食指指示重点"
    >
      <Button label="打开 PDF…" accessibilityLabel="选择 PDF 文件" icon="folder" variant="primary" onPress={pickPdf}>
        <Shortcut keys="mod-o" />
      </Button>
    </EmptyState>
  );
}

const SHORTCUTS: [title: string, rows: [keys: string, action: string][]][] = [
  ["翻页", [
    ["space", "下一页（或 ↓ → PageDown）"], ["shift-space", "上一页（或 ↑ ← PageUp）"],
    ["home", "第一页（End 为最后一页）"],
  ]],
  ["显示", [
    ["f", "切换页面适配"], ["plus", "放大"], ["minus", "缩小"], ["mod-shift-m", "单页 / 连续滚动"],
    ["mod-t", "显示 / 隐藏缩略图"], ["mod-f", "切换全屏"],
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
