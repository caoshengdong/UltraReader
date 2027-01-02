import { t, tn, tr } from "./i18n";
import { catalogsOpen } from "./catalogs";
import { addFolder, books, shelfOpen, toggleShelf } from "./shelf";
import { Shelf } from "./bookshelf";
import { stopSpeech, toggleSpeech } from "./speech";
import { effect, openUrl, Scroll, signal, Text, View } from "nsh";
import type { ViewRef } from "nsh";
import {
  Button, Caption, Dialog, EmptyState, IconButton, Input, Progress, Shortcut, Title, toast, Tooltip as TooltipLabel,
} from "nsh-omarchy";
import { Tooltip } from "nsh/base";
import type { IconName } from "nsh-omarchy";
import {
  canGoBack, canGoForward, pageNamed, tidyLabel, changePage, changeZoom, currentPage, documentError, documentTitle,
  goBack, closeDocument, documentId, goForward, openDocuments, switchDocument, TABS_HEIGHT, toggleCurrentBookmark,
  documentKind, jumpToPage, linkRequest, loading, openDocument, pageLayout, pages, passwordRequest, refusePassword,
  pickPdf, setPageLayout, showSidebar, speech, spreadIndexOf, spreads, zoom, barsShown, pageIsGround,
} from "./store";
import { bookmarkOn } from "./notes";
import { closeSearch, openSearch, searchOpen } from "./search";
import { ProgressLine } from "./status";
import { Logo } from "./logo";
import { interfaceWidth, TOP_BAR_HEIGHT, WindowButtonsSpace } from "./parts";
import { GlyphButton } from "./icons";
import { knowledgeOpen } from "./knowledge";
import { toggleKnowledge } from "./knowledge-page";
import { appearanceOpen } from "./appearance";
import { record, recordingWanted } from "./recording";
import { gestureEnabled, toggleGestures } from "./gestures";
import type { PageLayout } from "./types";
import { hintNow } from "./keys";
import { settingsOpen, toggleSettings } from "./settings-open";

/** What a toolbar button does, below it: above the toolbar the window ends. */
function Hint(props: { label: string; shortcut?: string }) {
  return (
    <Tooltip placement="bottom">
      <TooltipLabel label={props.label} shortcut={hintNow(props.shortcut)} />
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
            class={`flex-row items-center justify-center rounded-md hover:bg-foreground/10 ${selected() ? "bg-foreground/10" : ""}`}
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
  // A book needs no more than its place: how large and how many pages are chosen in the card for its look.
  const isBook = () => documentKind() === "book";
  return (
    <View style={{ opacity: barsShown() ? 1 : 0, transitionProperty: "opacity", transitionDuration: 220 }} testID="toolbar">
      <View
        desktop={{ windowDrag: true }}
        class={`flex-row items-center gap-3 border-b px-3 ${pageIsGround() ? "border-transparent" : "border-border"}`}
        style={{ height: TOP_BAR_HEIGHT }}
      >
        <View class="flex-1 flex-row items-center gap-2" style={{ minWidth: 0 }}>
          <WindowButtonsSpace side="left" />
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
          <If when={!narrow() && !isBook()}>
            <Divider />
            <View class="flex-row items-center">
              <ToolButton icon="minus" label={t("缩小")} shortcut="minus" disabled={() => zoom() <= 0.5} onPress={() => changeZoom(-0.25)} />
              <View class="items-center" style={{ width: 44 }}><Caption>{`${Math.round(zoom() * 100)}%`}</Caption></View>
              <ToolButton icon="plus" label={t("放大")} shortcut="plus" disabled={() => zoom() >= 4} onPress={() => changeZoom(0.25)} />
            </View>
          </If>
          <If when={wide() && !isBook()}><Divider /><LayoutButtons /></If>
        </If>
        <View class="flex-1 flex-row items-center justify-end gap-2">
          <If when={hasDocument()}>
            <GlyphButton
              name="letters" testID="look" label={t("主题与版式")} selected={appearanceOpen()} tooltip={appearanceOpen() ? undefined : <Hint label={t("主题与版式")} />}
              onPress={() => appearanceOpen.update((open) => !open)}
            />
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
          <If when={hasDocument() && !narrow()}>
            <GlyphButton
              name="graph" testID="open-knowledge" label={t("知识图谱")} selected={knowledgeOpen()} tooltip={<Hint label={t("知识图谱：书里的人、事、物")} shortcut="k" />}
              onPress={toggleKnowledge}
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
            icon="settings" label={t("设置")} shortcut="mod-comma" selected={settingsOpen}
            onPress={toggleSettings}
          />
          <WindowButtonsSpace side="right" />
        </View>
      </View>
      <If when={hasDocument()}><ProgressLine /></If>
    </View>
  );
}

/** The open documents, once there is more than one. */
export function DocumentTabs() {
  const tabs = new Map<string, ViewRef>();
  // The tab of the document that is shown is brought into view, also where there are more than fit.
  effect(() => {
    const id = documentId();
    if (openDocuments().length > 1)
      setTimeout(() => tabs.get(id)?.reveal(), 50);
  });
  return (
    <If when={openDocuments().length > 1}>
      <Scroll horizontal testID="document-tabs" class="border-b border-border bg-background" style={{ flexGrow: 0 }} contentClass="flex-row px-2 gap-1">
        {openDocuments().map((item) => {
          const shown = () => item.id === documentId();
          return (
            <View
              ref={(node) => tabs.set(item.id, node)}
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

/** Asks for the password of a protected document. */
export function PasswordDialog() {
  const password = signal("");
  const close = () => {
    password.set("");
    refusePassword();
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

/** Whether the library is what the window shows, as no document is open. */
export const showsShelf = () => pages().length === 0 && !loading() && documentError() === "" && (books().length > 0 || catalogsOpen());

export function ReaderEmpty() {
  return (
    <If when={showsShelf()} else={<NoDocument />}><Shelf /></If>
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

