import { language, LANGUAGES, languageChoice, setLanguage, t, tn, tr } from "./i18n";
import { openBackup, saveBackup } from "./backup";
import { chooseSyncFolder, endSync, sync, syncFolder } from "./sync";
import { catalogsOpen } from "./catalogs";
import { addFolder, books, Shelf, shelfOpen, toggleShelf } from "./shelf";
import { stopSpeech, toggleSpeech } from "./speech";
import { openUrl, platform, Scroll, signal, Text, View } from "nsh";
import type { ViewProps } from "nsh";
import { currentWindow, windowState } from "nsh/desktop";
import {
  Button, Caption, Dialog, EmptyState, IconButton, Input, ListItem, Progress, Select, Shortcut, Switch,
  Tab, Tabs, Title, toast, Tooltip as TooltipLabel,
} from "nsh-omarchy";
import { Tooltip } from "nsh/base";
import type { IconName } from "nsh-omarchy";
import { chooseTheme, themeChoice, THEMES } from "./themes";
import {
  canGoBack, canGoForward, pageNamed, rightToLeft, tidyLabel, changePage, changeZoom, currentPage, documentError, documentTitle, fitMode, goBack,
  closeDocument, cropBox, documentId, goForward, openDocuments, switchDocument, TABS_HEIGHT, toggleCrop, toggleCurrentBookmark,
  documentKind, FONT_SIZES, LINE_HEIGHTS, MARGINS, jumpToPage, linkRequest, loading, openDocument, openKnown, ink, pageColors, pageLayout, pages,
  passwordRequest, setTypeset, typeset, typesetting,
  pickPdf, reopenLast, resetScreenRotation, rotateClockwise, rotateCounterclockwise, rotateScreen, rotation, rustEngine, screenRotation,
  setPageLayout, setRustEngine, setViewMode, shortcutsOpen, showSidebar, showStatus, speech, spreadIndexOf, spreads, viewMode, zoom, showsText, toggleText,
  hasSource, sourceEditor,
} from "./store";
import { forget, forgetAll, recentDocuments } from "./library";
import { bookmarkOn, notes } from "./notes";
import { closeSearch, openSearch, searchOpen } from "./search";
import { TypesetSection } from "./typesetting";
import { ProgressLine } from "./status";
import { statsOpen } from "./stats";
import { Logo } from "./logo";
import { formatDay, interfaceWidth, Sideways } from "./parts";
import { GlyphButton } from "./icons";
import { record, recordingWanted } from "./recording";
import { gestureEnabled, openGestureSetup, toggleGestures } from "./gestures";
import type { FitMode, PageLayout, ViewMode } from "./types";
import { PagePapers } from "./papers";

export const settingsOpen = signal(false);

