import { t } from "./i18n";
import { Canvas, computed, effect, Image, List, Scroll, signal, Text, token, View } from "nsh";
import type { ViewProps } from "nsh";
import { Menu } from "nsh/desktop";
import { Button, Caption, Dialog, Icon, IconButton, Input, Select, toast } from "nsh-omarchy";
import type { IconName } from "nsh-omarchy";
import { AllNotes, allNotesOpen } from "./allnotes";
import { Catalogs, catalogsOpen } from "./catalogs";
import { findInAll, FoundInAll, stopFindingAll, wantedWords } from "./findall";
import { Glyph } from "./icons";
import type { GlyphName } from "./icons";
import { forgetAll, library } from "./library";
import { formatDay, interfaceWidth, TOP_BAR_HEIGHT, WindowButtonsSpace } from "./parts";
import {
  addFolder, arrange, atHome, books, change, covers, FILTER_NAMES, filter, isDone, listed, makeCovers, naming, openBook, putAway, query, removeFolder, removeList,
  renamed, rescan, scanning, share, shelf, shelfOpen, shownList, SORT_NAMES, SORTS, takeIn, toggleFavorite, toggleInList, wanted, withList,
} from "./shelf";
import type { About, Filter, ShelfBook, Sort } from "./shelf";
import { everyDay, lastDays, statsOpen, streak } from "./stats";
import { dailyGoal, GOALS, pages, pickPdf } from "./store";

const SIDEBAR_WIDTH = 220;
/** A narrower window has no room beside the books: the places stand in a row above them. */
const NARROW = 820;
const MARGIN = 32;
const COVER = { width: 144, height: 212 };
const TILE_HEIGHT = COVER.height + 58;
const LEAST_GAP = 28;

const narrow = () => interfaceWidth() < NARROW;
/** The width the books have. */
const room = () => interfaceWidth() - (narrow() ? 0 : SIDEBAR_WIDTH) - 2 * MARGIN;

/** Shows the books of one kind, or of one list. */
function look(kind: Filter, list = "") {
  stopFindingAll();
  allNotesOpen.set(false);
  catalogsOpen.set(false);
  atHome.set(false);
  filter.set(kind);
  shownList.set(list);
}

function goHome() {
  look("all");
  query.set("");
  atHome.set(true);
}

const elsewhere = () => allNotesOpen() || catalogsOpen() || wantedWords() !== "";
const showsHome = () => atHome() && !elsewhere() && query() === "";

/** One of the places of the sidebar. In a narrow window it is one of a row. */
function Place(props: { icon?: IconName; glyph?: GlyphName; label: string; count?: () => number; selected: () => boolean; onPress: () => void; onMenu?: (at?: { x: number; y: number }) => void }) {
  return (
    <View
      role="button" accessibilityLabel={props.label} accessibilityState={{ selected: props.selected() }}
      class={`flex-row items-center gap-2 rounded-lg px-2 ${props.selected() ? "bg-foreground/10" : "hover:bg-foreground/5"}`} style={{ height: 30 }}
      onPress={props.onPress} onContextMenu={props.onMenu ? ({ pagePosition }) => props.onMenu?.(pagePosition) : undefined}
    >
      <View class="items-center justify-center" style={{ width: 20 }}>
        {props.icon ? <Icon name={props.icon} size={16} class="text-primary" /> : <Glyph name={props.glyph ?? "library"} color={token("primary")} />}
      </View>
      <Text class={`text-sm text-foreground ${narrow() ? "" : "flex-1"} ${props.selected() ? "font-semibold" : ""}`} style={{ numberOfLines: 1 }}>{props.label}</Text>
      <If when={(props.count?.() ?? 0) > 0}><Text class="text-xs text-muted-foreground">{`${props.count?.() ?? 0}`}</Text></If>
      <If when={props.onMenu !== undefined && props.selected() && !narrow()}>
        <IconButton class="self-center" style={{ marginRight: -6 }} icon="ellipsis" size="small" label={t("管理书单")} onPress={() => props.onMenu?.()} />
      </If>
    </View>
  );
}

