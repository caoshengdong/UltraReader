// The reader's own keys for what the app does.
import { computed, effect, keymap, Scroll, signal, Storage, Text, View } from "nsh";
import { Button, Caption, Dialog, Shortcut, toast } from "nsh-omarchy";
import { t, tr } from "./i18n";
import { shortcutsOpen } from "./store";

const STORAGE_KEY = "keys";

type Handler = () => unknown;
type Options = { when?: "always" | "notEditing"; repeat?: boolean };

/** The keys the reader chose, by the ones they stand for; empty for a command that shall have none. */
export const ownKeys = signal<Record<string, string>>({});
/** The command, by the key it has at first, whose new key the reader is about to press. */
export const askingFor = signal("");
/** Every key the app binds at first. */
const given = new Set<string>();

/** `mod-shift-g`, as hints have it, the way the keymap has it. */
const bound = (hint: string) => hint.replace(/-/g, "+").replace("period", ".").replace("comma", ",");
const hinted = (key: string) => key.replace(/\+/g, "-").replace(/\.$/, "period").replace(/,$/, "comma");

/** The key that does now what `key` did at first. */
export const keyNow = (key: string) => ownKeys()[key] ?? key;

/** The hint for a command, by the one it has at first. Undefined for one without a key. */
export function hintNow(hint: string | undefined) {
  const key = hint === undefined ? "" : keyNow(bound(hint));
  return key === "" ? undefined : hinted(key);
}

/** Binds a key of the app, or the one the reader chose for it. Call it where a component is made. */
export function bindKey(key: string, handler: Handler, options?: Options) {
  given.add(key);
  const now = computed(() => keyNow(key));
  // A binding goes with the effect it was made in, so it is made anew only when this key is another.
  effect(() => {
    if (now() !== "")
      keymap.bind(now(), () => void handler(), options);
  });
}

const known = (key: string) => SHORTCUTS.some(([, rows]) => rows.some(([hint]) => bound(hint) === key));
const nameOf = (key: string) => t(SHORTCUTS.flatMap(([, rows]) => rows).find(([hint]) => bound(hint) === key)?.[1] ?? "");

function keep(next: Record<string, string>) {
  const own = Object.fromEntries(Object.entries(next).filter(([key, value]) => key !== value));
  ownKeys.set(own);
  Storage.setItem(STORAGE_KEY, JSON.stringify(own)).catch(() => undefined);
}

export async function loadKeys() {
  try {
    const saved: unknown = JSON.parse(await Storage.getItem(STORAGE_KEY) ?? "{}");
    const own: Record<string, string> = {};
    for (const [key, value] of Object.entries(saved as object)) {
      if (known(key) && (value === "" || CHOICES.includes(value)))
        own[key] = value;
    }
    // Two commands on one key would leave one of them without any.
    const taken = Object.values(own).filter((key) => key !== "");
    if (new Set(taken).size === taken.length && taken.every((key) => key in own || !given.has(key)))
      ownKeys.set(own);
  } catch {
    // Unreadable keys are the same as none.
  }
}

/** Gives a command another key. The command that had it gets the one that is free now. */
export function chooseKey(command: string, key: string) {
  const before = keyNow(command);
  if (key === before)
    return;
  const other = key === "" ? undefined : [...given].find((candidate) => candidate !== command && keyNow(candidate) === key);
  if (other !== undefined && !known(other)) {
    toast({ id: "keys", title: t("这个键已经有固定的用处"), description: t("请换一个键。"), kind: "error" });
    return;
  }
  keep({ ...ownKeys(), [command]: key, ...(other === undefined ? {} : { [other]: before }) });
  if (other !== undefined)
    toast({ id: "keys", title: t("两个快捷键已对换"), description: nameOf(other), timeout: 3000 });
}

/** What can be chosen. Return and Tab stay with the controls, and Escape closes things. */
const CHOICES = ["", "shift+", "mod+", "mod+shift+", "alt+", "alt+shift+"].flatMap((held) =>
  [..."abcdefghijklmnopqrstuvwxyz0123456789[];',./\\`", "plus", "minus", "space", "up", "down", "left", "right", "home", "end", "pageup", "pagedown",
    ...Array.from({ length: 12 }, (_, index) => `f${index + 1}`)].map((key) => held + key));

