import { effect, Scroll, signal, Text, View } from "nsh";
import type { ViewProps } from "nsh";
import { currentWindow } from "nsh/desktop";
import { Button, Caption, Icon, IconButton, Input, ListItem, Select, Title, toast } from "nsh-omarchy";
import type { IconName } from "nsh-omarchy";
import { openBackup, saveBackup } from "./backup";
import { rate, RATES, setRate } from "./aloud";
import { serverAddress, setServer } from "./commons";
import { addDictionaries, dictionaryFolders, removeDictionaries } from "./dictionary";
import { gestureEnabled, openGestureSetup, toggleGestures } from "./gestures";
import { language, LANGUAGES, languageChoice, setLanguage, t, tr } from "./i18n";
import { Glyph } from "./icons";
import type { GlyphName } from "./icons";
import { forget, forgetAll, recentDocuments } from "./library";
import { Field, ModelFields, modelChoice } from "./model-choice";
import { modelService, modelServiceOf, modelSettingsOf } from "./models";
import { notes } from "./notes";
import { PagePapers } from "./papers";
import { Choices, formatDay, interfaceWidth, Section, Toggle, TOP_BAR_HEIGHT } from "./parts";
import { closeSettings, panelOpen, settingsOpen, settingsPage, settled } from "./settings-open";
import type { SettingsPage } from "./settings-open";
import { askingFor, ShortcutList } from "./keys";
import { addFolder, removeFolder, shelf } from "./shelf";
import { statsOpen } from "./stats";
import {
  calmBars, cropBox, documentKind, fitMode, ink, openKnown, pageLayout, pages, readsColumns, reopenLast, resetScreenRotation, rightToLeft, rotateClockwise,
  rotateCounterclockwise, rotateScreen, rotation, rustEngine, screenRotation, setPageLayout, setRustEngine, setViewMode, showSidebar, showsText,
  showStatus, sourceEditor, toggleColumns, toggleCrop, toggleText, viewMode, zoom,
} from "./store";
import { chooseSyncFolder, endSync, sync, syncFolder } from "./sync";
import { chooseTheme, themeChoice, THEMES } from "./themes";
import { TypesetSection } from "./typesetting";
import { voiceChoice, voiceName } from "./voice-choice";
import { VoiceFields } from "./voice-fields";

