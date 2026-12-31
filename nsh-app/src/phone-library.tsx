import { AlertDialog, ContextMenu, MenuButton } from "nsh/base";
import { Image, safeArea, Scroll, signal, Text, token, View, windowSize } from "nsh";
import { t } from "./i18n";
import { Glyph } from "./icons";
import { syncFolder } from "./in-step";
import { change, chosen, open, opening, ordered, progressOf, removeBook, settings, takeIn, taking } from "./phone";
import type { PhoneBook, PhoneSettings } from "./phone";
import { SearchField } from "./phone-search";
import { syncOpen } from "./phone-sync";

export const MARGIN = 20;
/** The height of the system's tab bar, over the safe area. */
export const TABS = 60;
const GAP = 18;
/** The width the books have, clear of what the screen has at its sides when it lies on one. */
const room = () => windowSize().width - safeArea().left - safeArea().right - 2 * MARGIN;
const columns = () => Math.max(2, Math.floor((room() + GAP) / (150 + GAP)));
const coverWidth = () => Math.floor((room() - (columns() - 1) * GAP) / columns());

const progressText = (book: PhoneBook) => {
  const share = progressOf(book);
  return share < 0 ? t("未读") : share >= 1 ? t("读完") : `${Math.max(1, Math.round(share * 100))}%`;
};

/** The cover of a book, or its title on a plain one. */
export function Cover(props: { book: PhoneBook; width: number }) {
  const height = () => Math.round(props.width * 1.45);
  return (
    <View class="overflow-hidden rounded-md bg-muted shadow-md" style={{ width: props.width, height: height(), opacity: opening() !== "" && opening() === props.book.path ? 0.6 : 1 }}>
      <If when={props.book.cover !== ""} else={
        <View class="flex-1 justify-between p-3">
          <Text class="text-base font-semibold text-foreground" style={{ numberOfLines: 5 }}>{props.book.title}</Text>
          <Text class="text-xs text-muted-foreground" style={{ numberOfLines: 2 }}>{props.book.author}</Text>
        </View>
      }>
        <Image src={props.book.cover} style={{ width: props.width, height: height(), objectFit: "cover" }} />
      </If>
    </View>
  );
}

async function askRemove(book: PhoneBook) {
  const { action } = await AlertDialog.show({
    title: t("删除“{0}”？", book.title), description: t("书的文件会从这台手机上删除。进度和笔记会保留，再次添加这本书时还在。"),
    actions: [{ id: "keep", label: t("取消"), role: "cancel" }, { id: "remove", label: t("删除"), role: "destructive" }],
  });
  if (action === "remove")
    await removeBook(book);
}

/** A book on the shelf. A finger held on it shows what else can be done with it. */
function Tile(props: { book: PhoneBook }) {
  return (
    <ContextMenu
      title={props.book.author || null}
      items={[{ id: "open", label: t("打开"), icon: "book" }, { id: "remove", label: t("删除"), icon: "trash", destructive: true }]}
      onSelect={({ id }) => void (id === "open" ? open(props.book) : askRemove(props.book))}
      trigger={
        <View
          role="button" accessibilityLabel={t("打开 {0}", props.book.title)} class="gap-2 active:opacity-70" style={{ width: coverWidth() }}
          onPress={() => void open(props.book)}
        >
          <Cover book={props.book} width={coverWidth()} />
          <View class="gap-0.5">
            <Text class="text-sm font-medium text-foreground" style={{ numberOfLines: 1 }}>{props.book.title}</Text>
            <Text class="text-xs text-muted-foreground" style={{ numberOfLines: 1 }}>{progressText(props.book)}</Text>
          </View>
        </View>
      }
    />
  );
}

