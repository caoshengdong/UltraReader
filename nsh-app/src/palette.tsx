import { language, t, tr } from "./i18n";
import { batch, computed, keymap, List, signal, Text, View } from "nsh";
import type { ListRef } from "nsh";
import { Caption, Input, ListItem, Shortcut } from "nsh-omarchy";
import { changeChapter } from "./chapters";
import { closeSettings, openSettings, panelOpen } from "./settings-open";
import { gestureEnabled, openGestureSetup, toggleGestures } from "./gestures";
import { recentDocuments } from "./library";
import { openHints } from "./links";
import { clearForm, filledIn, saveFilledCopy, startForm } from "./forms";
import { exportNotes, saveMarkedCopy } from "./notebook";
import { notes } from "./notes";
import { reload } from "./watch";
import { openBackup, saveBackup } from "./backup";
import { startMark } from "./marks";
import { openInfo, openOutside } from "./info";
import { hintNow } from "./keys";
import { openDictionary } from "./dictionary";
import { allNotesOpen } from "./allnotes";
import { wordsOpen } from "./words";
import { openPrint, printable } from "./print";
import { toggleBeside } from "./beside";
import { toggleKnowledge } from "./knowledge-page";
import { toggleOverview } from "./overview";
import { toggleDrawing } from "./draw";
import { toggleCapture } from "./capture";
import { catalogsOpen } from "./catalogs";
import { addFolder, shelfOpen, toggleShelf } from "./shelf";
import { stopAutoRead, toggleAutoRead, togglePresentation, toggleRuler } from "./autoread";
import { stopSpeech, toggleSpeech } from "./speech";
import { copySelection, highlightSelection, selectShownPages } from "./reader";
import { openSearch, setQuery } from "./search";
import { statsOpen } from "./stats";
import {
  autoRead, speech, toggleFullScreen,
  canGoBack, canGoForward, canReopen, reopenClosed, pageNamed, rightToLeft, tidyLabel, changePage, changeZoom, closeDocument, cycleDocument, cycleFitMode, cyclePageColors, documentId,
  goBack, goForward, jumpToPage, openDocuments, openKnown, outline, pages, pickPdf, resetScreenRotation, rotateClockwise,
  rotateCounterclockwise, rotateScreen, screenRotation, selection, setPageLayout, setViewMode, shortcutsOpen, showSidebar,
  showStatus, sidebarTab, switchDocument, toggleColumns, toggleCrop, toggleCurrentBookmark, viewMode, zoom, documentKind, hasForm, showsText, toggleText,
} from "./store";

/** The presentation, with nothing over it, or back from it. */
export function present() {
  closeSettings();
  panelOpen.set(false);
  togglePresentation();
}

export interface Command {
  title: string;
  shortcut?: string;
  run: () => void;
  /** Whether it can do something now. */
  when?: () => boolean;
}

const reading = () => pages().length > 0;
const hasNotes = () => notes().bookmarks.length + notes().highlights.length > 0;

