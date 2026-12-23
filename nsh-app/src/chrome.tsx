import { Scroll, signal, Text, View } from "nsh";
import { currentWindow, windowState } from "nsh/desktop";
import {
  Body, Button, Caption, Dialog, EmptyState, IconButton, Input,
  Progress, Shortcut,
} from "nsh-omarchy";
import {
  changePage, changeZoom, currentPage, cycleFitMode, documentError, documentTitle, fitMode,
  goToPage, loading, pages, pickPdf, resetScreenRotation, rotateClockwise,
  rotateCounterclockwise, rotateScreen, rotation, screenRotation, viewMode,
  shortcutsOpen, showSidebar, zoom,
} from "./store";
import { openGestureSetup } from "./gestures";

export const commandsOpen = signal(false);

function CommandItem(props: { label: string; onSelect: () => void; icon?: "folder" | "settings" }) {
  return <Button label={props.label} icon={props.icon} variant="ghost" onPress={props.onSelect} />;
}

export function CommandsPage() {
  const win = currentWindow();
  const item = (label: string, action: () => void, icon?: "folder" | "settings") => (
    <CommandItem label={label} icon={icon} onSelect={() => {
      action();
      commandsOpen.set(false);
    }} />
  );
  return (
    <View class="flex-1 gap-4 bg-background p-6">
      <View class="flex-row items-center justify-between">
        <Body>阅读设置</Body>
        <Button label="返回阅读" onPress={() => commandsOpen.set(false)} />
      </View>
      <Scroll style={{ flex: 1 }}>
        <View class="w-72 gap-2 self-center">
          {item("打开 PDF…", pickPdf, "folder")}
          {item("手势设置…", openGestureSetup, "settings")}
          {item("放大", () => changeZoom(0.25))}
          {item("缩小", () => changeZoom(-0.25))}
          {item(fitMode() === "auto" ? "适应页宽" : fitMode() === "width" ? "适应页高" : fitMode() === "height" ? "适应整页" : "自动适配", cycleFitMode)}
          {item("适应页高", () => fitMode.set("height"))}
          {item("适应整页", () => fitMode.set("page"))}
          {item("自动适配", () => fitMode.set("auto"))}
          {item("PDF 顺时针旋转", rotateClockwise)}
          {item("PDF 逆时针旋转", rotateCounterclockwise)}
          {item("窗口与界面逆时针旋转 90°", () => rotateScreen(-90))}
          {item("窗口与界面复位", resetScreenRotation)}
          {item(viewMode() === "continuous" ? "单页阅读" : "连续滚动", () => viewMode.update((mode) => mode === "continuous" ? "single" : "continuous"))}
          {item(showSidebar() ? "隐藏页面预览" : "显示页面预览", () => showSidebar.update((shown) => !shown))}
          {item("键盘快捷键", () => shortcutsOpen.set(true))}
          {item(win.state()?.mode === "fullScreen" ? "退出全屏" : "全屏", () => win.setMode(win.state()?.mode === "fullScreen" ? "normal" : "fullScreen"))}
        </View>
      </Scroll>
    </View>
  );
}

export function ReaderToolbar() {
  const compact = () => screenRotation() !== 0 || (windowState()?.contentBounds.size.width ?? 1200) < 1100;
  const tiny = () => screenRotation() !== 0 || (windowState()?.contentBounds.size.width ?? 1200) < 820;
  return (
    <View desktop={{ windowDrag: true }} class="flex-row items-center gap-2 border-b border-border px-3 py-2">
      <If when={!tiny()}>
        <Text class="font-semibold text-foreground">{documentTitle()}</Text>
      </If>
      <View class="flex-1 flex-row items-center justify-end gap-2">
        <IconButton
          icon="menu" label="显示或隐藏缩略图" selected={showSidebar()}
          onPress={() => showSidebar.update((shown) => !shown)}
        />
        <View class="flex-row items-center gap-1">
          <IconButton icon="chevron-left" label="上一页" disabled={currentPage() <= 1} onPress={() => changePage(-1)} />
          <Input
            value={`${currentPage()}`} accessibilityLabel="当前页码"
            style={{ width: 60 }}
            onChange={({ value }) => {
              const page = Number(value);
              if (Number.isFinite(page) && page >= 1)
                goToPage(page);
            }}
            onSubmit={({ value }) => goToPage(Number(value))}
          />
          <Caption>{`${currentPage()} / ${pages().length}`}</Caption>
          <IconButton icon="chevron-right" label="下一页" disabled={currentPage() >= pages().length} onPress={() => changePage(1)} />
        </View>
        <If when={!tiny()}>
          <View class="flex-row items-center gap-1">
            <IconButton icon="minus" label="缩小" onPress={() => changeZoom(-0.25)} />
            <Caption>{`${Math.round(zoom() * 100)}%`}</Caption>
            <IconButton icon="plus" label="放大" onPress={() => changeZoom(0.25)} />
          </View>
        </If>
        <If when={!compact()}>
          <Button
            label={fitMode() === "auto" ? "适应页宽" : fitMode() === "width" ? "适应页高" : fitMode() === "height" ? "适应整页" : "自动适配"} variant="ghost"
            onPress={cycleFitMode}
          />
          <Button label="逆时针" variant="ghost" onPress={rotateCounterclockwise} />
          <Button label={`旋转 ${rotation()}°`} variant="ghost" onPress={rotateClockwise} />
          <Button label={`界面 ${screenRotation()}°`} variant="ghost" onPress={() => rotateScreen(90)} />
        </If>
        <If when={!tiny()}>
          <Button label="手势设置…" icon="settings" variant="ghost" onPress={openGestureSetup} />
        </If>
        <IconButton icon="ellipsis-vertical" label="更多操作" onPress={() => commandsOpen.set(true)} />
        <If when={!tiny()}>
          <Button label="打开 PDF…" icon="folder" variant="primary" onPress={pickPdf} />
        </If>
      </View>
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
      description="支持连续滚动、页面旋转和本地手势翻页"
    >
      <Button label="打开 PDF…" icon="folder" variant="primary" onPress={pickPdf} />
    </EmptyState>
  );
}

export function ShortcutsDialog() {
  const rows = [
    ["mod-o", "打开 PDF"], ["space", "下一页"], ["shift-space", "上一页"],
    ["down", "下一页（↓ 或 →）"], ["up", "上一页（↑ 或 ←）"],
    ["pagedown", "下一页（PageUp 为上一页）"], ["home", "第一页（End 为最后一页）"],
    ["r", "顺时针旋转"], ["shift-r", "逆时针旋转"], ["f", "适应整页 / 页宽"],
    ["plus", "放大"], ["minus", "缩小"], ["g", "手势设置"], ["mod-period", "阅读设置"],
    ["mod-r", "窗口逆时针旋转（顶部到左侧）"], ["mod-shift-r", "窗口顺时针旋转"], ["mod-0", "窗口方向复位"],
    ["mod-shift-m", "单页 / 连续滚动"], ["mod-t", "显示 / 隐藏页面预览"], ["mod-f", "切换全屏"],
  ];
  return (
    <Dialog
      title="键盘快捷键" open={shortcutsOpen()}
      onOpenChange={({ open }) => shortcutsOpen.set(open)}
      footer={<Button label="知道了" variant="primary" onPress={() => shortcutsOpen.set(false)} />}
    >
      <View class="gap-3">
        {rows.map(([keys, action]) => (
          <View class="flex-row items-center justify-between gap-8">
            <Body>{action}</Body><Shortcut keys={keys} />
          </View>
        ))}
      </View>
    </Dialog>
  );
}