const KINDS: { kind: Filter; glyph?: GlyphName; icon?: IconName }[] = [
  { kind: "all", glyph: "library" }, { kind: "reading", glyph: "book" }, { kind: "unread", glyph: "unread" },
  { kind: "done", glyph: "finished" }, { kind: "favorite", icon: "star" },
];

function Places() {
  const count = (kind: Filter) => arrange(books(), "", kind, "recent").length;
  const listMenu = (name: string) => (at?: { x: number; y: number }) => void Menu.popup([
    { label: t("重命名书单…"), onSelect: () => naming.set({ list: name, book: "" }) },
    { label: t("删除书单"), onSelect: () => removeList(name) },
  ], at);
  const heading = (text: string) => narrow() ? null : <View class="px-2 pt-4 pb-1"><Text class="text-xs font-semibold text-muted-foreground">{text}</Text></View>;
  return (
    <>
      <Place icon="house" label={t("主页")} selected={showsHome} onPress={goHome} />
      {heading(t("书架"))}
      {KINDS.map(({ kind, glyph, icon }) => (
        <Place
          glyph={glyph} icon={icon} label={t(FILTER_NAMES[kind])} count={() => count(kind)} onPress={() => look(kind)}
          selected={() => !showsHome() && !elsewhere() && shownList() === "" && filter() === kind}
        />
      ))}
      <Place glyph="marker" label={t("全部笔记")} selected={() => allNotesOpen() && !catalogsOpen()} onPress={() => {
        look("all");
        allNotesOpen.set(true);
      }} />
      <Place glyph="globe" label={t("书库")} selected={catalogsOpen} onPress={() => {
        look("all");
        catalogsOpen.set(true);
      }} />
      {heading(t("书单"))}
      {shelf().lists.map(({ name, books: inside }) => (
        <Place glyph="list" label={name} count={() => inside.length} selected={() => !elsewhere() && shownList() === name} onPress={() => look("all", name)} onMenu={listMenu(name)} />
      ))}
      <Place icon="plus" label={t("新建书单…")} selected={() => false} onPress={() => naming.set({ list: "", book: "" })} />
    </>
  );
}

function SearchBooks() {
  return (
    <Input
      class="self-stretch" placeholder={t("搜索书名、作者")} accessibilityLabel={t("搜索书架")} value={query()} onSubmit={searchInside}
      onChange={({ value }) => {
        // What is looked for may be anywhere, not only among what is shown.
        if (elsewhere())
          look("all");
        query.set(value);
      }}
    />
  );
}

function searchInside() {
  if (query().trim() !== "")
    void findInAll(query().trim(), arrange(listed(books()), "", filter(), shelf().sort));
}

const showFolders = () => void Menu.popup([
  { label: t("添加文件夹…"), onSelect: () => void addFolder() },
  { label: t("重新扫描"), onSelect: () => void rescan() },
  ...(shelf().folders.length > 0 ? [{ type: "separator" as const }] : []),
  ...shelf().folders.map((folder) => ({ label: t("不再显示 {0}", folder), onSelect: () => removeFolder(folder) })),
]);

const openFile = () => {
  shelfOpen.set(false);
  void pickPdf();
};

/** The places of the library, from the top of the window down, with the system's window buttons above them. */
function Sidebar(props: { onSettings: () => void }) {
  return (
    <View testID="shelf-places" class="border-r border-border bg-card" style={{ width: SIDEBAR_WIDTH }}>
      <View desktop={{ windowDrag: true }} style={{ height: TOP_BAR_HEIGHT }} />
      <View class="px-3 pb-3"><SearchBooks /></View>
      <Scroll style={{ flex: 1, minHeight: 0 }} contentClass="px-3 pb-3 gap-px"><Places /></Scroll>
      <View class="flex-row items-center gap-1 px-3 py-2">
        {/* Long in some languages: it gives way to the two beside it. */}
        <View
          role="button" accessibilityLabel={t("选择文件")} class="flex-1 flex-row items-center gap-2 rounded-lg px-2 hover:bg-foreground/5"
          style={{ height: 30, minWidth: 0 }} onPress={openFile}
        >
          <Icon name="plus" size={16} />
          <Text class="flex-1 text-sm text-foreground" style={{ numberOfLines: 1 }}>{t("打开文件…")}</Text>
        </View>
        <IconButton class="self-center" icon="folder" label={t("文件夹")} onPress={showFolders} />
        <IconButton class="self-center" icon="settings" label={t("阅读设置")} onPress={props.onSettings} />
      </View>
    </View>
  );
}

