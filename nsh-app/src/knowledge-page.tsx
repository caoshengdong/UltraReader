import { batch, effect, signal, Text, View } from "nsh";
import { Menu } from "nsh/desktop";
import { Button, Caption, Dialog, IconButton, toast } from "nsh-omarchy";
import { centre, EntityCard, EntityList, pairing, pick, ReadingBar, ReadingFailure, shownKinds, wayTo } from "./entities";
import { GraphView } from "./graph";
import { CommonsDialog, commonsOpen } from "./commons-dialog";
import { t } from "./i18n";
import { Glyph } from "./icons";
import {
  canJoin, chosen, entities, estimate, exportKnowledge, forgetKnowledge, graphOf, hasKnowledge, known, knowledgeOpen, openKnowledge, partHere, reading, readParts, wayBetween,
} from "./knowledge";
import type { Graph } from "./knowledge";
import { costOf, modelService, modelServiceOf, modelSettingsOf } from "./models";
import { Choices, interfaceWidth } from "./parts";
import { openSettings } from "./settings-open";
import { afterLeaving, documentTitle, errorText, pages } from "./store";

const startOpen = signal(false);

afterLeaving.push(() => batch(() => {
  knowledgeOpen.set(false);
  startOpen.set(false);
  pairing.set(null);
  wayTo.set(null);
  centre.set("");
}));

export function toggleKnowledge() {
  if (pages().length === 0)
    return;
  knowledgeOpen.update((open) => !open);
  if (knowledgeOpen())
    void openKnowledge().catch((error: unknown) => toast({ id: "knowledge", title: t("无法读取这本书的文字"), description: errorText(error), kind: "error" }));
}

const unread = () => (known()?.parts ?? []).flatMap((part, number) => part.read ? [] : [number]);

/** Starts to read, once a model is there. */
function start() {
  if (modelService() === null)
    openSettings("model", () => startOpen.set(true));
  else
    startOpen.set(true);
}

const rounded = (count: number) => (count > 20000 ? Math.round(count / 10000) * 10000 : Math.max(1000, Math.round(count / 1000) * 1000)).toLocaleString();

/** What will be read, where it goes and what it may cost. Nothing is sent before this was agreed to. */
function StartDialog() {
  const what = signal<"all" | "here" | "on">("all");
  const here = signal(0);
  effect(() => {
    if (startOpen())
      queueMicrotask(() => void partHere().then((part) => here.set(part), () => undefined));
  });
  const parts = () => what() === "all" ? unread() : what() === "here" ? [here()] : unread().filter((part) => part >= here());
  const id = () => modelService() ?? "anthropic";
  const service = () => t(modelServiceOf(id())?.name ?? "");
  const guess = () => estimate(parts());
  const cost = () => costOf(modelSettingsOf(id()).model, guess().input, guess().output);
  return (
    <Dialog
      title={t("用模型读这本书")} open={startOpen()} onOpenChange={({ open }) => startOpen.set(open)}
      footer={[
        <Button label={t("换模型…")} variant="ghost" onPress={() => batch(() => {
          startOpen.set(false);
          openSettings("model", () => startOpen.set(true));
        })} />,
        <Button label={t("取消")} variant="ghost" onPress={() => startOpen.set(false)} />,
        <Button label={t("开始读")} variant="primary" disabled={parts().length === 0} onPress={() => {
          const chosenParts = parts();
          startOpen.set(false);
          void readParts(chosenParts);
        }} />,
      ]}
    >
      <View class="gap-3" testID="start">
        <Choices
          label={t("读哪些章节")} value={what()} onChange={(value) => what.set(value)}
          items={[{ value: "all", label: t("没读过的全部章节") }, { value: "on", label: t("从当前章开始") }, { value: "here", label: t("只读当前章") }]}
        />
        <Text class="text-sm text-foreground">{t("共 {0} 部分，约 {1} 个 token 发出，{2} 个 token 返回。", parts().length, rounded(guess().input), rounded(guess().output))}</Text>
        <If when={cost() !== null}><Text class="text-sm text-foreground">{t("按公开价格估算约 {0} 美元，实际以服务商账单为准。", Math.max(0.01, cost() ?? 0).toFixed(2))}</Text></If>
        <Caption>
          {id() === "ollama" ? t("正文只交给这台电脑上的 {0}，不会联网。", modelSettingsOf(id()).model)
            : t("这些章节的正文会发给 {0}（{1}）。随时可以暂停，读完的部分都会留下。", service(), modelSettingsOf(id()).model)}
        </Caption>
      </View>
    </Dialog>
  );
}

function Welcome() {
  const steps = () => [
    t("模型一章一章地读，找出人物、地点、事件、事物和它们的关系。"),
    t("每一条都要附原文，在书里核对不到的会被丢掉。"),
    t("结果存在这台电脑上：可以按人、事、物跳到对应章节，也可以看知识图谱。"),
  ];
  return (
    <View class="flex-1 items-center justify-center p-8">
      <View class="gap-4" style={{ maxWidth: 460 }}>
        <Glyph name="graph" size={36} />
        <Text class="text-lg font-semibold text-foreground">{t("看清这本书里的人、事、物")}</Text>
        <View class="gap-2">{steps().map((step) => <Text class="text-sm text-muted-foreground">{step}</Text>)}</View>
        <If when={(known()?.parts.length ?? 0) > 0} else={<Text class="text-sm text-muted-foreground">{known() ? t("这份文档里没有可以读的文字，可能是扫描件或漫画。") : t("正在整理章节…")}</Text>}>
          <View class="flex-row flex-wrap gap-2">
            <Button variant="primary" label={modelService() === null ? t("连接模型…") : t("开始读…")} disabled={reading() !== null} onPress={start} />
            <Button label={t("获取别人贡献的…")} onPress={() => commonsOpen.set(true)} />
          </View>
        </If>
      </View>
    </View>
  );
}