/** How the pages look and turn. */
function ReadingSections() {
  const win = currentWindow();
  const fullScreen = () => win.state()?.mode === "fullScreen";
  return (
    <>
      <If when={showsText() || documentKind() === "pdf" && pages().length > 0}>
        <Section title={t("文字版")}>
          <Toggle label={t("重排文字，像电子书一样阅读")} checked={showsText()} onChange={() => void toggleText()} />
          <Caption>{t("可以调整字号和字体，适合小窗口。批注和书签与原版页面分开保存。")}</Caption>
        </Section>
      </If>
      <If when={documentKind() === "book"}><TypesetSection /></If>
      <Section title={t("页面适配")}>
        <Choices
          label={t("页面适配")} value={fitMode()} onChange={(value) => fitMode.set(value)}
          items={[
            { value: "auto", label: t("自动") },
            { value: "page", label: t("整页") },
            { value: "width", label: t("页宽") },
            { value: "height", label: t("页高") },
          ]}
        />
        <Toggle
          label={t("裁掉白边")} checked={notes().crop} disabled={pages().length === 0}
          onChange={({ checked }) => {
            if (checked !== notes().crop)
              toggleCrop();
          }}
        />
        <If when={notes().crop && cropBox() !== null}>
          <Caption>{t("只对这份文档生效，文字会更大。")}</Caption>
        </If>
        <If when={documentKind() === "pdf"}>
          <Toggle
            label={t("按栏阅读")} checked={readsColumns()} disabled={pages().length === 0}
            onChange={({ checked }) => {
              if (checked !== readsColumns())
                toggleColumns();
            }}
          />
          <If when={readsColumns()}>
            <Caption>{t("一次放大一栏，读到栏尾按空格键接着下一栏。")}</Caption>
          </If>
        </If>
        <View class="flex-row items-center justify-between">
          <Text class="text-sm text-foreground">{t("缩放 {0}%", Math.round(zoom() * 100))}</Text>
          <Button class="self-center" label={t("恢复 100%")} size="small" disabled={zoom() === 1} onPress={() => zoom.set(1)} />
        </View>
      </Section>
      <Section title={t("页面排列")}>
        <Choices
          label={t("页面排列")} value={pageLayout()} onChange={(value) => setPageLayout(value)}
          items={[
            { value: "single", label: t("单页") },
            { value: "double", label: t("双页") },
            { value: "cover", label: t("双页 + 封面") },
          ]}
        />
        <Choices
          label={t("翻页方式")} value={viewMode()} onChange={(value) => setViewMode(value)}
          items={[
            { value: "single", label: t("逐页翻阅") },
            { value: "continuous", label: t("连续滚动") },
          ]}
        />
        <Toggle label={t("从右往左翻页")} checked={rightToLeft()} onChange={({ checked }) => rightToLeft.set(checked)} />
      </Section>
      <Section title={t("页面颜色")}>
        <PagePapers />
        <If when={documentKind() === "pdf"}>
          <Caption>{t("加深文字，让发灰的扫描件更清楚")}</Caption>
          <Choices
            label={t("加深文字")} value={`${ink()}`} onChange={(value) => ink.set(Number(value))}
            items={[
              { value: "0", label: t("不加深") },
              { value: "1", label: t("轻") },
              { value: "2", label: t("中") },
              { value: "3", label: t("强") },
            ]}
          />
        </If>
      </Section>
      <Section title={t("窗口")}>
        <Toggle label={t("侧栏")} checked={showSidebar()} onChange={({ checked }) => showSidebar.set(checked)} />
        <Toggle label={t("看书时收起工具栏")} checked={calmBars()} onChange={({ checked }) => calmBars.set(checked)} />
        <Toggle label={t("状态栏：章节和剩余时间")} checked={showStatus()} onChange={({ checked }) => showStatus.set(checked)} />
        <Toggle label={t("全屏")} checked={fullScreen()} onChange={({ checked }) => win.setMode(checked ? "fullScreen" : "normal")} />
      </Section>
      <Section title={t("页面旋转 · {0}°", rotation())}>
        <View class="flex-row flex-wrap gap-2">
          <Button label={t("逆时针")} accessibilityLabel={t("页面逆时针旋转")} size="small" onPress={rotateCounterclockwise} />
          <Button label={t("顺时针")} accessibilityLabel={t("页面顺时针旋转")} size="small" onPress={rotateClockwise} />
        </View>
      </Section>
      <Section title={t("窗口与界面旋转 · {0}°", screenRotation())}>
        <View class="flex-row flex-wrap gap-2">
          <Button label={t("逆时针")} accessibilityLabel={t("窗口逆时针旋转")} size="small" onPress={() => rotateScreen(-90)} />
          <Button label={t("顺时针")} accessibilityLabel={t("窗口顺时针旋转")} size="small" onPress={() => rotateScreen(90)} />
          <Button label={t("复位")} accessibilityLabel={t("窗口方向复位")} size="small" disabled={screenRotation() === 0} onPress={resetScreenRotation} />
        </View>
        <Caption>{t("侧放笔记本时使用，工具栏和手势方向会一起旋转。")}</Caption>
      </Section>
    </>
  );
}

/** The reading settings, beside the document so that every change shows at once. */
export function ReadingPanel() {
  return (
    <View
      class="absolute border-l border-border bg-background"
      style={{ top: 0, right: 0, bottom: 0, width: Math.min(340, interfaceWidth()) }}
    >
      <View class="flex-row items-center justify-between border-b border-border px-4 py-2">
        <Title>{t("阅读设置")}</Title>
        <IconButton class="self-center" icon="x" label={t("关闭阅读设置")} onPress={() => panelOpen.set(false)} />
      </View>
      <Scroll testID="settings-scroll" style={{ flex: 1, minHeight: 0 }}><ReadingSections /></Scroll>
    </View>
  );
}