const COVER_COLORS = [["#4a6fa5", "#2c4a78"], ["#7a65a8", "#4d3f78"], ["#3f8a83", "#22564f"], ["#a8606f", "#6f3546"], ["#8a8650", "#56532c"], ["#627083", "#3a4556"]];
/** The fold beside the spine, and the light on the cover. */
const SPINE = "linear-gradient(90deg, rgba(0,0,0,0.18) 0%, rgba(255,255,255,0.22) 2.5%, rgba(0,0,0,0.10) 5%, rgba(255,255,255,0) 9%, rgba(255,255,255,0) 100%)";
const COVER_SHADOW = "0px 1px 2px rgba(0,0,0,0.22), 0px 8px 18px rgba(0,0,0,0.20)";

type Box = { width: number; height: number };

/** As large as fits, in the shape the picture has: a PNG says it in its first bytes. */
function coverSize(cover: string, box: Box): Box {
  const head = atob(cover.slice(cover.indexOf(",") + 1).slice(0, 32));
  const side = (from: number) => [0, 1, 2, 3].reduce((sum, at) => sum * 256 + (head.codePointAt(from + at) ?? 0), 0);
  const [width, height] = [side(16), side(20)];
  if (!(width > 0 && height > 0))
    return box;
  const scale = Math.min(box.width / width, box.height / height);
  return { width: Math.round(width * scale), height: Math.round(height * scale) };
}

/** A book as it stands on the shelf: its cover, or its title on a cloth of its own. */
export function Cover(props: { book: Pick<ShelfBook, "path" | "title" | "author">; box: Box; middle?: boolean }) {
  const { path } = props.book;
  const about = signal<About | null>(covers.get(path) ?? null);
  if (!about()) {
    wanted.push({ path, tell: (told: About) => about.set(told) });
    void makeCovers();
  }
  const picture = () => about()?.cover ?? "";
  const [light, dark] = COVER_COLORS[[...path].reduce((sum, letter) => (sum * 31 + (letter.codePointAt(0) ?? 0)) >>> 0, 7) % COVER_COLORS.length];
  const cloth = { width: Math.min(props.box.width, Math.round(props.box.height * 0.69)), height: props.box.height };
  return (
    <View class={`items-center ${props.middle ? "justify-center" : "justify-end"}`} style={props.box}>
      <View style={{ ...(picture() === "" ? cloth : coverSize(picture(), props.box)), borderRadius: 5, boxShadow: COVER_SHADOW }}>
        <View class="flex-1" style={{ borderRadius: 5, overflow: "hidden", minHeight: 0 }}>
          <If when={picture() !== ""} else={
            <View class="flex-1 justify-between" style={{ backgroundImage: `linear-gradient(160deg, ${light} 0%, ${dark} 100%)`, padding: Math.round(cloth.width / 9) }}>
              <Text class="font-semibold" style={{ color: "#ffffff", fontSize: Math.max(9, Math.round(cloth.width / 9.5)), lineHeight: Math.max(12, Math.round(cloth.width / 7)), numberOfLines: 5 }}>{props.book.title}</Text>
              <Text style={{ color: "rgba(255,255,255,0.75)", fontSize: Math.max(8, Math.round(cloth.width / 13)), numberOfLines: 1 }}>{props.book.author}</Text>
            </View>
          }>
            <Image src={picture() || undefined} class="flex-1" style={{ minHeight: 0 }} />
          </If>
          <View class="absolute" style={{ left: 0, top: 0, right: 0, bottom: 0, backgroundImage: SPINE, pointerEvents: "none" }} />
        </View>
      </View>
    </View>
  );
}

