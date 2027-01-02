import { batch, computed, effect, keyboardFrame, safeArea, Scroll, signal, Text, View, windowSize } from "nsh";
import { Progress } from "nsh-omarchy";
import { commonsChoice } from "./commons-dialog";
import { gifts } from "./commons";
import { centre, EntityCard, EntityList, pairing, pick, shownKinds, wayTo } from "./entities";
import { GraphView } from "./graph";
import { t } from "./i18n";
import {
  canJoin, chosen, entities, estimate, graphOf, hasKnowledge, host, known, openKnowledge, partHere, pauseReading, reading, readingFailure, readParts, wayBetween,
} from "./knowledge";
import type { Graph } from "./knowledge";
import { modelChoice } from "./model-choice";
import { costOf, MODEL_SERVICES, modelService, modelServiceOf, modelSettingsOf } from "./models";
import type { ModelServiceId } from "./models";
import { asText, barsShown, books, documentId, documentTitle, jump, leavePanel, open, openPanel, originOf, page, pages, panel, placeOf } from "./phone";
import { Choice, Sheet } from "./phone-sheet";
import { Act, Choose, Field, KeyField } from "./phone-voices";
import { errorText, plainId } from "./store";
import { OTHER_ADDRESS } from "./voices";

/** Who and what a book tells of, on a phone. */

Object.assign(host, {
  id: () => plainId(documentId()),
  title: () => documentTitle(),
  isOpen: () => documentId() !== "" && pages().length > 0,
  here: () => ({ place: asText() ? "" : placeOf(page()), page: asText() ? originOf(page()) : page() }),
  go: (to: number) => jump(to),
  isShown: () => panel() === "knowledge",
});

const view = signal<"list" | "graph">("list");
const starting = signal(false);

export function showKnowledge() {
  panel.set("knowledge");
  void openKnowledge().catch((error: unknown) => readingFailure.set({ id: host.id(), message: errorText(error) }));
}

function Tabs() {
  return (
    <View class="mx-5 mb-2 flex-row rounded-xl bg-muted p-1">
      {([["list", t("列表")], ["graph", t("图谱")]] as const).map(([name, label]) => (
        <View
          role="button" accessibilityLabel={label} accessibilityState={{ selected: view() === name }} onPress={() => view.set(name)}
          class={`flex-1 items-center justify-center rounded-lg ${view() === name ? "bg-background shadow-sm" : ""}`} style={{ height: 34 }}
        >
          <Text class={`text-sm ${view() === name ? "font-semibold text-foreground" : "text-muted-foreground"}`}>{label}</Text>
        </View>
      ))}
    </View>
  );
}

/** What will be read, where it goes and what it may cost. */
function Start() {
  const what = signal<"all" | "here">("all");
  const here = signal(0);
  void partHere().then((part) => here.set(part), () => undefined);
  const unread = () => (known()?.parts ?? []).flatMap((part, number) => part.read ? [] : [number]);
  const parts = () => what() === "all" ? unread() : [here()];
  const id = () => modelService() ?? "anthropic";
  const guess = () => estimate(parts());
  const cost = () => costOf(modelSettingsOf(id()).model, guess().input, guess().output);
  return (
    <View testID="phone-start" class="gap-4 px-5 pb-4">
      <View class="flex-row gap-3">
        <Choice label={t("没读过的全部章节")} selected={what() === "all"} onPress={() => what.set("all")} />
        <Choice label={t("只读当前章")} selected={what() === "here"} onPress={() => what.set("here")} />
      </View>
      <Text class="text-base text-foreground">
        {t("共 {0} 部分，约 {1} 个 token 发出，{2} 个 token 返回。", parts().length, Math.max(1000, Math.round(guess().input / 1000) * 1000).toLocaleString(), Math.max(1000, Math.round(guess().output / 1000) * 1000).toLocaleString())}
      </Text>
      <If when={cost() !== null}><Text class="text-base text-foreground">{t("按公开价格估算约 {0} 美元，实际以服务商账单为准。", Math.max(0.01, cost() ?? 0).toFixed(2))}</Text></If>
      <Text class="text-sm text-muted-foreground">{t("这些章节的正文会发给 {0}（{1}）。随时可以暂停，读完的部分都会留下。", t(modelServiceOf(id())?.name ?? ""), modelSettingsOf(id()).model)}</Text>
      <View class="flex-row gap-3">
        <Act label={t("换模型…")} disabled={false} onPress={() => openPanel("model")} />
        <Act label={t("开始读")} primary disabled={parts().length === 0} onPress={() => {
          const wanted = parts();
          starting.set(false);
          void readParts(wanted);
        }} />
      </View>
    </View>
  );
}