const NOTHING: Graph = { entities: [], relations: [] };
const MOST = 60;

function GraphArea() {
  const graph = signal<Graph>(NOTHING);
  const steps = signal<"1" | "2">("1");
  let turn = 0;
  effect(() => {
    // It grows while the book is read.
    void entities();
    const [way, middle, kinds, far] = [wayTo(), centre(), shownKinds(), Number(steps())];
    const own = ++turn;
    void (way ? wayBetween(way.from, way.to) : graphOf(middle, far, MOST, kinds)).then((found) => {
      if (own === turn)
        graph.set(found);
    }, () => own === turn && graph.set(NOTHING));
  });
  const nameOf = (id: string) => entities().find((one) => one.id === id)?.name ?? "";
  const isWhole = () => centre() === "" && wayTo() === null;
  const whole = () => batch(() => {
    centre.set("");
    wayTo.set(null);
  });
  const about = () => {
    const way = wayTo();
    return way ? t("{0} 和 {1} 的联系", nameOf(way.from), nameOf(way.to)) : centre() !== "" ? t("以 {0} 为中心", nameOf(centre()))
      : entities().length > graph().entities.length ? t("最重要的 {0} 项，共 {1} 项", graph().entities.length, entities().length) : t("全部 {0} 项", graph().entities.length);
  };
  return (
    <View class="flex-1" style={{ minWidth: 0, minHeight: 0 }}>
      <View class="flex-row items-center gap-2 px-3 py-2" style={{ minHeight: 40 }}>
        <Caption>{about()}</Caption>
        <View class="flex-1" />
        <If when={centre() !== "" && wayTo() === null}>
          <Choices small label={t("看多远")} value={steps()} onChange={(value) => steps.set(value)} items={[{ value: "1", label: t("直接相关") }, { value: "2", label: t("再远一层") }]} />
        </If>
        <If when={!isWhole()}><Button size="small" label={t("回到全书")} onPress={whole} /></If>
      </View>
      <If when={graph().entities.length > 0} else={<View class="flex-1 items-center justify-center"><Caption>{wayTo() ? t("六步之内没有联系") : t("没有结果")}</Caption></View>}>
        <GraphView graph={graph()} onPick={pick} onOpen={(id) => batch(() => {
          wayTo.set(null);
          centre.set(id);
          chosen.set(id);
        })} />
      </If>
    </View>
  );
}

function showMenu() {
  void Menu.popup([
    { label: t("导出为 Markdown…"), onSelect: () => void exportKnowledge("md") },
    { label: t("导出为 JSON…"), onSelect: () => void exportKnowledge("json") },
    { type: "separator" as const },
    { label: t("换模型…"), onSelect: () => openSettings("model") },
    { label: t("清除这本书的知识图谱…"), onSelect: () => forgetting.set(true) },
  ]);
}

const forgetting = signal(false);

function ForgetDialog() {
  return (
    <Dialog
      title={t("清除这本书的知识图谱？")} description={t("读出来的内容、你的合并和删减都会没有，再要就得重新读。")} open={forgetting()} onOpenChange={({ open }) => forgetting.set(open)}
      footer={[
        <Button label={t("取消")} variant="ghost" onPress={() => forgetting.set(false)} />,
        <Button label={t("清除")} variant="danger" onPress={() => {
          forgetting.set(false);
          void forgetKnowledge();
        }} />,
      ]}
    />
  );
}

/** People, events and things in a list, the graph of them, and everything about the chosen one. */
export function KnowledgePage() {
  const wide = () => interfaceWidth() >= 860;
  const back = () => knowledgeOpen.set(false);
  const progress = () => {
    const about = known();
    const read = about?.parts.filter((part) => part.read).length ?? 0;
    return about ? t("已读 {0}/{1} 部分 · {2} 项 · {3} 条关系", read, about.parts.length, about.entities, about.relations) : "";
  };
  return (
    <View testID="knowledge" class="flex-1 bg-background" style={{ minHeight: 0 }}>
      <View class="flex-row items-center gap-3 border-b border-border px-4 py-2">
        <Text class="text-base font-semibold text-foreground" style={{ flexShrink: 1, numberOfLines: 1 }}>{documentTitle()}</Text>
        <Caption>{progress()}</Caption>
        <View class="flex-1" />
        <If when={hasKnowledge() && reading() === null && (unread().length > 0 || canJoin())}>
          <Button label={unread().length > 0 ? t("继续读…") : t("归纳全书")} onPress={() => unread().length > 0 ? start() : modelService() === null ? openSettings("model", () => void readParts([])) : void readParts([])} />
        </If>
        <If when={hasKnowledge()}><Button label={t("贡献和获取…")} onPress={() => commonsOpen.set(true)} /></If>
        <IconButton icon="menu" label={t("更多")} onPress={() => showMenu()} />
        <IconButton icon="x" label={t("关闭知识图谱")} onPress={back} />
      </View>
      <ReadingBar />
      <ReadingFailure />
      <If when={hasKnowledge()} else={<Welcome />}>
        <View class="flex-1 flex-row" style={{ minHeight: 0 }}>
          <If when={wide() || chosen() === ""}><View class="border-r border-border" style={{ width: 252 }}><EntityList /></View></If>
          <GraphArea />
          <If when={chosen() !== ""}><View class="border-l border-border" style={{ width: 304 }}><EntityCard graph onJump={back} onClose={() => chosen.set("")} /></View></If>
        </View>
      </If>
      <StartDialog />
      <ForgetDialog />
      <CommonsDialog />
    </View>
  );
}