/** Everything the reader can be told to do, by name. */
export const COMMANDS: Command[] = [
  { title: tr("打开文件…"), shortcut: "mod-o", run: () => void pickPdf() },
  { title: tr("搜索文档"), shortcut: "mod-f", run: openSearch, when: reading },
  { title: tr("下一章"), shortcut: "mod-pagedown", run: () => changeChapter(1), when: reading },
  { title: tr("知识图谱"), shortcut: "k", run: toggleKnowledge, when: reading },
  { title: tr("上一章"), shortcut: "mod-pageup", run: () => changeChapter(-1), when: reading },
  { title: tr("下一页"), shortcut: "right", run: () => changePage(1), when: reading },
  { title: tr("上一页"), shortcut: "left", run: () => changePage(-1), when: reading },
  { title: tr("第一页"), shortcut: "home", run: () => jumpToPage(1), when: reading },
  { title: tr("最后一页"), shortcut: "end", run: () => jumpToPage(pages().length), when: reading },
  { title: tr("回到跳转前的页面"), shortcut: "mod-[", run: goBack, when: canGoBack },
  { title: tr("前进到返回前的页面"), shortcut: "mod-]", run: goForward, when: canGoForward },
  { title: tr("为本页添加或移除书签"), shortcut: "mod-d", run: toggleCurrentBookmark, when: reading },
  { title: tr("复制选中的文字"), shortcut: "mod-c", run: () => void copySelection(), when: () => selection() !== null },
  { title: tr("高亮选中的文字"), shortcut: "h", run: () => highlightSelection(), when: () => selection() !== null },
  { title: tr("选中本页全部文字"), shortcut: "mod-a", run: selectShownPages, when: reading },
  { title: tr("用键盘打开链接"), shortcut: "l", run: () => void openHints(), when: reading },
  { title: tr("单页"), shortcut: "mod-1", run: () => setPageLayout("single"), when: reading },
  { title: tr("双页"), shortcut: "mod-2", run: () => setPageLayout("double"), when: reading },
  { title: tr("双页，封面单独一页"), shortcut: "mod-3", run: () => setPageLayout("cover"), when: reading },
  {
    title: tr("逐页翻阅 / 连续滚动"), shortcut: "mod-shift-m",
    run: () => setViewMode(viewMode() === "continuous" ? "single" : "continuous"), when: reading,
  },
  { title: tr("切换页面适配"), shortcut: "f", run: cycleFitMode, when: reading },
  { title: tr("放大"), shortcut: "plus", run: () => changeZoom(0.25), when: reading },
  { title: tr("缩小"), shortcut: "minus", run: () => changeZoom(-0.25), when: reading },
  { title: tr("恢复 100%"), run: () => zoom.set(1), when: () => reading() && zoom() !== 1 },
  { title: tr("按栏阅读或看整页"), shortcut: "v", run: toggleColumns, when: () => reading() && documentKind() === "pdf" },
  { title: tr("裁掉或恢复白边"), shortcut: "c", run: toggleCrop, when: reading },
  { title: tr("原色 / 纸色 / 夜间"), shortcut: "n", run: cyclePageColors },
  { title: tr("显示 / 隐藏侧栏"), shortcut: "mod-t", run: () => showSidebar.update((shown) => !shown), when: reading },
  { title: tr("显示 / 隐藏状态栏"), run: () => showStatus.update((shown) => !shown) },
  {
    title: tr("查看目录"), when: () => outline().length > 0,
    run: () => batch(() => {
      showSidebar.set(true);
      sidebarTab.set("outline");
    }),
  },
  {
    title: tr("查看笔记"), when: hasNotes,
    run: () => batch(() => {
      showSidebar.set(true);
      sidebarTab.set("notes");
    }),
  },
  { title: tr("导出笔记为 Markdown…"), run: () => void exportNotes("md"), when: hasNotes },
  { title: tr("导出笔记为 HTML…"), run: () => void exportNotes("html"), when: hasNotes },
  { title: tr("导出笔记为 CSV…"), run: () => void exportNotes("csv"), when: hasNotes },
  { title: tr("另存为带批注的 PDF…"), run: () => void saveMarkedCopy(), when: () => documentKind() === "pdf" && notes().highlights.length > 0 },
  { title: tr("填写本页的表单"), run: startForm, when: () => hasForm() },
  { title: tr("另存为填好的 PDF…"), run: () => void saveFilledCopy(), when: filledIn },
  { title: tr("清空填写的内容"), run: () => void clearForm(), when: filledIn },
  { title: tr("查词"), shortcut: "d", run: openDictionary, when: reading },
  { title: tr("朗读"), shortcut: "s", run: toggleSpeech, when: () => reading() && speech() === "off" },
  { title: tr("停止朗读"), run: stopSpeech, when: () => speech() !== "off" },
  { title: tr("自动滚动和翻页"), shortcut: "a", run: toggleAutoRead, when: () => reading() && autoRead() === "off" },
  { title: tr("停止自动阅读"), run: stopAutoRead, when: () => autoRead() !== "off" },
  { title: tr("阅读尺"), shortcut: "u", run: toggleRuler, when: reading },
  { title: tr("演示：全屏只显示页面"), shortcut: "f5", run: present, when: reading },
  { title: tr("书架"), shortcut: "mod-b", run: toggleShelf, when: reading },
  { title: tr("添加放书的文件夹…"), run: () => void addFolder() },
  { title: tr("所有书里的笔记"), run: () => {
    catalogsOpen.set(false);
    allNotesOpen.set(true);
    shelfOpen.set(true);
  }, when: reading },
  { title: tr("从网上的书库找书…"), run: () => {
    catalogsOpen.set(true);
    shelfOpen.set(true);
  } },
  { title: tr("切换全屏"), shortcut: "mod-shift-f", run: toggleFullScreen },
  { title: tr("PDF 顺时针旋转"), shortcut: "r", run: rotateClockwise, when: reading },
  { title: tr("PDF 逆时针旋转"), shortcut: "shift-r", run: rotateCounterclockwise, when: reading },
  { title: tr("窗口顺时针旋转"), shortcut: "mod-shift-r", run: () => rotateScreen(90) },
  { title: tr("窗口逆时针旋转"), shortcut: "mod-r", run: () => rotateScreen(-90) },
  { title: tr("窗口方向复位"), shortcut: "mod-0", run: resetScreenRotation, when: () => screenRotation() !== 0 },
  { title: tr("关闭当前标签页"), shortcut: "mod-w", run: () => closeDocument(), when: reading },
  { title: tr("重新打开关闭的标签页"), shortcut: "mod-shift-t", run: () => void reopenClosed(), when: canReopen },
  { title: tr("下一个标签页"), shortcut: "ctrl-tab", run: () => cycleDocument(1), when: () => openDocuments().length > 1 },
  { title: tr("开启手势"), shortcut: "g", run: toggleGestures, when: () => !gestureEnabled() },
  { title: tr("关闭手势"), shortcut: "g", run: toggleGestures, when: gestureEnabled },
  { title: tr("手势设置…"), run: () => void openGestureSetup() },
  { title: tr("从右往左翻页"), run: () => rightToLeft.set(true), when: () => reading() && !rightToLeft() },
  { title: tr("从左往右翻页"), run: () => rightToLeft.set(false), when: () => reading() && rightToLeft() },
  { title: tr("记下位置"), shortcut: "m", run: () => startMark("set"), when: reading },
  { title: tr("回到记下的位置"), run: () => startMark("go"), when: reading },
  { title: tr("备份阅读记录"), run: () => void saveBackup() },
  { title: tr("恢复阅读记录"), run: () => void openBackup() },
  { title: tr("文档信息"), shortcut: "i", run: () => void openInfo(), when: reading },
  { title: tr("重排文字，像电子书一样阅读"), shortcut: "t", run: () => void toggleText(), when: () => reading() && documentKind() === "pdf" },
  { title: tr("回到原版页面"), shortcut: "t", run: () => void toggleText(), when: () => showsText() },
  { title: tr("在旁边对照本页"), shortcut: "b", run: toggleBeside, when: reading },
  { title: tr("所有页面一览"), shortcut: "o", run: toggleOverview, when: reading },
  { title: tr("打印…"), shortcut: "mod-p", run: () => void openPrint(), when: () => reading() && printable() },
  { title: tr("在页面上手写"), shortcut: "w", run: () => toggleDrawing("ink"), when: reading },
  { title: tr("在页面上贴便签"), shortcut: "e", run: () => toggleDrawing("note"), when: reading },
  { title: tr("截取页面的一部分"), shortcut: "x", run: toggleCapture, when: reading },
  { title: tr("在文件夹中显示"), run: () => openOutside(true), when: reading },
  { title: tr("用其他程序打开"), run: () => openOutside(false), when: reading },
  { title: tr("重新载入文件"), run: () => void reload(), when: reading },
  { title: tr("生词本"), run: () => wordsOpen.set(true) },
  { title: tr("阅读统计"), run: () => statsOpen.set(true) },
  { title: tr("阅读设置"), shortcut: "mod-period", run: () => panelOpen.set(true), when: reading },
  { title: tr("设置"), shortcut: "mod-comma", run: () => openSettings() },
  { title: tr("连接模型…"), run: () => openSettings("model") },
  { title: tr("朗读的声音"), run: () => openSettings("voice") },
  { title: tr("多台电脑同步"), run: () => openSettings("records") },
  { title: tr("键盘快捷键"), shortcut: "f1", run: () => shortcutsOpen.set(true) },
];