function ReadingState() {
  return (
    <If when={reading()}>
      <View testID="phone-reading" class="mx-5 mb-3 gap-2 rounded-2xl bg-muted p-4">
        <View class="flex-row items-center gap-3">
          <Text class="flex-1 text-sm text-foreground">
            {reading()?.state === "joining" ? t("正在归纳全书…") : reading()?.state === "pausing" ? t("读完手上这几章就停…") : t("正在读《{0}》：{1}/{2}", reading()?.title ?? "", reading()?.done ?? 0, reading()?.wanted ?? 0)}
          </Text>
          <Text role="button" class="text-sm font-semibold text-primary" onPress={pauseReading}>{reading()?.state === "running" ? t("暂停") : t("立即停止")}</Text>
        </View>
        <Progress value={100 * (reading()?.done ?? 0) / Math.max(1, reading()?.wanted ?? 1)} indeterminate={reading()?.state === "joining"} />
        <Text class="text-xs text-muted-foreground">{t("读的时候请让应用留在屏幕上。")}</Text>
      </View>
    </If>
  );
}

function PhoneGraph() {
  const graph = signal<Graph>({ entities: [], relations: [] });
  let turn = 0;
  effect(() => {
    void entities();
    const [way, middle, kinds] = [wayTo(), centre(), shownKinds()];
    const own = ++turn;
    void (way ? wayBetween(way.from, way.to) : graphOf(middle, 1, 36, kinds)).then((found) => own === turn && graph.set(found), () => undefined);
  });
  return (
    <View class="flex-1" style={{ minHeight: 0 }}>
      <GraphView graph={graph()} onPick={pick} onOpen={(id) => batch(() => {
        wayTo.set(null);
        centre.set(id);
      })} />
      <If when={centre() !== "" || wayTo() !== null}>
        <View class="absolute" style={{ left: 16, top: 4 }}>
          <View role="button" accessibilityLabel={t("回到全书")} class="rounded-full bg-muted px-4 active:opacity-60" style={{ height: 36, justifyContent: "center" }} onPress={() => batch(() => {
            centre.set("");
            wayTo.set(null);
          })}><Text class="text-sm text-foreground">{t("回到全书")}</Text></View>
        </View>
      </If>
    </View>
  );
}

