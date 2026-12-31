import { batch, effect, signal, Text, View } from "nsh";
import { Button, Caption, Dialog, Input, toast } from "nsh-omarchy";
import { draftOf, give, gifts, offerOf, serverAddress, setServer, takeBack, takeOffer } from "./commons";
import type { Gift, Offer } from "./commons";
import { t } from "./i18n";
import { host, known } from "./knowledge";
import { errorText } from "./store";

export const commonsOpen = signal(false);

/** Getting what others found in this book, and giving one's own. */
export function commonsChoice() {
  const address = signal("");
  const offer = signal<Offer | "none" | null>(null);
  const draft = signal<Awaited<ReturnType<typeof draftOf>> | null>(null);
  const nothing = signal("");
  const busy = signal(false);
  const failure = signal("");
  /** What there is to give, which changes with what is known of the book. */
  const redraw = () => void draftOf().then((found) => batch(() => {
    draft.set(found);
    nothing.set("");
  }), (error: unknown) => batch(() => {
    draft.set(null);
    nothing.set(errorText(error));
  }));
  const begin = () => {
    batch(() => {
      address.set(serverAddress());
      offer.set(null);
      failure.set("");
    });
    redraw();
  };
  const attempt = async (work: () => Promise<void>) => {
    busy.set(true);
    failure.set("");
    try {
      setServer(address());
      await work();
    } catch (error) {
      failure.set(errorText(error));
    } finally {
      busy.set(false);
    }
  };
  const look = () => attempt(async () => { offer.set(await offerOf(host.id()) ?? "none"); });
  const found = () => {
    const now = offer();
    return now === null || now === "none" ? null : now;
  };
  const take = (one: Offer | null) => attempt(async () => {
    await takeOffer(one);
    offer.set(null);
    toast({ id: "commons", title: one ? t("已合并别人贡献的内容") : t("已去掉别人贡献的内容"), kind: "success", timeout: 2500 });
  });
  const send = () => attempt(async () => {
    const mine = draft();
    if (!mine)
      return;
    const state = await give(mine.text, mine.title);
    toast({
      id: "commons", title: t("谢谢你的贡献"), kind: "success", timeout: 4000,
      description: state === "accepted" ? t("别人现在就能获取。") : t("服务器的管理者看过之后，别人才能获取。"),
    });
  });
  const back = (gift: Gift) => attempt(async () => {
    await takeBack(gift);
    toast({ id: "commons", title: t("已撤回"), kind: "success", timeout: 2500 });
  });
  return { address, offer, found, draft, nothing, busy, failure, begin, redraw, look, take, send, back };
}

export function CommonsDialog() {
  const { address, offer, found, draft, nothing, busy, failure, begin, redraw, look, take, send, back } = commonsChoice();
  effect(() => {
    if (commonsOpen())
      queueMicrotask(begin);
  });
  // The book may be read meanwhile. What the reader has typed and found stays.
  effect(() => {
    void known();
    if (commonsOpen())
      queueMicrotask(redraw);
  });
  return (
    <Dialog
      title={t("贡献和获取")} open={commonsOpen()} onOpenChange={({ open }) => commonsOpen.set(open)}
      footer={<Button label={t("关闭")} variant="ghost" onPress={() => commonsOpen.set(false)} />}
    >
      <View class="gap-4" testID="commons">
        <View class="gap-1">
          <Caption>{t("服务器地址")}</Caption>
          <Input class="self-stretch" accessibilityLabel={t("服务器地址")} placeholder="https://" value={address()} onChange={({ value }) => address.set(value)} />
          <Caption>{t("服务器程序随 UltraReader 开源，可以自己架设。填好地址之前，什么都不会联网。")}</Caption>
        </View>

        <View class="gap-2">
          <Text class="text-sm font-semibold text-foreground">{t("获取别人贡献的")}</Text>
          <If when={offer() === "none"}><Caption>{t("还没有人贡献过《{0}》。", host.title())}</Caption></If>
          <If when={found()}>
            <Text class="text-sm text-foreground">{t("《{0}》：{1} 项、{2} 条关系", found()?.title ?? "", found()?.entities ?? 0, found()?.relations ?? 0)}</Text>
            <Caption>{t("由 {0} 读出。会和你自己读出的合在一起，随时可以去掉。", found()?.model || t("未知的模型"))}</Caption>
          </If>
          <View class="flex-row flex-wrap gap-2">
            <Button size="small" label={t("查一查")} disabled={busy() || address().trim() === ""} onPress={() => void look()} />
            <If when={found()}><Button size="small" variant="primary" label={t("合并到这本书")} disabled={busy()} onPress={() => void take(found())} /></If>
            <If when={known()?.given === true}><Button size="small" variant="ghost" label={t("去掉别人贡献的")} disabled={busy()} onPress={() => void take(null)} /></If>
          </View>
        </View>

        <View class="gap-2">
          <Text class="text-sm font-semibold text-foreground">{t("贡献你读出来的")}</Text>
          <If when={draft()} else={<Caption>{nothing()}</Caption>}>
            <Text class="text-sm text-foreground">
              {t("会公开：书名《{0}》、作者、文件指纹、模型名称、{1} 项和 {2} 条关系（名称、别名、说明和出现位置）。", draft()?.title ?? "", draft()?.findings.claims.length ?? 0, draft()?.findings.links.length ?? 0)}
            </Text>
            <Caption>{t("不会发送：书的原文和引文、你的笔记、阅读记录和密钥。")}</Caption>
            <Caption>{t("贡献的内容按 CC0 公开，任何人都可以自由使用。撤回后服务器会删除，但别人已经获取的收不回来。")}</Caption>
            <Button class="self-start" size="small" label={t("按 CC0 公开贡献")} disabled={busy() || address().trim() === ""} onPress={() => void send()} />
          </If>
          {gifts().map((gift) => (
            <View class="flex-row items-center gap-2">
              <Text class="flex-1 text-xs text-muted-foreground" style={{ minWidth: 0, numberOfLines: 1 }}>{t("已贡献《{0}》", gift.title)}</Text>
              <Button size="small" variant="ghost" label={t("撤回")} disabled={busy()} onPress={() => void back(gift)} />
            </View>
          ))}
        </View>
        <If when={failure() !== ""}><Text class="text-sm text-destructive">{failure()}</Text></If>
      </View>
    </Dialog>
  );
}