function General() {
  return (
    <>
      <Section title={t("外观")}>
        <Field label={t("主题")}>
          <Select
            accessibilityLabel={t("主题")} value={themeChoice()} onChange={({ value }) => chooseTheme(value)}
            items={[
              { value: "system", label: t("主题：跟随系统") },
              ...THEMES.map(({ id, name }) => ({ value: id, label: t(name) })),
              { value: "omarchy", label: t("Omarchy 系统主题") },
            ]}
          />
        </Field>
        <Field label={t("语言")}>
          <Select
            accessibilityLabel={t("语言")} value={languageChoice()} onChange={({ value }) => setLanguage(value)}
            items={[
              // Its own name beside the system's choice, so that it is found in a language one cannot read.
              { value: "auto", label: `${t("语言：跟随系统")} (${LANGUAGES.find(({ code }) => code === language())?.name ?? ""})` },
              ...LANGUAGES.map(({ code, name }) => ({ value: code, label: name })),
            ]}
          />
        </Field>
      </Section>
      <Section title={t("启动")}>
        <Toggle label={t("启动时继续上次打开的文档")} checked={reopenLast()} onChange={({ checked }) => reopenLast.set(checked)} />
      </Section>
    </>
  );
}

/** The model that reads for the knowledge graph, its key, and the server others give to. */
function ModelPage(props: { choice: ReturnType<typeof modelChoice> }) {
  const address = signal(serverAddress());
  const now = () => {
    const id = modelService();
    return id === null ? t("还没有连接模型。知识图谱要靠它来读书。") : t("正在使用：{0}", `${t(modelServiceOf(id)?.name ?? "")} · ${modelSettingsOf(id).model}`);
  };
  return (
    <>
      <Section title={t("连接模型")}>
        <Text class="text-sm text-foreground">{now()}</Text>
        <ModelFields choice={props.choice} />
        <Button class="self-start" label={t("使用这个模型")} variant="primary" disabled={props.choice.busy()} onPress={() => void props.choice.use()} />
      </Section>
      <Section title={t("贡献和获取")}>
        <Caption>{t("服务器地址")}</Caption>
        <Input
          class="self-stretch" accessibilityLabel={t("服务器地址")} placeholder="https://" value={address()}
          onChange={({ value }) => {
            address.set(value);
            setServer(value);
          }}
        />
        <Caption>{t("服务器程序随 UltraReader 开源，可以自己架设。填好地址之前，什么都不会联网。")}</Caption>
      </Section>
    </>
  );
}

function VoicePage(props: { choice: ReturnType<typeof voiceChoice> }) {
  const { busy, chosen, hear, use } = props.choice;
  return (
    <>
      <Section title={t("朗读的声音")}>
        <Text class="text-sm text-foreground">{t("正在使用：{0}", voiceName())}</Text>
        <VoiceFields choice={props.choice} />
        <View class="flex-row flex-wrap gap-2">
          <Button label={t("使用这个声音")} variant="primary" disabled={busy()} onPress={() => void use()} />
          <Button label={t("试听")} variant="ghost" disabled={busy() || chosen() === "system"} onPress={() => void hear()} />
        </View>
      </Section>
      <Section title={t("语速")}>
        <Choices label={t("语速")} value={`${rate()}`} onChange={(value) => setRate(Number(value))} items={RATES.map((value) => ({ value: `${value}`, label: `${value}×` }))} />
      </Section>
    </>
  );
}

/** Folders that are in use, each with a way to let go of it. */
function Folders(props: { folders: string[]; remove: (folder: string) => void; removal: (folder: string) => string }) {
  return (
    <If when={props.folders.length > 0}>
      <View>
        {props.folders.map((folder) => (
          <View class="flex-row items-center gap-2" style={{ minHeight: 32 }}>
            <Icon name="folder" size={14} class="text-muted-foreground" />
            <Text class="flex-1 text-sm text-foreground" style={{ minWidth: 0, numberOfLines: 1 }}>{folder}</Text>
            <IconButton class="self-center" icon="x" size="small" label={props.removal(folder)} onPress={() => props.remove(folder)} />
          </View>
        ))}
      </View>
    </If>
  );
}

function LibraryPage() {
  return (
    <>
      <Section title={t("书架")}>
        <Folders folders={shelf().folders} remove={removeFolder} removal={(folder) => t("不再显示 {0}", folder)} />
        <Button class="self-start" label={t("添加放书的文件夹…")} icon="folder" size="small" onPress={() => void addFolder()} />
        <Caption>{t("文件夹里的书会自动出现在书架上，文件留在原处。")}</Caption>
      </Section>
      <Section title={t("词典")}>
        <Folders folders={dictionaryFolders()} remove={removeDictionaries} removal={(folder) => t("不再使用 {0}", folder)} />
        <Button class="self-start" label={t("添加词典文件夹…")} icon="folder" size="small" onPress={() => void addDictionaries()} />
        <Caption>{t("支持 StarDict 格式：.ifo、.idx 和 .dict 文件放在一起。")}</Caption>
      </Section>
    </>
  );
}