/** What a toolbar button does, below it: above the toolbar the window ends. */
function Hint(props: { label: string; shortcut?: string }) {
  return (
    <Tooltip placement="bottom">
      <TooltipLabel label={props.label} shortcut={props.shortcut} />
    </Tooltip>
  );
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

/** A thin line between the groups of the toolbar. */
function Divider() {
  return <View class="bg-border" style={{ width: 1, height: 16, marginHorizontal: 4 }} />;
}

const LAYOUTS: { layout: PageLayout; label: string; shortcut: string; places: boolean[] }[] = [
  { layout: "single", label: tr("单页"), shortcut: "mod-1", places: [true] },
  { layout: "double", label: tr("双页"), shortcut: "mod-2", places: [true, true] },
  { layout: "cover", label: tr("双页（封面单独一页）"), shortcut: "mod-3", places: [false, true] },
];

/** The page layouts, each drawn as the pages it shows. */
function LayoutButtons() {
  return (
    <View class="flex-row items-center">
      {LAYOUTS.map(({ layout, label, shortcut, places }) => {
        const selected = () => pageLayout() === layout;
        return (
          <View
            class={`flex-row items-center justify-center hover:bg-accent ${selected() ? "bg-accent" : ""}`}
            style={{ width: 28, height: 28, gap: 1 }}
            role="button" accessibilityLabel={t(label)} accessibilityState={{ selected: selected() }}
            tooltip={<Hint label={t(label)} shortcut={shortcut} />} onPress={() => setPageLayout(layout)}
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
        class="flex-row items-center gap-3 border-b border-border px-3"
        style={{ height: 44, paddingLeft: platform.os === "macos" && screenRotation() === 0 ? 80 : 12 }}
      >
        <View class="flex-1 flex-row items-center gap-2" style={{ minWidth: 0 }}>
          <If when={hasDocument()}>
            <ToolButton icon="house" label={t("书架")} shortcut="mod-b" selected={shelfOpen} onPress={toggleShelf} />
            <ToolButton
              icon="menu" label={t("显示或隐藏侧栏")} shortcut="mod-t" selected={showSidebar}
              onPress={() => showSidebar.update((shown) => !shown)}
            />
          </If>
          <If when={hasDocument() && (canGoBack() || canGoForward())}>
            <View class="flex-row items-center">
              <ToolButton icon="arrow-left" label={t("回到跳转前的页面")} shortcut="mod-[" disabled={() => !canGoBack()} onPress={goBack} />
              <ToolButton icon="arrow-right" label={t("前进到返回前的页面")} shortcut="mod-]" disabled={() => !canGoForward()} onPress={goForward} />
            </View>
          </If>
          <If when={!narrow()}>
            <Text class="flex-1 text-sm font-medium text-foreground" style={{ numberOfLines: 1 }}>{documentTitle()}</Text>
          </If>
        </View>
        <If when={hasDocument()}>
          <View class="flex-row items-center gap-1">
            <ToolButton icon="chevron-left" label={t("上一页")} shortcut="left" disabled={() => spreadIndexOf(currentPage()) <= 0} onPress={() => changePage(-1)} />
            <Input
              value={tidyLabel(currentPage()) || `${currentPage()}`} accessibilityLabel={t("当前页码")} style={{ width: 52 }}
              onSubmit={({ value }) => jumpToPage(pageNamed(value))}
            />
            <Caption>{tidyLabel(currentPage()) ? `(${currentPage()} / ${pages().length})` : `/ ${pages().length}`}</Caption>
            <ToolButton icon="chevron-right" label={t("下一页")} shortcut="right" disabled={() => spreadIndexOf(currentPage()) >= spreads().length - 1} onPress={() => changePage(1)} />
          </View>
          <If when={!narrow()}>
            <Divider />
            <View class="flex-row items-center">
              <ToolButton icon="minus" label={t("缩小")} shortcut="minus" disabled={() => zoom() <= 0.5} onPress={() => changeZoom(-0.25)} />
              <View class="items-center" style={{ width: 44 }}><Caption>{`${Math.round(zoom() * 100)}%`}</Caption></View>
              <ToolButton icon="plus" label={t("放大")} shortcut="plus" disabled={() => zoom() >= 4} onPress={() => changeZoom(0.25)} />
            </View>
          </If>
          <If when={wide()}><Divider /><LayoutButtons /></If>
        </If>
        <View class={narrow() ? "flex-row items-center gap-2" : "flex-1 flex-row items-center justify-end gap-2"}>
          <If when={hasDocument()}>
            <ToolButton
              icon="star" label={bookmarkOn(currentPage() - 1) ? t("移除本页书签") : t("为本页添加书签")} shortcut="mod-d"
              selected={() => bookmarkOn(currentPage() - 1) !== undefined} onPress={toggleCurrentBookmark}
            />
            <ToolButton
              icon="search" label={t("搜索")} shortcut="mod-f" selected={searchOpen}
              onPress={() => searchOpen() ? closeSearch() : openSearch()}
            />
          </If>
          <If when={hasDocument() && !narrow()}>
            <GlyphButton
              name="speech" label={speech() === "off" ? t("朗读") : t("停止朗读")} selected={speech() !== "off"}
              tooltip={<Hint label={speech() === "off" ? t("朗读：从选中处或本页开始") : t("停止朗读")} shortcut="s" />}
              onPress={() => speech() === "off" ? toggleSpeech() : stopSpeech()}
            />
          </If>
          <If when={hasDocument()}><Divider /></If>
          <GlyphButton
            name="hand" label={gestureEnabled() ? t("关闭手势") : t("开启手势")} selected={gestureEnabled()}
            tooltip={<Hint label={gestureEnabled() ? t("关闭手势") : t("开启手势：捏两下翻页")} shortcut="g" />}
            onPress={toggleGestures}
          />
          <If when={gestureEnabled()}>
            <GlyphButton
              name={recordingWanted() ? "recording" : "record"} selected={recordingWanted()}
              label={recordingWanted() ? t("停止录制摄像头画面") : t("录制摄像头画面")}
              tooltip={<Hint label={recordingWanted() ? t("停止录制") : t("录制摄像头画面：只存在这台电脑上，用来改进手势识别")} />}
              onPress={() => {
                const stopping = recordingWanted();
                record(!stopping);
                if (stopping)
                  toast({ id: "recorded", title: t("录像已保存在这台电脑上"), description: t("可在手势设置中查看位置或删除。") });
              }}
            />
          </If>
          <Divider />
          <ToolButton icon="folder" label={t("打开文件…")} shortcut="mod-o" onPress={pickPdf} />
          <ToolButton
            icon="settings" label={t("阅读设置")} shortcut="mod-period" selected={settingsOpen}
            onPress={() => settingsOpen.update((open) => !open)}
          />
        </View>
      </View>
      <If when={hasDocument()}><ProgressLine /></If>
    </View>
  );
}

/** The open documents, once there is more than one. */
export function DocumentTabs() {
  return (
    <If when={openDocuments().length > 1}>
      <Scroll horizontal testID="document-tabs" class="border-b border-border bg-background" style={{ flexGrow: 0 }} contentClass="flex-row px-2 gap-1">
        {openDocuments().map((item) => {
          const shown = () => item.id === documentId();
          return (
            <View
              role="tab" accessibilityLabel={t("标签页：{0}", item.title)} accessibilityState={{ selected: shown() }}
              class={`flex-row items-center gap-1 pl-3 pr-1 ${shown() ? "bg-accent" : "hover:bg-accent/50"}`}
              style={{ height: TABS_HEIGHT - 9, marginVertical: 4, maxWidth: 240 }} onPress={() => switchDocument(item.id)}
            >
              <Text
                class={`text-xs ${shown() ? "font-medium text-foreground" : "text-muted-foreground"}`}
                style={{ numberOfLines: 1, flexShrink: 1 }}
              >
                {item.title}
              </Text>
              <View style={{ opacity: shown() ? 1 : 0.6 }}>
                <IconButton icon="x" label={t("关闭 {0}", item.title)} size="small" onPress={() => closeDocument(item.id)} />
              </View>
            </View>
          );
        })}
      </Scroll>
    </If>
  );
}

export function Section(props: { title: string; children?: ViewProps["children"] }) {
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
      style={{ top: 0, right: 0, bottom: 0, width: Math.min(340, interfaceWidth()) }}
    >
      <View class="flex-row items-center justify-between border-b border-border px-4 py-2">
        <Title>{t("阅读设置")}</Title>
        <IconButton icon="x" label={t("关闭设置")} onPress={() => settingsOpen.set(false)} />
      </View>
      <Scroll style={{ flex: 1, minHeight: 0 }}>
        <Section title={t("外观")}>
          <Select
            accessibilityLabel={t("主题")} value={themeChoice()} onChange={({ value }) => chooseTheme(value)}
            items={[
              { value: "system", label: t("主题：跟随系统") },
              ...THEMES.map(({ id, name }) => ({ value: id, label: t(name) })),
              { value: "omarchy", label: t("Omarchy 系统主题") },
            ]}
          />
          <Select
            accessibilityLabel={t("语言")} value={languageChoice()} onChange={({ value }) => setLanguage(value)}
            items={[
              // Its own name beside the system's choice, so that it is found in a language one cannot read.
              { value: "auto", label: `${t("语言：跟随系统")} (${LANGUAGES.find(({ code }) => code === language())?.name ?? ""})` },
              ...LANGUAGES.map(({ code, name }) => ({ value: code, label: name })),
            ]}
          />
        </Section>
        <If when={showsText() || documentKind() === "pdf" && pages().length > 0}>
          <Section title={t("文字版")}>
            <Switch label={t("重排文字，像电子书一样阅读")} checked={showsText()} onChange={() => void toggleText()} />
            <Caption>{t("可以调整字号和字体，适合小窗口。批注和书签与原版页面分开保存。")}</Caption>
          </Section>
        </If>
        <If when={documentKind() === "book"}><TypesetSection /></If>
        <Section title={t("页面适配")}>
          <Sideways>
            <Tabs
              variant="segmented" accessibilityLabel={t("页面适配")} value={fitMode()}
              onChange={({ value }) => fitMode.set(value as FitMode)}
            >
              <Tab value="auto" label={t("自动")} />
              <Tab value="page" label={t("整页")} />
              <Tab value="width" label={t("页宽")} />
              <Tab value="height" label={t("页高")} />
            </Tabs>
          </Sideways>
          <Switch
            label={t("裁掉白边")} checked={notes().crop} disabled={pages().length === 0}
            onChange={({ checked }) => {
              if (checked !== notes().crop)
                toggleCrop();
            }}
          />
          <If when={notes().crop && cropBox() !== null}>
            <Caption>{t("只对这份文档生效，文字会更大。")}</Caption>
          </If>
          <View class="flex-row items-center justify-between">
            <Text class="text-sm text-foreground">{t("缩放 {0}%", Math.round(zoom() * 100))}</Text>
            <Button label={t("恢复 100%")} size="small" disabled={zoom() === 1} onPress={() => zoom.set(1)} />
          </View>
        </Section>
        <Section title={t("页面排列")}>
          <Sideways>
            <Tabs
              variant="segmented" accessibilityLabel={t("页面排列")} value={pageLayout()}
              onChange={({ value }) => setPageLayout(value as PageLayout)}
            >
              <Tab value="single" label={t("单页")} />
              <Tab value="double" label={t("双页")} />
              <Tab value="cover" label={t("双页 + 封面")} />
            </Tabs>
          </Sideways>
          <Sideways>
            <Tabs
              variant="segmented" accessibilityLabel={t("翻页方式")} value={viewMode()}
              onChange={({ value }) => setViewMode(value as ViewMode)}
            >
              <Tab value="single" label={t("逐页翻阅")} />
              <Tab value="continuous" label={t("连续滚动")} />
            </Tabs>
          </Sideways>
          <Switch label={t("从右往左翻页")} checked={rightToLeft()} onChange={({ checked }) => rightToLeft.set(checked)} />
        </Section>
        <Section title={t("页面颜色")}>
          <PagePapers />
          <If when={documentKind() === "pdf"}>
            <Caption>{t("加深文字，让发灰的扫描件更清楚")}</Caption>
            <Sideways>
              <Tabs variant="segmented" accessibilityLabel={t("加深文字")} value={`${ink()}`} onChange={({ value }) => ink.set(Number(value))}>
                <Tab value="0" label={t("不加深")} />
                <Tab value="1" label={t("轻")} />
                <Tab value="2" label={t("中")} />
                <Tab value="3" label={t("强")} />
              </Tabs>
            </Sideways>
          </If>
        </Section>
        <Section title={t("窗口")}>
          <Switch label={t("侧栏")} checked={showSidebar()} onChange={({ checked }) => showSidebar.set(checked)} />
          <Switch label={t("状态栏：章节和剩余时间")} checked={showStatus()} onChange={({ checked }) => showStatus.set(checked)} />
          <Switch label={t("全屏")} checked={fullScreen()} onChange={({ checked }) => win.setMode(checked ? "fullScreen" : "normal")} />
        </Section>
        <Section title={t("页面旋转 · {0}°", rotation())}>
          <View class="flex-row gap-2">
            <Button label={t("逆时针")} accessibilityLabel={t("页面逆时针旋转")} size="small" onPress={rotateCounterclockwise} />
            <Button label={t("顺时针")} accessibilityLabel={t("页面顺时针旋转")} size="small" onPress={rotateClockwise} />
          </View>
        </Section>
        <Section title={t("窗口与界面旋转 · {0}°", screenRotation())}>
          <View class="flex-row gap-2">
            <Button label={t("逆时针")} accessibilityLabel={t("窗口逆时针旋转")} size="small" onPress={() => rotateScreen(-90)} />
            <Button label={t("顺时针")} accessibilityLabel={t("窗口顺时针旋转")} size="small" onPress={() => rotateScreen(90)} />
            <Button label={t("复位")} accessibilityLabel={t("窗口方向复位")} size="small" disabled={screenRotation() === 0} onPress={resetScreenRotation} />
          </View>
          <Caption>{t("侧放笔记本时使用，工具栏和手势方向会一起旋转。")}</Caption>
        </Section>
        <Section title={t("启动")}>
          <Switch label={t("启动时继续上次的文档")} checked={reopenLast()} onChange={({ checked }) => reopenLast.set(checked)} />
        </Section>
        <If when={hasSource()}>
          <Section title={t("LaTeX 源文件")}>
            <Input
              accessibilityLabel={t("编辑器命令")} placeholder={t("自动寻找编辑器")} value={sourceEditor()}
              onChange={({ value }) => sourceEditor.set(value)}
            />
            <Caption>{t("在页面上点右键可以打开对应的源文件。命令里的 {file} 和 {line} 会换成文件和行号，例如 code -g {file}:{line}。")}</Caption>
          </Section>
        </If>
        <Section title={t("PDF 引擎")}>
          <Switch label={t("使用 pdfium-rs（实验性）")} checked={rustEngine()} onChange={({ checked }) => setRustEngine(checked)} />
          <Caption>{t("用 Rust 重写的 PDFium。表单和它画不了的页面仍由 PDFium 显示。")}</Caption>
        </Section>
        <Section title={t("阅读记录")}>
          <View class="flex-row gap-2">
            <Button label={t("备份…")} accessibilityLabel={t("备份阅读记录")} size="small" onPress={() => void saveBackup()} />
            <Button label={t("恢复…")} accessibilityLabel={t("恢复阅读记录")} size="small" onPress={() => void openBackup()} />
          </View>
          <Caption>{t("进度、笔记、统计和书架存成一个文件，可以带到另一台电脑。恢复时只会并入，不会删掉现有的记录。")}</Caption>
        </Section>
        <Section title={t("多台电脑同步")}>
          <If when={syncFolder() !== ""} else={<Button class="self-start" label={t("选择同步文件夹…")} icon="folder" size="small" onPress={() => void chooseSyncFolder()} />}>
            <Text class="text-sm text-foreground" style={{ numberOfLines: 2 }}>{syncFolder()}</Text>
            <View class="flex-row gap-2">
              <Button label={t("立即同步")} size="small" onPress={() => void sync(true)} />
              <Button label={t("停止同步")} size="small" variant="ghost" onPress={endSync} />
            </View>
          </If>
          <Caption>{t("进度、笔记、生词和阅读时间会写进这个文件夹。在每台电脑上选同一个由网盘或 Syncthing 同步的文件夹，记录就会合到一起。书本身不会放进去。")}</Caption>
        </Section>
        <If when={recentDocuments().length > 0}>
          <Section title={t("最近打开")}>
            <RecentDocuments onOpen={() => settingsOpen.set(false)} />
          </Section>
        </If>
        <View class="gap-2 px-4 py-4">
          <Button label={t("手势设置…")} onPress={() => {
            settingsOpen.set(false);
            void openGestureSetup();
          }} />
          <Button label={t("阅读统计")} variant="ghost" onPress={() => statsOpen.set(true)} />
          <Button label={t("键盘快捷键")} variant="ghost" onPress={() => shortcutsOpen.set(true)} />
        </View>
      </Scroll>
    </View>
  );
}

function RecentDocuments(props: { onOpen?: () => void }) {
  return (
    <View>
      {recentDocuments().map((item) => (
        <ListItem accessibilityLabel={t("打开 {0}", item.title)} style={{ height: 52 }} onPress={() => {
          props.onOpen?.();
          void openKnown(item);
        }}>
          <View class="flex-1 gap-1" style={{ minWidth: 0 }}>
            <Text class="text-sm text-foreground" style={{ numberOfLines: 1 }}>{item.title}</Text>
            <View class="flex-row items-center gap-2">
              {/* How far the reading has come, as the line below the toolbar tells it. */}
              <View class="bg-accent" style={{ width: 48, height: 2 }}>
                <View class="bg-primary" style={{ height: 2, width: `${Math.min(100, item.page / Math.max(1, item.pageCount) * 100)}%` }} />
              </View>
              <Caption>{[t("第 {0} / {1} 页", item.page, item.pageCount), formatDay(item.readAt)].filter(Boolean).join(" · ")}</Caption>
            </View>
          </View>
          <IconButton icon="x" size="small" label={t("从最近打开中移除 {0}", item.title)} onPress={() => forget(item.id)} />
        </ListItem>
      ))}
      <View class="flex-row justify-end pt-2">
        <Button label={t("清除阅读记录")} size="small" variant="ghost" onPress={() => {
          const undo = forgetAll();
          toast({ id: "forgotten", title: t("已清除阅读记录"), action: { label: t("撤销"), onAction: undo } });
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
      title={t("这个 PDF 有密码保护")} open={passwordRequest() !== null}
      description={passwordRequest()?.message || t("输入密码后打开。密码不会被保存。")}
      onOpenChange={({ open }) => {
        if (!open)
          close();
      }}
      footer={[
        <Button label={t("取消")} variant="ghost" onPress={close} />,
        <Button label={t("打开")} variant="primary" disabled={password() === ""} onPress={submit} />,
      ]}
    >
      <Input
        masked autoFocus accessibilityLabel={t("PDF 密码")} placeholder={t("密码")} value={password()}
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
      title={t("打开这个链接？")} description={linkRequest()} open={linkRequest() !== ""}
      onOpenChange={({ open }) => {
        if (!open)
          linkRequest.set("");
      }}
      footer={[
        <Button label={t("取消")} variant="ghost" onPress={() => linkRequest.set("")} />,
        <Button label={t("在浏览器中打开")} variant="primary" onPress={() => {
          void openUrl(linkRequest());
          linkRequest.set("");
        }} />,
      ]}
    />
  );
}

export function ReaderEmpty() {
  return (
    <If when={!loading() && documentError() === "" && (books().length > 0 || catalogsOpen())} else={<NoDocument />}><Shelf /></If>
  );
}

function NoDocument() {
  return (
    <View class="flex-1 items-center justify-center gap-6 p-6">
      <If when={loading()}><Progress indeterminate label={t("正在打开")} /></If>
      <If when={!loading() && documentError() !== ""}>
        <EmptyState icon="circle-alert" title={t("无法打开文件")} description={tn(documentError())}>
          <Button label={t("重新选择…")} onPress={pickPdf} />
        </EmptyState>
      </If>
      <If when={!loading() && documentError() === ""}><StartScreen /></If>
    </View>
  );
}

function StartScreen() {
  return (
    <View class="items-center gap-8">
      <Logo size={88} />
      <View class="items-center gap-2">
        <Title>{t("选择一本书或一份文档开始阅读")}</Title>
        <Caption>{t("支持 PDF、EPUB、MOBI、FB2、Word、ODT、网页、Markdown、TXT 和 CBZ 漫画。把文件拖到这里也可以。")}</Caption>
        <Caption>{t("按 G 开启手势，捏两下就能翻页。")}</Caption>
      </View>
      {/* A button hugs the start of a column unless told otherwise. */}
      <Button
        class="self-center" label={t("打开文件…")} accessibilityLabel={t("选择文件")} icon="folder" variant="primary"
        onPress={pickPdf}
      >
        <Shortcut keys="mod-o" />
      </Button>
      <Button class="self-center" label={t("添加放书的文件夹…")} variant="ghost" onPress={() => void addFolder()} />
      <Button class="self-center" label={t("从网上的书库找书…")} variant="ghost" onPress={() => catalogsOpen.set(true)} />
    </View>
  );
}

const SHORTCUTS: [title: string, rows: [keys: string, action: string][]][] = [
  [tr("翻页"), [
    ["right", tr("下一页（或 PageDown）")], ["left", tr("上一页（或 PageUp）")],
    ["space", tr("向下阅读，到页尾时翻页（↓ 小幅滚动）")], ["shift-space", tr("向上阅读，到页首时翻页（↑ 小幅滚动）")],
    ["home", tr("第一页（End 为最后一页）")], ["mod-[", tr("回到跳转前的页面")], ["mod-]", tr("再前进到返回前的页面")],
    ["mod-pagedown", tr("下一章（Ctrl+PageUp 为上一章）")], ["mod-d", tr("为本页添加或移除书签")],
    ["l", tr("用键盘打开链接")], ["s", tr("朗读、暂停和继续（空格也可暂停）")],
    ["a", tr("自动滚动和翻页（空格暂停，+ 和 − 调速度）")], ["u", tr("阅读尺（↑ ↓ 移动，Shift+U 换高度）")],
    ["f5", tr("演示：全屏只显示页面")], ["i", tr("文档信息")],
    ["m", tr("记下位置，再按一个字母（按 ' 和字母回来）")],
  ]],
  [tr("查找"), [
    ["mod-f", tr("搜索文档")], ["mod-g", tr("下一个结果")], ["mod-shift-g", tr("上一个结果")], ["mod-c", tr("复制选中的文字")],
    ["mod-a", tr("选中本页全部文字")], ["h", tr("高亮选中的文字")],
    ["o", tr("所有页面一览")],
    ["b", tr("在旁边对照本页")],
    ["w", tr("在页面上手写")], ["e", tr("在页面上贴便签")],
    ["x", tr("截取页面的一部分，复制成图片")],
    ["t", tr("把 PDF 的文字重排，或回到原版页面")],
  ]],
  [tr("显示"), [
    ["f", tr("切换页面适配")], ["c", tr("裁掉或恢复白边")], ["plus", tr("放大")], ["minus", tr("缩小")], ["mod-1", tr("单页")],
    ["mod-2", tr("双页")], ["mod-3", tr("双页，封面单独一页")], ["mod-shift-m", tr("逐页翻阅 / 连续滚动")], ["n", tr("原色 / 纸色 / 夜间")],
    ["mod-t", tr("显示 / 隐藏侧栏")], ["mod-shift-f", tr("切换全屏")],
  ]],
  [tr("旋转"), [
    ["r", tr("PDF 顺时针旋转")], ["shift-r", tr("PDF 逆时针旋转")], ["mod-r", tr("窗口逆时针旋转")],
    ["mod-shift-r", tr("窗口顺时针旋转")], ["mod-0", tr("窗口方向复位")],
  ]],
  [tr("其他"), [["mod-k", tr("命令面板：命令、章节、文档和页码")], ["mod-b", tr("书架")], ["d", tr("查词")], ["mod-o", tr("打开文件")], ["mod-p", tr("打印")], ["mod-w", tr("关闭当前标签页")], ["ctrl-tab", tr("下一个标签页（加 Shift 为上一个）")], ["g", tr("开启 / 关闭手势")], ["mod-period", tr("阅读设置")]]],
];

export function ShortcutsDialog() {
  return (
    <Dialog
      title={t("键盘快捷键")} open={shortcutsOpen()}
      onOpenChange={({ open }) => shortcutsOpen.set(open)}
      footer={<Button label={t("知道了")} variant="primary" onPress={() => shortcutsOpen.set(false)} />}
    >
      <Scroll style={{ maxHeight: 440 }}>
        <View class="gap-4">
          {SHORTCUTS.map(([title, rows]) => (
            <View class="gap-2">
              <Caption>{t(title)}</Caption>
              {rows.map(([keys, action]) => (
                <View class="flex-row items-center justify-between gap-8">
                  <Text class="text-sm text-foreground">{t(action)}</Text><Shortcut keys={keys} />
                </View>
              ))}
            </View>
          ))}
        </View>
      </Scroll>
    </Dialog>
  );
}