function showBookMenu(book: ShelfBook, at?: { x: number; y: number }) {
  void Menu.popup([
    { label: t("打开"), onSelect: () => openBook(book) },
    { label: book.favorite ? t("取消收藏") : t("收藏"), onSelect: () => toggleFavorite(book) },
    {
      label: t("放进书单"), submenu: [
        ...shelf().lists.map(({ name, books: inside }) => ({ label: name, checked: inside.includes(book.path), onSelect: () => toggleInList(book, name) })),
        ...(shelf().lists.length > 0 ? [{ type: "separator" as const }] : []),
        { label: t("新建书单…"), onSelect: () => naming.set({ list: "", book: book.path }) },
      ],
    },
    { type: "separator" as const },
    { label: t("从书架移除"), onSelect: () => putAway(book) },
  ], at);
}

const percent = (book: ShelfBook) => `${Math.round(share(book) * 100)}%`;

function Tile(props: { book: () => ShelfBook }) {
  const book = props.book;
  return (
    <View
      role="button" accessibilityLabel={t("打开 {0}", book().title)} class="gap-2" style={{ width: COVER.width, height: TILE_HEIGHT }}
      onPress={() => openBook(book())} onContextMenu={({ pagePosition }) => showBookMenu(book(), pagePosition)}
    >
      <View class="transition-transform duration-150 hover:scale-[1.02] active:scale-[0.98]">{book().path === "" ? null : <Cover book={book()} box={COVER} />}</View>
      <View style={{ marginTop: 2 }}>
        <Text class="text-sm font-medium text-foreground" style={{ numberOfLines: 1 }}>{book().title}</Text>
        <View class="flex-row items-center gap-1" style={{ height: 24 }}>
          <If when={book().favorite}><Icon name="star" size={12} class="text-primary" /></If>
          <Text class="flex-1 text-xs text-muted-foreground" style={{ numberOfLines: 1 }}>
            {book().pageCount === 0 ? book().author || t("未读") : isDone(book()) ? t("读完") : [percent(book()), formatDay(book().readAt)].filter(Boolean).join(" · ")}
          </Text>
          <IconButton class="self-center" icon="ellipsis" size="small" label={t("更多：{0}", book().title)} style={{ marginRight: -6 }} onPress={() => showBookMenu(book())} />
        </View>
      </View>
    </View>
  );
}

/** The name of what is shown, in large letters above it, as pages of a book have. */
function Heading(props: { title: string; note?: string; children?: ViewProps["children"] }) {
  return (
    <View class="flex-row items-center gap-3 pb-6">
      <Text testID="shelf-title" class="font-bold text-foreground" style={{ fontSize: 28, lineHeight: 36, numberOfLines: 1, flexShrink: 1 }}>{props.title}</Text>
      <If when={(props.note ?? "") !== ""}><Text class="text-sm text-muted-foreground">{props.note ?? ""}</Text></If>
      <View class="flex-1" />
      {props.children}
    </View>
  );
}

const Group = (props: { title: string; children?: ViewProps["children"] }) => (
  <View class="gap-4 pb-8">
    <Text class="font-bold text-foreground" style={{ fontSize: 19, lineHeight: 26 }}>{props.title}</Text>
    {props.children}
  </View>
);

