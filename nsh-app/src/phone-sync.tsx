import { signal, Text, View } from "nsh";
import { toast } from "nsh-omarchy";
import { language, t } from "./i18n";
import { chooseSyncFolder, endSync, folderName, keepsFor, sync, syncedAt, syncFolder } from "./in-step";
import { beforeLeaving, documentId, documentKind, jump, page, pageOf } from "./phone";
import { Sheet } from "./phone-sheet";

/** Keeping the phone in step with the reader's computers, through a folder that both reach. */

export const syncOpen = signal(false);

keepsFor({
  // The phone looks no words up and does not count the time. What others tell of that is theirs.
  isBehind: () => false,
  items: () => ({}),
  isItem: () => false,
  isFull: () => false,
  change: () => undefined,
  open: documentId,
  tell: (document) => void (async () => {
    const place = document.place ?? "";
    const there = documentKind() !== "pdf" && place !== "" ? await pageOf(document.id, place) : document.page - 1;
    if (there === null || there === page() || document.id !== documentId())
      return;
    toast({ id: "elsewhere", title: t("在另一台设备上读到了第 {0} 页", there + 1), timeout: 12_000, action: { label: t("跳过去"), onAction: () => { if (document.id === documentId()) jump(there); } } });
  })().catch(() => undefined),
  settle: async () => {
    if (documentId() !== "" && documentKind() === "book")
      await pageOf(documentId(), "");
  },
  stats: () => ({ days: {}, documents: {} }),
  hear: () => undefined,
});

// Where the reader stopped is told once it is written down.
beforeLeaving.push(() => { setTimeout(() => void sync(), 300); });

function Act(props: { label: string; primary?: boolean; onPress: () => void }) {
  return (
    <View role="button" class={`items-center justify-center rounded-xl active:opacity-60 ${props.primary ? "bg-primary" : "bg-muted"}`} style={{ height: 48 }} onPress={props.onPress}>
      <Text class={`text-base font-semibold ${props.primary ? "text-primary-foreground" : "text-foreground"}`}>{props.label}</Text>
    </View>
  );
}

export function SyncSheet() {
  const time = () => new Date(syncedAt()).toLocaleTimeString(language(), { hour: "2-digit", minute: "2-digit" });
  return (
    <Sheet title={t("同步")} testID="phone-sync" onClose={() => syncOpen.set(false)}>
      <View class="gap-4 px-5 pb-3">
        <Text class="text-base text-foreground">{t("进度和笔记会写进你选的文件夹。在电脑上的 UltraReader 里选同一个文件夹，比如 iCloud 云盘里的，两边的记录就会合到一起。书本身不会放进去。")}</Text>
        <If when={syncFolder() !== ""} else={<Act primary label={t("选择同步文件夹…")} onPress={() => void chooseSyncFolder()} />}>
          <View class="gap-1 rounded-2xl bg-muted px-4 py-3">
            <Text class="text-base font-medium text-foreground" style={{ numberOfLines: 1 }}>{folderName()}</Text>
            <Text class="text-sm text-muted-foreground">{syncedAt() > 0 ? t("上次同步：{0}", time()) : t("还没有同步")}</Text>
          </View>
          <Act primary label={t("立即同步")} onPress={() => void sync(true)} />
          <Act label={t("停止同步")} onPress={endSync} />
        </If>
      </View>
    </Sheet>
  );
}
