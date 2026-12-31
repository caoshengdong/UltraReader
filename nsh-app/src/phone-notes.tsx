import { AlertDialog, ContextMenu } from "nsh/base";
import { Clipboard, safeArea, Scroll, signal, Text, token, View } from "nsh";
import { toast } from "nsh-omarchy";
import { t } from "./i18n";
import { Glyph } from "./icons";
import { recall } from "./library";
import { allNotes, bookmarkKey, changeNotes, findNotes, HIGHLIGHT_PAINT, nameOf } from "./notes";
import type { Bookmark, Highlight } from "./notes";
import { books, open } from "./phone";
import { MARGIN, TABS } from "./phone-library";
import { SearchField } from "./phone-search";

/** What was marked and written in all the books of a phone. */

const words = signal("");
/** Counts what was deleted here: the notes themselves tell of no change. */
const changes = signal(0);

/** The notes of each document that has the words, the one written in last first. The text of a PDF that was set anew is a document of its own. */
function found() {
  changes();
  return Object.entries(allNotes()).map(([id, all]) => {
    const text = id.endsWith("~text");
    const book = books().find((other) => other.id !== "" && other.id === (text ? id.slice(0, -5) : id));
    const items = findNotes(all, words(), []);
    return { id, text, book, title: book?.title ?? recall(id)?.title ?? "", ...items, latest: Math.max(0, ...[...items.bookmarks, ...items.highlights].map(({ createdAt }) => createdAt)) };
  }).filter(({ bookmarks, highlights }) => bookmarks.length + highlights.length > 0).sort((a, b) => b.latest - a.latest);
}
type Notes = ReturnType<typeof found>[number];

function Row(props: { of: Notes; page: number; place?: string; name: string; text: string; copied: string; mark: string | null; label: string; note: string }) {
  const remove = async () => {
    const { action } = await AlertDialog.show({
      title: props.mark === null ? t("移除本页书签") : t("删除高亮"), description: props.text,
      actions: [{ id: "keep", label: t("取消"), role: "cancel" }, { id: "remove", label: t("删除"), role: "destructive" }],
    });
    if (action !== "remove")
      return;
    changeNotes({}, [props.name]);
    changes.update((number) => number + 1);
  };
  const copy = async () => {
    await Clipboard.writeText(props.copied);
    toast({ id: "copied", title: t("已复制"), kind: "success", timeout: 1500 });
  };
  const show = () => {
    if (props.of.book)
      void open(props.of.book, props.of.text, { page: props.page, place: props.place ?? "" });
    else
      toast({ id: "gone", title: t("找不到文件"), description: t("再次添加这本书，就能打开这条笔记。"), timeout: 3000 });
  };
  return (
    <ContextMenu
      items={[{ id: "copy", label: t("复制"), icon: "doc.on.doc" }, { id: "remove", label: t("删除"), icon: "trash", destructive: true }]}
      onSelect={({ id }) => void (id === "copy" ? copy() : remove())}
      trigger={
        <View role="button" accessibilityLabel={props.label} class="flex-row gap-3 bg-background py-3 active:opacity-60" onPress={show}>
          <If when={props.mark !== null} else={<Glyph name="bookmark" size={16} color={token("primary")} />}>
            <View class="rounded-full" style={{ width: 4, backgroundColor: props.mark ?? "transparent" }} />
          </If>
          <View class="flex-1 gap-1">
            <Text class="text-base text-foreground" style={{ numberOfLines: 5 }}>{props.text}</Text>
            <If when={props.note !== ""}><Text class="text-sm text-muted-foreground" style={{ numberOfLines: 5 }}>{props.note}</Text></If>
          </View>
          <Text class="text-sm text-muted-foreground">{`${props.page + 1}`}</Text>
        </View>
      }
    />
  );
}

const Marked = (props: { of: Notes; item: Highlight }) => (
  <Row
    of={props.of} page={props.item.page} place={props.item.from} name={`h:${props.of.id}:${props.item.id}`} text={nameOf(props.item)} label={t("高亮：{0}", nameOf(props.item))}
    copied={[nameOf(props.item), props.item.note].filter(Boolean).join("\n\n")} mark={HIGHLIGHT_PAINT[props.item.color].swatch} note={props.item.note}
  />
);
const Kept = (props: { of: Notes; item: Bookmark }) => (
  <Row of={props.of} page={props.item.page} place={props.item.place} name={`b:${props.of.id}:${bookmarkKey(props.item)}`} text={props.item.title} label={t("书签：{0}", props.item.title)} copied={props.item.title} mark={null} note="" />
);

export function PhoneNotes() {
  const shown = () => found();
  return (
    <Scroll
      testID="phone-notes" class="flex-1 bg-background" keyboardDismissMode="on-drag"
      contentStyle={{ paddingTop: safeArea().top + 12, paddingBottom: safeArea().bottom + TABS + 24, paddingLeft: safeArea().left + MARGIN, paddingRight: safeArea().right + MARGIN, gap: 20 }}
    >
      <Text class="font-bold text-foreground" style={{ fontSize: 34 }}>{t("笔记")}</Text>
      <If when={shown().length > 0 || words() !== ""} else={
        <View class="items-center gap-4" style={{ paddingTop: 140 }}>
          <Glyph name="marker" size={44} color={token("muted-foreground")} />
          <Text class="px-6 text-center text-base text-muted-foreground">{t("长按文字，就能划线和写批注。")}</Text>
        </View>
      }>
        <View class="flex-row"><SearchField value={words()} placeholder={t("筛选全部笔记")} onChange={(value) => words.set(value)} /></View>
        <If when={shown().length > 0} else={<Text class="pt-16 text-center text-base text-muted-foreground">{t("没有找到笔记")}</Text>}>
          <Each of={shown()} key={({ id }) => id}>
            {(of) => (
              <View>
                <Text class="pb-1 text-sm font-semibold text-muted-foreground" style={{ numberOfLines: 1 }}>{of().title}</Text>
                <Each of={of().highlights} key={({ id }) => id}>{(item) => <Marked of={of()} item={item()} />}</Each>
                <Each of={of().bookmarks} key={(item) => bookmarkKey(item)}>{(item) => <Kept of={of()} item={item()} />}</Each>
              </View>
            )}
          </Each>
        </If>
      </If>
    </Scroll>
  );
}