/** A book that is being read, with how far it has come. */
function Reading(props: { book: ShelfBook }) {
  const box = { width: 104, height: 150 };
  return (
    <View
      role="button" accessibilityLabel={t("打开 {0}", props.book.title)} class="flex-row items-center gap-4 rounded-2xl bg-card p-4 hover:bg-accent"
      style={{ width: 316, height: box.height + 32 }} onPress={() => openBook(props.book)} onContextMenu={({ pagePosition }) => showBookMenu(props.book, pagePosition)}
    >
      <Cover middle book={props.book} box={box} />
      <View class="flex-1 gap-1" style={{ minWidth: 0 }}>
        <Text class="text-base font-semibold text-foreground" style={{ numberOfLines: 3 }}>{props.book.title}</Text>
        <Text class="text-xs text-muted-foreground" style={{ numberOfLines: 1 }}>{props.book.author || formatDay(props.book.readAt)}</Text>
        <View class="flex-row items-center gap-2 pt-3">
          <View class="flex-1 rounded-full bg-foreground/10" style={{ height: 4 }}>
            <View class="rounded-full bg-primary" style={{ height: 4, width: `${Math.max(2, share(props.book) * 100)}%` }} />
          </View>
          <Text class="text-xs text-muted-foreground">{percent(props.book)}</Text>
        </View>
      </View>
    </View>
  );
}

/** Today's reading as an arc that fills up to the goal, and the days of the week. */
function Goal() {
  const minutes = () => Math.floor((lastDays(everyDay(), 1)[0]?.seconds ?? 0) / 60);
  const goal = () => dailyGoal() || 20;
  const width = 200;
  return (
    <View class="flex-row flex-wrap gap-4">
      <View class="items-center gap-3 rounded-2xl bg-card p-5" style={{ width: 316 }} testID="goal-today">
        <View class="items-center justify-end" style={{ width, height: width / 2 + 8 }}>
          <Canvas
            style={{ position: "absolute", left: 0, top: 0, width, height: width / 2 + 8, pointerEvents: "none" }}
            draw={(cx, size) => {
              const radius = size.width / 2 - 6;
              const arc = (to: number, color: string) => {
                cx.beginPath();
                cx.arc(size.width / 2, size.width / 2, radius, Math.PI, Math.PI * (1 + to));
                cx.strokeStyle = color;
                cx.stroke();
              };
              cx.lineWidth = 9;
              cx.lineCap = "round";
              arc(1, token("accent"));
              const done = Math.min(1, minutes() / goal());
              if (done > 0)
                arc(done, token("primary"));
            }}
          />
          <Text class="text-xs text-muted-foreground">{t("今天读了")}</Text>
          <Text class="font-bold text-foreground" style={{ fontSize: 34, lineHeight: 42 }}>{`${minutes()}`}</Text>
          <Text class="text-xs text-muted-foreground">{dailyGoal() === 0 ? t("分钟") : t("目标 {0} 分钟", goal())}</Text>
        </View>
        <View style={{ width: 180 }}>
          <Select
            class="self-stretch" size="small" accessibilityLabel={t("每日目标")} value={`${dailyGoal()}`} onChange={({ value }) => dailyGoal.set(Number(value))}
            items={GOALS.map((most) => ({ value: `${most}`, label: most === 0 ? t("没有每日目标") : t("每天读 {0} 分钟", most) }))}
          />
        </View>
      </View>
      <View
        role="button" accessibilityLabel={t("阅读统计")} class="flex-1 justify-between gap-3 rounded-2xl bg-card p-5 hover:bg-accent" style={{ minWidth: 300, maxWidth: 420 }}
        onPress={() => statsOpen.set(true)}
      >
        <View class="gap-1">
          <Text class="text-xs text-muted-foreground">{t("连续阅读")}</Text>
          <Text class="font-bold text-foreground" style={{ fontSize: 24, lineHeight: 30 }}>{t("{0} 天", streak(everyDay()))}</Text>
        </View>
        <View class="flex-row justify-between">
          {lastDays(everyDay(), 7).map(({ date, seconds }) => {
            const read = Math.min(1, seconds / 60 / goal());
            return (
              <View class="items-center gap-2">
                <View class={`items-center justify-center rounded-full ${read >= 1 ? "bg-primary" : read > 0 ? "bg-primary/25" : "bg-foreground/10"}`} style={{ width: 30, height: 30 }}>
                  <If when={read >= 1}><Icon name="check" size={16} class="text-primary-foreground" /></If>
                </View>
                <Text class="text-xs text-muted-foreground">{`${date.getDate()}`}</Text>
              </View>
            );
          })}
        </View>
      </View>
    </View>
  );
}