/** Hears the next key for a command. It is there only while one is asked for. */
function KeyListener() {
  const done = (key?: string) => {
    const command = askingFor();
    askingFor.set("");
    if (command !== "" && key !== undefined)
      chooseKey(command, key);
  };
  for (const key of CHOICES) {
    try {
      keymap.bind(key, () => done(key), { when: "always" });
    } catch {
      // The system keeps this one for itself.
    }
  }
  keymap.bind("backspace", () => done(""), { when: "always" });
  keymap.bind("escape", () => done(), { when: "always" });
  return null;
}

/** Everything a key does, by the key it has at first. */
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
    ["f", tr("切换页面适配")], ["c", tr("裁掉或恢复白边")], ["v", tr("按栏阅读或看整页")], ["plus", tr("放大")], ["minus", tr("缩小")], ["mod-1", tr("单页")],
    ["mod-2", tr("双页")], ["mod-3", tr("双页，封面单独一页")], ["mod-shift-m", tr("逐页翻阅 / 连续滚动")], ["n", tr("原色 / 纸色 / 夜间")],
    ["mod-t", tr("显示 / 隐藏侧栏")], ["mod-shift-f", tr("切换全屏")],
  ]],
  [tr("旋转"), [
    ["r", tr("PDF 顺时针旋转")], ["shift-r", tr("PDF 逆时针旋转")], ["mod-r", tr("窗口逆时针旋转")],
    ["mod-shift-r", tr("窗口顺时针旋转")], ["mod-0", tr("窗口方向复位")],
  ]],
  [tr("其他"), [["mod-k", tr("命令面板：命令、章节、文档和页码")], ["mod-b", tr("书架")], ["d", tr("查词")], ["k", tr("知识图谱")], ["mod-o", tr("打开文件")], ["mod-p", tr("打印")], ["mod-w", tr("关闭当前标签页")], ["mod-shift-t", tr("重新打开关闭的标签页")], ["ctrl-tab", tr("下一个标签页（加 Shift 为上一个）")], ["g", tr("开启 / 关闭手势")], ["mod-comma", tr("设置")], ["mod-period", tr("阅读设置")]]],
];

export function ShortcutsDialog() {
  const close = () => {
    askingFor.set("");
    shortcutsOpen.set(false);
  };
  return (
    <Dialog
      title={t("键盘快捷键")} description={t("点一个快捷键，再按下想用的键。")} open={shortcutsOpen()}
      onOpenChange={({ open }) => {
        if (!open)
          close();
      }}
      footer={[
        Object.keys(ownKeys()).length > 0 && <Button label={t("全部复原")} variant="ghost" onPress={() => keep({})} />,
        <Button label={t("知道了")} variant="primary" onPress={close} />,
      ]}
    >
      <If when={askingFor() !== ""}><KeyListener /></If>
      <Scroll style={{ maxHeight: 440 }}>
        <View class="gap-4">
          {SHORTCUTS.map(([title, rows]) => (
            <View class="gap-2">
              <Caption>{t(title)}</Caption>
              {rows.map(([hint, action]) => {
                const key = bound(hint);
                return (
                  <View class="flex-row items-center justify-between gap-8">
                    <Text class="flex-1 text-sm text-foreground">{t(action)}</Text>
                    <View
                      accessibilityLabel={t("更改快捷键：{0}", t(action))} class="cursor-pointer px-1 py-0.5 hover:bg-accent"
                      onPress={() => askingFor.set(askingFor() === key ? "" : key)}
                    >
                      <If
                        when={askingFor() === key}
                        else={<If when={hintNow(hint) !== undefined} else={<Text class="text-xs text-muted-foreground">{t("无")}</Text>}><Shortcut keys={hintNow(hint) ?? ""} /></If>}
                      >
                        <Text class="text-xs text-primary">{t("按下新的键，退格为不设")}</Text>
                      </If>
                    </View>
                  </View>
                );
              })}
            </View>
          ))}
        </View>
      </Scroll>
    </Dialog>
  );
}