function RecordsPage() {
  return (
    <>
      <Section title={t("多台电脑同步")}>
        <If when={syncFolder() !== ""} else={<Button class="self-start" label={t("选择同步文件夹…")} icon="folder" size="small" onPress={() => void chooseSyncFolder()} />}>
          <Text class="text-sm text-foreground" style={{ numberOfLines: 2 }}>{syncFolder()}</Text>
          <View class="flex-row flex-wrap gap-2">
            <Button label={t("立即同步")} size="small" onPress={() => void sync(true)} />
            <Button label={t("停止同步")} size="small" variant="ghost" onPress={endSync} />
          </View>
        </If>
        <Caption>{t("进度、笔记、生词和阅读时间会写进这个文件夹。在每台电脑上选同一个由网盘或 Syncthing 同步的文件夹，记录就会合到一起。书本身不会放进去。")}</Caption>
      </Section>
      <Section title={t("阅读记录")}>
        <View class="flex-row flex-wrap gap-2">
          <Button label={t("备份…")} accessibilityLabel={t("备份阅读记录")} size="small" onPress={() => void saveBackup()} />
          <Button label={t("恢复…")} accessibilityLabel={t("恢复阅读记录")} size="small" onPress={() => void openBackup()} />
          <Button label={t("阅读统计")} size="small" variant="ghost" onPress={() => statsOpen.set(true)} />
        </View>
        <Caption>{t("进度、笔记、统计和书架存成一个文件，可以带到另一台电脑。恢复时只会并入，不会删掉现有的记录。")}</Caption>
      </Section>
      <Section title={t("最近打开")}>
        <If when={recentDocuments().length > 0} else={<Caption>{t("还没有阅读记录。")}</Caption>}><RecentDocuments onOpen={closeSettings} /></If>
      </Section>
    </>
  );
}

function GesturePage() {
  return (
    <>
      <Section title={t("翻页")}>
        <Toggle label={t("用摄像头识别手势翻页")} checked={gestureEnabled()} onChange={() => void toggleGestures()} />
        <Caption>{t("画面只在这台电脑上处理。")}</Caption>
        <Button class="self-start" label={t("手势设置…")} size="small" onPress={() => {
          closeSettings();
          void openGestureSetup();
        }} />
      </Section>
    </>
  );
}

