import { t } from "./i18n";
import { Clipboard, computed, effect, keymap, List, signal, Text, View } from "nsh";
import { Menu } from "nsh/desktop";
import { Button, Caption, IconButton, Input, ListItem, toast } from "nsh-omarchy";
import { Pdf } from "ultra-reader-native";
import {
  EXPORT_FORMATS, findNotes, nameOf, HIGHLIGHT_COLORS, HIGHLIGHT_NAMES, HIGHLIGHT_PAINT, notes, notesAs, notesAsMarkdown, renameBookmark, removeBookmark, bookmarkKey,
} from "./notes";
import type { Bookmark, ExportFormat, Highlight, HighlightColor } from "./notes";
import { activeHighlight } from "./reader";
import { currentSpread, documentId, documentKind, documentPath, documentTitle, errorText, jumpToPage } from "./store";

/** From this many notes on, they can be filtered. */
const MANY = 6;

const text = signal("");
const colors = signal<HighlightColor[]>([]);
/** The bookmark that is being renamed, by its key, or an empty text. */
const renaming = signal("");

/** Writes the notes to a file of the reader's choice. */
export async function exportNotes(format: ExportFormat) {
  const kind = EXPORT_FORMATS.find(({ extension }) => extension === format) ?? EXPORT_FORMATS[0];
  const title = documentTitle();
  const content = notesAs(format, title);
  try {
    const name = title.replace(/[\\/:*?"<>|\n]+/g, " ").trim().slice(0, 80) || t("笔记");
    const path = await Pdf.save(t("导出笔记"), `${name}.${format}`, t(kind.name), format, content);
    if (path === "")
      return;
    toast({ id: "exported", title: t("笔记已导出"), description: path, kind: "success", timeout: 2500 });
  } catch (error) {
    toast({ id: "exported", title: t("无法导出笔记"), description: errorText(error), kind: "error" });
  }
}

const keyOf = (item: Bookmark | undefined) => item ? bookmarkKey(item) : "";
const calledOf = (item: Highlight | undefined) => item ? nameOf(item) : "";

/** The marks as the native side writes them into a PDF. */
export function marksForPdf() {
  return JSON.stringify(notes().highlights.map(({ page, rects, style, color, note, lines, width }) => {
    const swatch = HIGHLIGHT_PAINT[color].swatch;
    return { page, rects, style, note, lines, width, color: [1, 3, 5].map((at) => parseInt(swatch.slice(at, at + 2), 16)) };
  }));
}

/** Writes a copy of the PDF in which the marks are annotations, as every other reader shows them. */
export async function saveMarkedCopy() {
  try {
    const name = documentPath().split(/[\\/]/).at(-1)?.replace(/\.pdf$/i, "") ?? documentTitle();
    const path = await Pdf.pickTarget(t("另存为带批注的 PDF"), `${t("{0}（带批注）", name)}.pdf`, "PDF", "pdf");
    if (path === "")
      return;
    await Pdf.saveWithMarks(path, marksForPdf());
    toast({ id: "exported", title: t("已保存带批注的 PDF"), description: path, kind: "success", timeout: 2500 });
  } catch (error) {
    toast({ id: "exported", title: t("无法保存带批注的 PDF"), description: errorText(error), kind: "error" });
  }
}

export function showExportMenu() {
  void Menu.popup([
    {
      label: t("复制为 Markdown"),
      onSelect: () => {
        void Clipboard.writeText(notesAsMarkdown(documentTitle()));
        toast({ id: "copied", title: t("笔记已复制"), description: t("Markdown 格式，可以粘贴到别处。"), kind: "success", timeout: 2000 });
      },
    },
    { type: "separator" as const },
    ...EXPORT_FORMATS.map(({ extension, name }) => ({ label: t("导出为 {0}…", t(name)), onSelect: () => void exportNotes(extension) })),
    ...(documentKind() === "pdf" && notes().highlights.length > 0
      ? [{ type: "separator" as const }, { label: t("另存为带批注的 PDF…"), onSelect: () => void saveMarkedCopy() }] : []),
  ]);
}

function Filter() {
  const used = computed(() => HIGHLIGHT_COLORS.filter((color) => notes().highlights.some((item) => item.color === color)));
  return (
    <View class="gap-2 border-b border-border p-2">
      <Input
        size="small" placeholder={t("筛选笔记")} accessibilityLabel={t("筛选笔记")} value={text()} onChange={({ value }) => text.set(value)}
      />
      <If when={used().length > 1}>
        <View class="flex-row gap-1">
          {used().map((color) => (
            <View
              role="button" accessibilityLabel={t("只看{0}", t(HIGHLIGHT_NAMES[color]))} accessibilityState={{ selected: colors().includes(color) }}
              class={`items-center justify-center rounded-full border ${colors().includes(color) ? "border-foreground" : "border-transparent"} hover:border-muted-foreground`}
              style={{ width: 22, height: 22 }}
              onPress={() => colors.update((chosen) => chosen.includes(color) ? chosen.filter((other) => other !== color) : [...chosen, color])}
            >
              <View class="rounded-full" style={{ width: 14, height: 14, backgroundColor: HIGHLIGHT_PAINT[color].swatch }} />
            </View>
          ))}
        </View>
      </If>
    </View>
  );
}

/** The name of a bookmark, while it is written anew. */
function BookmarkName(props: { bookmark: string; title: string }) {
  const { bookmark } = props;
  const name = signal(props.title);
  keymap.bind("escape", () => renaming.set(""), { when: "always" });
  return (
    <Input
      autoFocus size="small" accessibilityLabel={t("书签名称")} value={name()} onChange={({ value }) => name.set(value)}
      onSubmit={() => {
        if (name().trim() !== "")
          renameBookmark(bookmark, name().trim());
        renaming.set("");
      }}
    />
  );
}

/** The reader's bookmarks and highlights. */
export function NotesList() {
  let lastId = documentId();
  effect(() => {
    if (documentId() === lastId)
      return;
    lastId = documentId();
    text.set("");
    colors.set([]);
    renaming.set("");
  });
  const many = () => notes().bookmarks.length + notes().highlights.length >= MANY;
  const rows = () => {
    const found = many() ? findNotes(notes(), text(), colors()) : findNotes(notes(), "", []);
    return [
      ...found.bookmarks.map((bookmark) => ({ bookmark, highlight: undefined })),
      ...found.highlights.map((highlight) => ({ bookmark: undefined, highlight })),
    ];
  };
  return (
    <View class="flex-1" style={{ minHeight: 0 }}>
      <If when={many()}><Filter /></If>
      <If when={rows().length > 0} else={<View class="flex-1 p-4"><Caption>{t("没有结果")}</Caption></View>}>
        <List
          each={rows()} style={{ flex: 1, minHeight: 0 }} estimatedItemSize={44} contentClass="p-2 gap-1"
          keyExtractor={(row) => row.bookmark ? `bookmark:${bookmarkKey(row.bookmark)}` : `highlight:${row.highlight?.id}`}
        >
          {(row) => (
            <If when={row().bookmark} else={
              <ListItem
                accessibilityLabel={t("高亮：{0}", calledOf(row().highlight))}
                selected={row().highlight?.id === activeHighlight()}
                onPress={() => {
                  jumpToPage((row().highlight?.page ?? 0) + 1);
                  activeHighlight.set(row().highlight?.id ?? "");
                }}
              >
                <View class="self-stretch rounded-full" style={{ width: 3, backgroundColor: HIGHLIGHT_PAINT[row().highlight?.color ?? "yellow"].swatch }} />
                <View class="flex-1 gap-1" style={{ minWidth: 0 }}>
                  <Text class="text-xs text-foreground" style={{ numberOfLines: 2 }}>{calledOf(row().highlight).replace(/\s+/g, " ")}</Text>
                  <If when={(row().highlight?.note ?? "") !== ""}>
                    <Text class="text-xs text-muted-foreground" style={{ numberOfLines: 2 }}>{row().highlight?.note ?? ""}</Text>
                  </If>
                </View>
                <Caption>{`${(row().highlight?.page ?? 0) + 1}`}</Caption>
              </ListItem>
            }>
              <If when={renaming() !== "" && renaming() === keyOf(row().bookmark)} else={
                <ListItem
                  accessibilityLabel={t("书签：{0}", row().bookmark?.title ?? "")}
                  selected={currentSpread().includes(row().bookmark?.page ?? -1)}
                  onPress={() => jumpToPage((row().bookmark?.page ?? 0) + 1)}
                >
                  <Text class="flex-1 text-xs text-foreground" style={{ numberOfLines: 1 }}>{`★ ${row().bookmark?.title ?? ""}`}</Text>
                  <Caption>{`${(row().bookmark?.page ?? 0) + 1}`}</Caption>
                  <IconButton
                    icon="pencil" label={t("重命名第 {0} 页的书签", (row().bookmark?.page ?? 0) + 1)}
                    onPress={() => renaming.set(keyOf(row().bookmark))}
                  />
                  <IconButton
                    icon="x" label={t("移除第 {0} 页的书签", (row().bookmark?.page ?? 0) + 1)}
                    onPress={() => removeBookmark(keyOf(row().bookmark))}
                  />
                </ListItem>
              }>
                <BookmarkName bookmark={keyOf(row().bookmark)} title={row().bookmark?.title ?? ""} />
              </If>
            </If>
          )}
        </List>
      </If>
      <View class="border-t border-border p-2">
        <Button
          label={t("导出笔记…")} icon="download" variant="ghost" size="small"
          onPress={showExportMenu}
        />
      </View>
    </View>
  );
}
