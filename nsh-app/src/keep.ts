import { Storage } from "nsh";
import { toast } from "nsh-omarchy";
import { t } from "./i18n";

/** What could not be written, by its key: on the disk it is older than what the reader sees. */
const behind = new Set<string>();
export const isBehind = (key: string) => behind.has(key);

/** Writes a record of the reader's, and says so when that fails: it would be gone at the next start. */
export async function keepRecord(key: string, value: unknown) {
  try {
    await Storage.setItem(key, JSON.stringify(value));
    behind.delete(key);
  } catch {
    if (behind.size === 0)
      toast({ id: "keep", title: t("无法保存阅读记录"), description: t("存储空间已满或无法写入，最近的改动在退出后会丢失。请先备份，再删除不需要的笔记或记录。"), kind: "error", timeout: 12_000 });
    behind.add(key);
  }
}