export function KnowledgePanel() {
  const more = computed(() => (known()?.parts ?? []).some((part) => !part.read));
  const begin = () => modelService() === null ? openPanel("model") : starting.set(true);
  const leave = () => batch(() => {
    starting.set(false);
    pairing.set(null);
    panel.set("");
  });
  const height = () => windowSize().height * 0.72;
  return (
    <Sheet title={t("知识图谱")} testID="phone-knowledge" toTheEdge onClose={leave}>
      <ReadingState />
      <If when={readingFailure() !== null && reading() === null}><Text class="px-5 pb-3 text-sm text-destructive">{readingFailure()?.message ?? ""}</Text></If>
      <If when={starting()}><Start /></If>
      <If when={!starting() && hasKnowledge()}>
        <If when={chosen() === "" || pairing() !== null}><Tabs /></If>
        <View style={{ height: height() }}>
          <If when={chosen() !== "" && pairing() === null && view() === "list"}>
            <View class="flex-1 px-2" style={{ minHeight: 0, paddingBottom: safeArea().bottom }}>
              <EntityCard
                touch graph onClose={() => chosen.set("")}
                onJump={() => {
                  leave();
                  barsShown.set(false);
                }}
                onBook={(id) => {
                  const book = books().find((other) => other.id === id);
                  if (book)
                    void open(book);
                }}
              />
            </View>
          </If>
          <If when={(chosen() === "" || pairing() !== null) && view() === "list"}><View class="flex-1 px-2" style={{ minHeight: 0 }}><EntityList touch /></View></If>
          <If when={view() === "graph"}>
            <PhoneGraph />
            <If when={chosen() !== ""}>
              <View class="flex-row px-5" style={{ paddingBottom: safeArea().bottom + 8 }}>
                <Act label={t("看“{0}”", entities().find(({ id }) => id === chosen())?.name ?? "")} disabled={false} onPress={() => view.set("list")} />
              </View>
            </If>
          </If>
          <If when={view() === "list" && chosen() === "" && pairing() === null && reading() === null}>
            <View class="flex-row gap-3 px-5 pt-2" style={{ paddingBottom: safeArea().bottom + 8 }}>
              <Act label={t("贡献和获取…")} disabled={false} onPress={() => panel.set("commons")} />
              <If when={more() || canJoin()}><Act label={more() ? t("继续读…") : t("归纳全书")} disabled={false} onPress={() => more() ? begin() : modelService() === null ? openPanel("model") : void readParts([])} /></If>
            </View>
          </If>
        </View>
      </If>
      <If when={!starting() && !hasKnowledge() && reading() === null}>
        <View class="gap-4 px-5" style={{ paddingBottom: safeArea().bottom + 16 }}>
          <Text class="text-base text-foreground">{t("模型一章一章地读，找出人物、地点、事件、事物和它们的关系。")}</Text>
          <Text class="text-base text-muted-foreground">{t("每一条都要附原文，在书里核对不到的会被丢掉。")}</Text>
          <If when={(known()?.parts.length ?? 0) > 0} else={<Text class="text-sm text-muted-foreground">{known() ? t("这份文档里没有可以读的文字，可能是扫描件或漫画。") : t("正在整理章节…")}</Text>}>
            <View class="gap-3">
              <View class="flex-row"><Act label={modelService() === null ? t("连接模型…") : t("开始读…")} primary disabled={false} onPress={begin} /></View>
              <View class="flex-row"><Act label={t("获取别人贡献的…")} disabled={false} onPress={() => panel.set("commons")} /></View>
            </View>
          </If>
        </View>
      </If>
    </Sheet>
  );
}

export function ModelPanel() {
  const { service, draft, key, hasKey, losesKey, busy, failure, show, begin, edit, refresh, use, offered, forgetKey } = modelChoice(leavePanel);
  queueMicrotask(begin);
  return (
    <Sheet title={t("连接模型")} testID="phone-model" toTheEdge onClose={leavePanel}>
      <Scroll class="shrink" keyboardDismissMode="on-drag" contentStyle={{ paddingHorizontal: 20, paddingBottom: Math.max(safeArea().bottom, keyboardFrame().height) + 16, gap: 16 }}>
        <Choose label={t("模型服务")} value={service()} items={MODEL_SERVICES.filter(({ id }) => id !== "ollama").map(({ id, name }) => ({ value: id, label: t(name) }))} onChange={(value) => show(value as ModelServiceId)} />
        <If when={(modelServiceOf(service())?.about ?? "") !== ""}><Text class="px-1 text-sm text-muted-foreground">{t(modelServiceOf(service())?.about ?? "")}</Text></If>
        <KeyField value={key()} hasKey={hasKey()} busy={busy()} onChange={(value) => key.set(value)} onForget={() => void forgetKey()} />
        <Field label={t("服务地址")} value={draft().address} placeholder="https://" onChange={(value) => edit({ address: value })} />
        <If when={losesKey()}><Text class="text-sm text-muted-foreground">{t(OTHER_ADDRESS)}</Text></If>
        <If when={offered().length > 0} else={<Field label={t("模型")} value={draft().model} onChange={(value) => edit({ model: value })} />}>
          <Choose label={t("模型")} value={draft().model} items={offered()} onChange={(value) => edit({ model: value })} />
        </If>
        <Text class="text-xs text-muted-foreground">{t("读书时，正文会一章一章地发给这个服务，费用由你的账号承担。密钥只存在这台手机的钥匙串里，不会进同步。")}</Text>
        <If when={failure() !== ""}><Text class="text-sm text-destructive">{failure()}</Text></If>
        <View class="flex-row gap-3">
          <Act label={t("刷新模型列表")} disabled={busy()} onPress={() => void refresh()} />
          <Act label={t("使用这个模型")} primary disabled={busy()} onPress={() => void use()} />
        </View>
      </Scroll>
    </Sheet>
  );
}