function Advanced() {
  return (
    <>
      <Section title={t("PDF 引擎")}>
        <Toggle label={t("使用 pdfium-rs（实验性）")} checked={rustEngine()} onChange={({ checked }) => setRustEngine(checked)} />
        <Caption>{t("用 Rust 重写的 PDFium。表单和它画不了的页面仍由 PDFium 显示。")}</Caption>
      </Section>
      <Section title={t("LaTeX 源文件")}>
        <Input
          accessibilityLabel={t("编辑器命令")} placeholder={t("自动寻找编辑器")} value={sourceEditor()}
          onChange={({ value }) => sourceEditor.set(value)}
        />
        <Caption>{t("在页面上点右键可以打开对应的源文件。命令里的 {file} 和 {line} 会换成文件和行号，例如 code -g {file}:{line}。")}</Caption>
      </Section>
    </>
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
              <View class="rounded-full bg-foreground/10" style={{ width: 48, height: 3 }}>
                <View class="rounded-full bg-primary" style={{ height: 3, width: `${Math.min(100, item.page / Math.max(1, item.pageCount) * 100)}%` }} />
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

/** One short word for each, so that the list is even. */
const PAGES: { id: SettingsPage; name: string; icon?: IconName; glyph?: GlyphName }[] = [
  { id: "general", name: tr("通用"), icon: "settings" },
  { id: "reading", name: tr("阅读"), glyph: "letters" },
  { id: "model", name: tr("知识"), glyph: "graph" },
  { id: "voice", name: tr("语音"), glyph: "headphones" },
  { id: "library", name: tr("书架"), glyph: "library" },
  { id: "records", name: tr("数据"), glyph: "sync" },
  { id: "gestures", name: tr("手势"), glyph: "hand" },
  { id: "shortcuts", name: tr("快捷键"), glyph: "keyboard" },
  { id: "advanced", name: tr("高级"), icon: "terminal" },
];

/** A page begins at its top each time it is shown. */
function Page(props: { id: SettingsPage; children?: ViewProps["children"] }) {
  return <If when={settingsPage() === props.id}><Scroll testID="settings-page" style={{ flex: 1, minHeight: 0 }}>{props.children}</Scroll></If>;
}

/** All there is to set, in one place. */
export function SettingsWindow() {
  const model = modelChoice(settled);
  const voice = voiceChoice(() => {
    toast({ id: "voices", title: t("朗读改用：{0}", voiceName()), kind: "success", timeout: 2500 });
    settled();
  });
  // What is typed stays while one looks at another page. The system may ask its user before it gives a key,
  // so none is asked for until its page is looked at.
  const begun = new Set<SettingsPage>();
  effect(() => {
    const page = settingsPage();
    const choice = page === "model" ? model : page === "voice" ? voice : undefined;
    if (!choice || begun.has(page))
      return;
    begun.add(page);
    queueMicrotask(choice.begin);
  });
  // No key is waited for that nobody sees any more.
  effect(() => {
    if (settingsPage() !== "shortcuts" || !settingsOpen())
      askingFor.set("");
  });
  const narrow = () => interfaceWidth() < 720;
  const current = () => PAGES.find(({ id }) => id === settingsPage()) ?? PAGES[0];
  return (
    <View class="absolute items-center justify-center" style={{ left: 0, top: 0, right: 0, bottom: 0, zIndex: 40, padding: narrow() ? 0 : 24 }}>
      <View class="absolute" focusable={false} style={{ left: 0, top: 0, right: 0, bottom: 0, backgroundColor: "rgba(0,0,0,0.35)" }} onPressDown={closeSettings} />
      <View
        testID="settings" class={`flex-row overflow-hidden border border-border bg-background shadow-xl ${narrow() ? "" : "rounded-2xl"}`}
        style={{ width: "100%", height: "100%", maxWidth: narrow() ? undefined : 860, maxHeight: narrow() ? undefined : 640 }}
      >
        <View class="border-r border-border bg-card" style={{ width: narrow() ? 52 : 208, paddingTop: narrow() ? TOP_BAR_HEIGHT : 0 }}>
          <If when={!narrow()}><View class="justify-center px-4" style={{ height: 52 }}><Title>{t("设置")}</Title></View></If>
          <Scroll style={{ flex: 1, minHeight: 0 }} contentClass="gap-px p-2">
            <View role="tablist" accessibilityLabel={t("设置")} class="gap-px">
              {PAGES.map((page) => {
                const shown = () => settingsPage() === page.id;
                return (
                  <View
                    role="tab" accessibilityLabel={t(page.name)} accessibilityState={{ selected: shown() }} testID={`settings-${page.id}`}
                    class={`flex-row items-center gap-3 rounded-lg px-2.5 ${shown() ? "bg-foreground/10" : "hover:bg-foreground/5"}`} style={{ height: 34 }}
                    onPress={() => settingsPage.set(page.id)}
                  >
                    {page.icon ? <Icon name={page.icon} size={16} class="text-foreground" /> : <Glyph name={page.glyph ?? "library"} />}
                    <If when={!narrow()}><Text class="flex-1 text-sm text-foreground" style={{ minWidth: 0, numberOfLines: 1 }}>{t(page.name)}</Text></If>
                  </View>
                );
              })}
            </View>
          </Scroll>
        </View>
        <View class="flex-1" style={{ minWidth: 0 }}>
          <View class="flex-row items-center justify-between border-b border-border pl-4 pr-2" style={{ height: 52 }}>
            <Text class="text-base font-semibold text-foreground">{t(current().name)}</Text>
            <IconButton class="self-center" icon="x" label={t("关闭设置")} onPress={closeSettings} />
          </View>
          <Page id="general"><General /></Page>
          <Page id="reading"><ReadingSections /></Page>
          <Page id="model"><ModelPage choice={model} /></Page>
          <Page id="voice"><VoicePage choice={voice} /></Page>
          <Page id="library"><LibraryPage /></Page>
          <Page id="records"><RecordsPage /></Page>
          <Page id="gestures"><GesturePage /></Page>
          <Page id="shortcuts"><ShortcutList /></Page>
          <Page id="advanced"><Advanced /></Page>
        </View>
      </View>
    </View>
  );
}