/** What the reader comes back to: the books begun, the day's reading, and what is new. */
function Home() {
  const begun = computed(() => arrange(books(), "", "reading", "recent").slice(0, 8));
  const fresh = computed(() => arrange(books(), "", "unread", "added").slice(0, 16));
  return (
    <Scroll testID="shelf-home" style={{ flex: 1, minHeight: 0 }} contentStyle={{ paddingHorizontal: MARGIN, paddingBottom: 12 }}>
      <Heading title={t("主页")} />
      <If when={begun().length > 0}>
        <Group title={t("继续阅读")}>
          <Scroll horizontal style={{ marginHorizontal: -MARGIN, flexGrow: 0 }} contentStyle={{ flexDirection: "row", gap: 16, paddingHorizontal: MARGIN, paddingBottom: 4 }}>
            {begun().map((book) => <Reading book={book} />)}
          </Scroll>
        </Group>
      </If>
      <Group title={t("阅读目标")}><Goal /></Group>
      <If when={fresh().length > 0}>
        <Group title={t("最近加入")}>
          <Scroll horizontal style={{ marginHorizontal: -MARGIN, flexGrow: 0 }} contentStyle={{ flexDirection: "row", gap: LEAST_GAP, paddingHorizontal: MARGIN, paddingBottom: 16 }}>
            {fresh().map((book) => <Tile book={() => book} />)}
          </Scroll>
        </Group>
      </If>
    </Scroll>
  );
}

/** The books of a kind, of a list, or those that were looked for, in rows of large covers. */
function Grid() {
  const columns = () => Math.max(2, Math.floor((room() + LEAST_GAP) / (COVER.width + LEAST_GAP)));
  // What is left of a row goes between its books: the last one ends where the heading does.
  const between = () => Math.max(0, Math.floor((room() - columns() * COVER.width) / (columns() - 1)));
  const shown = computed(() => arrange(listed(books()), query(), filter(), shelf().sort));
  const rows = computed(() => {
    const count = columns();
    return Array.from({ length: Math.ceil(shown().length / count) }, (_, row) => shown().slice(row * count, (row + 1) * count));
  });
  const heading = () => (
    <Heading title={shownList() || t(FILTER_NAMES[filter()])} note={t("{0} 本", shown().length)}>
      <If when={query().trim() !== ""}>
        <Button class="self-center" label={t("在书里搜索“{0}”", query().trim())} icon="search" onPress={searchInside} />
      </If>
      <View style={{ width: 150 }}>
        <Select
          class="self-stretch" accessibilityLabel={t("排序")} value={shelf().sort} items={SORTS.map((value) => ({ value, label: t(SORT_NAMES[value]) }))}
          onChange={({ value }) => change({ sort: value as Sort })}
        />
      </View>
      <IconButton class="self-center" icon="ellipsis" label={t("更多书架操作")} onPress={() => void Menu.popup([
        { label: t("添加文件夹…"), onSelect: () => void addFolder() },
        { label: t("重新扫描"), onSelect: () => void rescan() },
        ...(library().length > 0 ? [{ type: "separator" as const }, {
          label: t("清除阅读记录"), onSelect: () => {
            const undo = forgetAll();
            toast({ id: "forgotten", title: t("已清除阅读记录"), action: { label: t("撤销"), onAction: undo } });
          },
        }] : []),
      ])} />
    </Heading>
  );
  return (
    <View class="flex-1" style={{ minHeight: 0 }}>
      <View style={{ paddingHorizontal: MARGIN }}>{heading()}</View>
      <If when={shown().length > 0} else={<View class="flex-1 items-center justify-center pb-6"><Caption>{scanning() ? t("正在查找…") : t("这里还没有书")}</Caption></View>}>
        <List
          each={rows()} style={{ flex: 1, minHeight: 0 }} estimatedItemSize={TILE_HEIGHT + 24} contentClass="px-8 pb-6 gap-6"
          keyExtractor={(row) => row.map(({ path }) => path).join("\n")}
        >
          {(row) => <View class="flex-row" style={{ gap: between() }}>{row().map((_, index) => <Tile book={() => row()[index] ?? NO_BOOK} />)}</View>}
        </List>
      </If>
    </View>
  );
}