/** The book read last, with a way straight back into it. */
function GoOn(props: { book: PhoneBook }) {
  return (
    <View
      role="button" accessibilityLabel={`${t("继续阅读")}: ${props.book.title}`} class="flex-row items-center gap-4 rounded-2xl bg-muted p-4 active:opacity-70"
      onPress={() => void open(props.book)}
    >
      <Cover book={props.book} width={76} />
      <View class="flex-1 gap-1">
        <Text class="text-xs font-semibold text-primary">{t("继续阅读")}</Text>
        <Text class="text-lg font-semibold text-foreground" style={{ numberOfLines: 2 }}>{props.book.title}</Text>
        <Text class="text-sm text-muted-foreground" style={{ numberOfLines: 1 }}>{props.book.author}</Text>
        <View class="mt-2 h-1 overflow-hidden rounded-full bg-foreground/10">
          <View class="h-1 rounded-full bg-primary" style={{ width: `${Math.max(2, progressOf(props.book) * 100)}%` }} />
        </View>
      </View>
    </View>
  );
}

const ORDERS: [PhoneSettings["order"], () => string][] = [["read", () => t("最近阅读")], ["added", () => t("最近添加")], ["title", () => t("标题")], ["author", () => t("作者")]];
const words = signal("");

/** All the books, on the first screen of a phone. */
export function PhoneLibrary() {
  const last = () => words().trim() === "" ? ordered().find((book) => progressOf(book) >= 0 && progressOf(book) < 1) : undefined;
  const shown = () => chosen(words(), settings().order);
  return (
    <Scroll
      testID="phone-library" class="flex-1 bg-background" keyboardDismissMode="on-drag"
      contentStyle={{ paddingTop: safeArea().top + 12, paddingBottom: safeArea().bottom + TABS + 24, paddingLeft: safeArea().left + MARGIN, paddingRight: safeArea().right + MARGIN, gap: 20 }}
    >
      <View class="flex-row items-center justify-between">
        <Text class="font-bold text-foreground" style={{ fontSize: 34 }}>{t("书架")}</Text>
        <View
          role="button" accessibilityLabel={t("同步")} testID="phone-sync-open" class="ml-auto mr-3 items-center justify-center rounded-full bg-muted active:opacity-60"
          style={{ width: 40, height: 40 }} onPress={() => syncOpen.set(true)}
        >
          <Glyph name="sync" size={18} color={token(syncFolder() === "" ? "muted-foreground" : "primary")} />
        </View>
        <View
          role="button" accessibilityLabel={t("打开文件")} testID="phone-add" class="items-center justify-center rounded-full bg-muted active:opacity-60"
          style={{ width: 40, height: 40, opacity: taking() ? 0.5 : 1 }} onPress={() => void takeIn()}
        >
          <Glyph name="plus" size={20} color={token("primary")} />
        </View>
      </View>
      <If when={ordered().length > 0} else={
        <View class="items-center gap-4" style={{ paddingTop: 140 }}>
          <Glyph name="library" size={44} color={token("muted-foreground")} />
          <Text class="text-base text-muted-foreground">{t("这里还没有书")}</Text>
          <View role="button" class="rounded-full bg-primary px-6 py-3 active:opacity-70" onPress={() => void takeIn()}>
            <Text class="text-base font-semibold text-primary-foreground">{t("打开文件")}</Text>
          </View>
        </View>
      }>
        <View class="flex-row items-center gap-3">
          <SearchField value={words()} placeholder={t("搜索书名、作者")} onChange={(value) => words.set(value)} />
          <MenuButton
            accessibilityLabel={t("排序")} title={t("排序")} class="items-center justify-center rounded-xl bg-muted" style={{ width: 44, height: 40 }}
            items={ORDERS.map(([id, label]) => ({ id, label: label(), checked: settings().order === id }))} onSelect={({ id }) => change({ order: id as PhoneSettings["order"] })}
          >
            <Glyph name="sort" size={18} />
          </MenuButton>
        </View>
        <If when={last() !== undefined}><GoOn book={last()!} /></If>
        <If when={shown().length > 0} else={<Text class="pt-16 text-center text-base text-muted-foreground">{t("没有结果")}</Text>}>
          <View class="flex-row flex-wrap" style={{ columnGap: GAP, rowGap: 24 }}>
            <Each of={shown()} key={(book) => book.path}>{(book) => <Tile book={book()} />}</Each>
          </View>
        </If>
      </If>
    </Scroll>
  );
}