/** Getting what others found in this book needs no model and no key. */
export function CommonsPanel() {
  const { address, offer, found, draft, nothing, busy, failure, begin, look, take, send, back } = commonsChoice();
  queueMicrotask(begin);
  const isOff = () => busy() || address().trim() === "";
  return (
    <Sheet title={t("贡献和获取")} testID="phone-commons" toTheEdge onClose={() => panel.set("knowledge")}>
      <Scroll class="shrink" keyboardDismissMode="on-drag" contentStyle={{ paddingHorizontal: 20, paddingBottom: safeArea().bottom + 16, gap: 20 }}>
        <View class="gap-2">
          <Field label={t("服务器地址")} value={address()} placeholder="https://" onChange={(value) => address.set(value)} />
          <Text class="text-xs text-muted-foreground">{t("服务器程序随 UltraReader 开源，可以自己架设。填好地址之前，什么都不会联网。")}</Text>
        </View>
        <View class="gap-3">
          <Text class="text-base font-semibold text-foreground">{t("获取别人贡献的")}</Text>
          <If when={offer() === "none"}><Text class="text-sm text-muted-foreground">{t("还没有人贡献过《{0}》。", documentTitle())}</Text></If>
          <If when={found()}>
            <Text class="text-base text-foreground">{t("《{0}》：{1} 项、{2} 条关系", found()?.title ?? "", found()?.entities ?? 0, found()?.relations ?? 0)}</Text>
            <Text class="text-sm text-muted-foreground">{t("由 {0} 读出。会和你自己读出的合在一起，随时可以去掉。", found()?.model || t("未知的模型"))}</Text>
          </If>
          <View class="flex-row gap-3">
            <Act label={t("查一查")} disabled={isOff()} onPress={() => void look()} />
            <If when={found()}><Act label={t("合并到这本书")} primary disabled={busy()} onPress={() => void take(found())} /></If>
          </View>
          <If when={known()?.given === true}><View class="flex-row"><Act label={t("去掉别人贡献的")} disabled={busy()} onPress={() => void take(null)} /></View></If>
        </View>
        <View class="gap-3">
          <Text class="text-base font-semibold text-foreground">{t("贡献你读出来的")}</Text>
          <If when={draft()} else={<Text class="text-sm text-muted-foreground">{nothing()}</Text>}>
            <Text class="text-base text-foreground">
              {t("会公开：书名《{0}》、作者、文件指纹、模型名称、{1} 项和 {2} 条关系（名称、别名、说明和出现位置）。", draft()?.title ?? "", draft()?.findings.claims.length ?? 0, draft()?.findings.links.length ?? 0)}
            </Text>
            <Text class="text-sm text-muted-foreground">{t("不会发送：书的原文和引文、你的笔记、阅读记录和密钥。")}</Text>
            <Text class="text-sm text-muted-foreground">{t("贡献的内容按 CC0 公开，任何人都可以自由使用。撤回后服务器会删除，但别人已经获取的收不回来。")}</Text>
            <View class="flex-row"><Act label={t("按 CC0 公开贡献")} disabled={isOff()} onPress={() => void send()} /></View>
          </If>
          {gifts().map((gift) => (
            <View class="flex-row items-center gap-3" style={{ minHeight: 44 }}>
              <Text class="flex-1 text-sm text-muted-foreground" style={{ minWidth: 0, numberOfLines: 1 }}>{t("已贡献《{0}》", gift.title)}</Text>
              <Text role="button" class="p-2 text-base text-primary" onPress={() => { if (!busy()) void back(gift); }}>{t("撤回")}</Text>
            </View>
          ))}
        </View>
        <If when={failure() !== ""}><Text class="text-sm text-destructive">{failure()}</Text></If>
      </Scroll>
    </Sheet>
  );
}