/** The library: its places at the side, and beside them what is in the one that is looked at. It fills the window. */
export function Shelf(props: { onSettings: () => void }) {
  queueMicrotask(() => void rescan());
  const close = () => shelfOpen.set(false);
  return (
    <View testID="shelf" class="flex-1 flex-row self-stretch bg-background" style={{ minHeight: 0 }}>
      <If when={!narrow()}><Sidebar onSettings={props.onSettings} /></If>
      <View class="flex-1" style={{ minWidth: 0 }}>
        <View desktop={{ windowDrag: true }} class="flex-row items-center gap-2 px-3" style={{ height: TOP_BAR_HEIGHT }}>
          <If when={narrow()}>
            <WindowButtonsSpace side="left" />
            <View style={{ width: 220 }}><SearchBooks /></View>
          </If>
          <View class="flex-1" />
          <If when={narrow()}>
            <IconButton class="self-center" icon="plus" label={t("选择文件")} onPress={openFile} />
            <IconButton class="self-center" icon="folder" label={t("文件夹")} onPress={showFolders} />
            <IconButton class="self-center" icon="settings" label={t("阅读设置")} onPress={props.onSettings} />
          </If>
          <If when={pages().length > 0}><IconButton class="self-center" icon="x" label={t("关闭书架")} onPress={close} /></If>
          <WindowButtonsSpace side="right" />
        </View>
        <If when={narrow()}>
          <Scroll horizontal style={{ flexGrow: 0 }} contentStyle={{ flexDirection: "row", gap: 4, paddingHorizontal: MARGIN - 8, paddingBottom: 12 }}><Places /></Scroll>
        </If>
        <If when={catalogsOpen()}><Catalogs onKept={takeIn} onOpen={close} /></If>
        <If when={!catalogsOpen() && wantedWords() !== ""}><FoundInAll onOpen={close} /></If>
        <If when={!catalogsOpen() && wantedWords() === "" && allNotesOpen()}><AllNotes onOpen={close} /></If>
        <If when={showsHome()}><Home /></If>
        <If when={!elsewhere() && !showsHome()}><Grid /></If>
      </View>
      <NameDialog />
    </View>
  );
}

function NameDialog() {
  const name = signal("");
  effect(() => {
    const list = naming()?.list ?? "";
    queueMicrotask(() => name.set(list));
  });
  const done = () => {
    const [asked, given] = [naming(), name().trim().slice(0, 60)];
    if (!asked || given === "")
      return;
    if (asked.list === "")
      change({ lists: withList(shelf().lists, given, asked.book === "" ? [] : [asked.book]) });
    else {
      change({ lists: renamed(shelf().lists, asked.list, given) });
      if (shownList() === asked.list)
        shownList.set(given);
    }
    naming.set(null);
  };
  return (
    <Dialog
      title={(naming()?.list ?? "") === "" ? t("新建书单") : t("重命名书单")} open={naming() !== null}
      onOpenChange={({ open }) => !open && naming.set(null)}
      footer={[
        <Button label={t("取消")} variant="ghost" onPress={() => naming.set(null)} />,
        <Button label={t("好")} accessibilityLabel={t("确定书单名称")} variant="primary" disabled={name().trim() === ""} onPress={done} />,
      ]}
    >
      <Input autoFocus accessibilityLabel={t("书单名称")} placeholder={t("例如：想读、论文、给孩子的")} value={name()} onChange={({ value }) => name.set(value)} onSubmit={done} />
    </Dialog>
  );
}

const NO_BOOK: ShelfBook = { path: "", title: "", author: "", id: "", page: 0, pageCount: 0, readAt: 0, added: 0, favorite: false };