export const paletteOpen = signal(false);
const query = signal("");
const chosen = signal(0);

/**
 * How well `text` answers `words`, or 0 when it does not: every word has to be in it. The start of
 * the text counts most, then the start of a word; letters that only follow each other count least.
 */
export function rank(text: string, words: string[]) {
  const inside = text.toLowerCase();
  let total = 1;
  for (const word of words) {
    const at = inside.indexOf(word);
    if (at >= 0) {
      total += at === 0 ? 100 : /[\s\-/·:：，。（(]/.test(inside[at - 1]) ? 60 : 40;
      total += 20 * word.length / inside.length;
      continue;
    }
    if (!/^[a-z]{2,}$/.test(word))
      return 0;
    // The first letters of words: "np" finds "Next page".
    let from = 0;
    for (const letter of word) {
      while (from < inside.length && !(inside[from] === letter && (from === 0 || !/[a-z]/.test(inside[from - 1]))))
        ++from;
      if (from === inside.length)
        return 0;
      ++from;
    }
    total += 25;
  }
  return total;
}

interface Entry {
  key: string;
  title: string;
  /** What kind of thing it is, or where it is. */
  detail: string;
  shortcut?: string;
  run: () => void;
}

const MOST_ENTRIES = 80;

function places(text: string): Entry[] {
  const count = pages().length;
  const percent = /^(\d+(?:\.\d+)?)\s*[%％]$/.exec(text);
  if (count > 0 && percent && Number(percent[1]) <= 100) {
    const page = Math.max(1, Math.round(Number(percent[1]) / 100 * count));
    return [{ key: "percent", title: t("跳到 {0}%", percent[1]), detail: t("第 {0} 页", page), run: () => jumpToPage(page) }];
  }
  const page = pageNamed(text);
  if (page >= 1 && page <= count)
    return [{ key: "page", title: t("跳到第 {0} 页", tidyLabel(page) || page), detail: tidyLabel(page) ? `${page} / ${count}` : `/ ${count}`, run: () => jumpToPage(page) }];
  return [];
}

/** What the palette offers for a text: places, then what is named like it, the best first. */
export function entriesFor(text: string): Entry[] {
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  const found: { entry: Entry; score: number }[] = [];
  const offer = (entry: Entry, bonus: number, extra = "") => {
    const score = words.length === 0 ? 1 : rank(entry.title, words) || rank(`${entry.title} ${extra}`, words) / 2;
    if (score > 0)
      found.push({ entry, score: score + bonus });
  };
  for (const item of openDocuments()) {
    if (item.id !== documentId())
      offer({ key: `tab:${item.id}`, title: item.title, detail: t("标签页"), run: () => switchDocument(item.id) }, 6);
  }
  for (const item of recentDocuments(50)) {
    if (!openDocuments().some(({ id }) => id === item.id))
      offer({ key: `file:${item.id}`, title: item.title, detail: t("最近打开"), run: () => void openKnown(item) }, 4, item.path);
  }
  if (words.length > 0) {
    outline().forEach((item, index) => {
      if (item.page >= 0)
        offer({ key: `heading:${index}`, title: item.title.trim(), detail: t("第 {0} 页", item.page + 1), run: () => jumpToPage(item.page + 1) }, 5);
    });
    for (const item of notes().bookmarks)
      offer({ key: `bookmark:${item.page}`, title: `★ ${item.title}`, detail: t("第 {0} 页", item.page + 1), run: () => jumpToPage(item.page + 1) }, 5);
  }
  COMMANDS.forEach((command, index) => {
    if (command.when?.() ?? true)
      offer({ key: `command:${index}`, title: t(command.title), detail: "", shortcut: command.shortcut, run: command.run }, 0);
  });
  // Only what is typed is ranked: without it, the tabs and files come first, then the commands as they are listed.
  if (words.length > 0)
    found.sort((a, b) => b.score - a.score);
  else
    found.splice(5 + openDocuments().length, Math.max(0, found.findIndex(({ entry }) => entry.key.startsWith("command:")) - 5 - openDocuments().length));
  const last: Entry[] = words.length > 0 && reading()
    ? [{ key: "search", title: t("在文档中搜索“{0}”", text), detail: "", run: () => {
      openSearch();
      setQuery(text);
    } }] : [];
  return [...places(text), ...found.slice(0, MOST_ENTRIES).map(({ entry }) => entry), ...last];
}

const entries = computed(() => {
  language();
  return paletteOpen() ? entriesFor(query().trim()) : [];
});

export function openPalette() {
  batch(() => {
    query.set("");
    chosen.set(0);
    paletteOpen.set(true);
  });
}

export const closePalette = () => paletteOpen.set(false);

function run(entry: Entry | undefined) {
  if (!entry)
    return;
  closePalette();
  entry.run();
}

function PaletteCard() {
  let list: ListRef | null = null;
  const move = (by: number) => {
    const count = entries().length;
    if (count === 0)
      return;
    chosen.set((chosen() + by + count) % count);
    list?.scrollToIndex({ index: chosen(), viewPosition: 0.5, animated: false });
  };
  // The keyboard stays in the field while the arrows walk through the list.
  keymap.bind("down", () => move(1), { when: "always", repeat: true });
  keymap.bind("up", () => move(-1), { when: "always", repeat: true });
  return (
    <View
      testID="palette" class="rounded-xl border border-border bg-popover shadow-lg"
      style={{ width: "92%", maxWidth: 600, maxHeight: "70%", marginTop: 72 }}
      role="dialog" accessibilityLabel={t("命令面板")} onPress={() => undefined}
    >
      <View class="border-b border-border p-2">
        <Input
          autoFocus size="large" accessibilityLabel={t("命令面板")} value={query()}
          placeholder={reading() ? t("输入命令、章节、文档，或页码和百分比") : t("输入命令或文档名")}
          onChange={({ value }) => batch(() => {
            query.set(value);
            chosen.set(0);
          })}
          onSubmit={() => run(entries()[chosen()])}
        />
      </View>
      <If when={entries().length > 0} else={<View class="p-4"><Caption>{t("没有结果")}</Caption></View>}>
        <List
          ref={(node) => { list = node; }} each={entries()} estimatedItemSize={34} contentClass="p-2"
          style={{ height: Math.min(408, entries().length * 34 + 16), flexShrink: 1, minHeight: 0 }}
          keyExtractor={(entry) => entry.key}
        >
          {(entry, index) => (
            <ListItem
              selected={chosen() === index()} accessibilityLabel={entry().title} style={{ height: 34 }}
              onPress={() => run(entry())}
            >
              <Text class="flex-1 text-sm text-foreground" style={{ numberOfLines: 1 }}>{entry().title}</Text>
              <If when={entry().detail !== ""}><Caption>{entry().detail}</Caption></If>
              <If when={hintNow(entry().shortcut) !== undefined}><Shortcut keys={hintNow(entry().shortcut) ?? ""} /></If>
            </ListItem>
          )}
        </List>
      </If>
    </View>
  );
}

/** Finds commands, chapters, documents and places by what is typed. */
export function Palette() {
  return (
    <If when={paletteOpen()}>
      <View
        class="absolute items-center" style={{ left: 0, top: 0, right: 0, bottom: 0, backgroundColor: "#00000033" }}
        testID="palette-backdrop" onPress={closePalette}
      >
        <PaletteCard />
      </View>
    </If>
  );
}
