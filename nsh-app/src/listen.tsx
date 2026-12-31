import { t } from "./i18n";
import { computed, effect, keymap, Scroll, signal, Text, View } from "nsh";
import type { ViewProps, ViewRef } from "nsh";
import { Menu } from "nsh/desktop";
import { Button, Caption, Dialog, IconButton, Input, Select, toast } from "nsh-omarchy";
import { Speech } from "ultra-reader-native";
import { Cover } from "./bookshelf";
import { chapterAt, chapters } from "./chapters";
import { Glyph, GlyphButton } from "./icons";
import type { GlyphName } from "./icons";
import { Choices, interfaceWidth, TOP_BAR_HEIGHT, WindowButtonsSpace } from "./parts";
import {
  chosenVoices, listenAt, listenToChapter, pageLanguage, pauseSpeech, rate, RATES, restart, said, saidLanguage, sentences, setRate, setSleep, sleep, SLEEP,
  sleepName, speaks, step, stopSpeech, toggleSpeech, voiceFor, voices,
} from "./speech";
import { documentPath, documentTitle, errorText, pages, readerSize, speech, SPEECH_BAR_HEIGHT } from "./store";
import {
  base64, chooseService, chooseSystem, keyOf, nameOf, playFile, serviceOf, SERVICES, settingsOf, source, synthesize, voicesAt,
} from "./voices";
import type { ServiceId, ServiceSettings, ServiceVoice } from "./voices";

/** The player over the whole window. */
export const listenOpen = signal(false);
export const voicesOpen = signal(false);

const language = computed(() => sentences().length > 0 ? saidLanguage() : pageLanguage());
const book = () => ({ path: documentPath(), title: documentTitle(), author: "" });
const chapterName = () => chapters()[chapterAt(said().page)]?.title.trim() ?? "";
const sentence = () => sentences()[said().index]?.text ?? "";
const isPlaying = () => speech() === "playing";

/** Whose voice it is, in a few words. */
export function voiceName() {
  const id = source();
  if (id !== "system")
    return t(serviceOf(id)!.name);
  return voiceFor(language(), voices(), chosenVoices()) || t("系统声音");
}

const popRates = () => void Menu.popup(RATES.map((value) => ({ label: `${value}×`, checked: value === rate(), onSelect: () => setRate(value) })));
const popSleep = () => void Menu.popup(SLEEP.map((value) => ({ label: sleepName(value), checked: value === sleep(), onSelect: () => setSleep(value) })));

/** The round button in the middle. */
function PlayButton(props: { size: number }) {
  return (
    <View
      role="button" accessibilityLabel={isPlaying() ? t("暂停朗读") : t("继续朗读")} class="items-center justify-center rounded-full bg-primary hover:opacity-90 active:opacity-75"
      style={{ width: props.size, height: props.size }} onPress={toggleSpeech}
    >
      <Glyph name={isPlaying() ? "pause" : "play"} color="#ffffff" size={Math.round(props.size / 2.2)} />
    </View>
  );
}

/** What is read aloud, below the pages and below the library: a press opens the player. */
export function SpeechBar() {
  const roomy = () => interfaceWidth() >= 820;
  keymap.bind("space", toggleSpeech);
  keymap.bind("alt+down", () => void step(1));
  keymap.bind("alt+up", () => void step(-1));
  return (
    <View testID="speech-bar" class="flex-row items-center gap-3 border-t border-border bg-card px-4" style={{ height: SPEECH_BAR_HEIGHT }}>
      <View
        role="button" accessibilityLabel={t("打开播放页")} class="flex-1 flex-row items-center gap-3" style={{ minWidth: 0 }} onPress={() => listenOpen.set(true)}
      >
        <Cover middle book={book()} box={{ width: 32, height: 46 }} />
        <View class="flex-1" style={{ minWidth: 0 }}>
          <Text class="text-sm text-foreground" style={{ numberOfLines: 1 }}>{sentence()}</Text>
          <Text class="text-xs text-muted-foreground" style={{ numberOfLines: 1 }}>{[documentTitle(), chapterName()].filter(Boolean).join(" · ")}</Text>
        </View>
      </View>
      <View class="flex-row items-center gap-2">
        <GlyphButton name="back" label={t("上一句")} onPress={() => void step(-1)} />
        <PlayButton size={36} />
        <GlyphButton name="forward" label={t("下一句")} onPress={() => void step(1)} />
      </View>
      <View class={`flex-row items-center justify-end gap-1 ${roomy() ? "flex-1" : ""}`}>
        <If when={roomy()}>
          <Button class="self-center" size="small" variant="ghost" label={`${rate()}×`} accessibilityLabel={`${t("朗读速度")}：${rate()}×`} onPress={popRates} />
          <Button class="self-center" size="small" variant="ghost" label={sleepName(sleep())} accessibilityLabel={`${t("定时停止")}：${sleepName(sleep())}`} onPress={popSleep} />
          <Button class="self-center" size="small" variant="ghost" label={voiceName()} accessibilityLabel={`${t("朗读的声音")}：${voiceName()}`} onPress={() => voicesOpen.set(true)} />
        </If>
        <GlyphButton name="close" label={t("停止朗读")} onPress={stopSpeech} />
      </View>
    </View>
  );
}

/** A choice of the player: a sign, and what is chosen below it. */
function Setting(props: { glyph?: GlyphName; sign?: string; name: string; value: string; onPress: () => void }) {
  return (
    <View
      role="button" accessibilityLabel={`${props.name}：${props.value}`} class="flex-1 items-center gap-1 rounded-xl py-2 hover:bg-foreground/5 active:bg-foreground/10"
      style={{ minWidth: 0 }} onPress={props.onPress}
    >
      <View class="items-center justify-center" style={{ height: 24 }}>
        {props.glyph ? <Glyph name={props.glyph} size={20} /> : <Text class="text-base font-semibold text-foreground">{props.sign ?? ""}</Text>}
      </View>
      <Text class="px-1 text-xs text-muted-foreground" style={{ numberOfLines: 1 }}>{props.value}</Text>
    </View>
  );
}

function Controls(props: { cover: number }) {
  let width = 1;
  const pointed = signal<number | null>(null);
  const share = () => pages().length < 2 ? 0 : said().page / (pages().length - 1);
  const pageAt = (x: number) => Math.max(0, Math.min(pages().length - 1, Math.round(x / Math.max(1, width) * (pages().length - 1))));
  return (
    <View class="items-center gap-6" style={{ width: 380 }}>
      <Cover book={book()} box={{ width: Math.round(props.cover * 0.69), height: props.cover }} />
      <View class="items-center gap-1 self-stretch">
        <Text class="font-bold text-foreground" style={{ fontSize: 20, lineHeight: 28, numberOfLines: 2, textAlign: "center" }}>{documentTitle()}</Text>
        <Text class="text-sm text-muted-foreground" style={{ numberOfLines: 1, textAlign: "center" }}>{chapterName()}</Text>
      </View>
      <View class="gap-2 self-stretch">
        <View
          testID="listen-progress" accessibilityLabel={t("第 {0} 页，共 {1} 页", said().page + 1, pages().length)} class="justify-center" style={{ height: 16, cursor: "pointer" }}
          onLayout={({ bounds }) => { width = bounds.size.width; }} onMouseMove={({ position }) => pointed.set(pageAt(position.x))} onMouseLeave={() => pointed.set(null)}
          onPress={({ position }) => void listenAt(pageAt(position.x))}
        >
          <View class="rounded-full bg-foreground/10" style={{ height: 5, pointerEvents: "none" }}>
            <View class="rounded-full bg-primary" style={{ height: 5, width: `${share() * 100}%` }} />
          </View>
        </View>
        <View class="flex-row justify-between">
          <Caption>{t("第 {0} 页", (pointed() ?? said().page) + 1)}</Caption>
          <Caption>{`${Math.round((pointed() === null ? share() : (pointed() ?? 0) / Math.max(1, pages().length - 1)) * 100)}%`}</Caption>
        </View>
      </View>
      <View class="flex-row items-center gap-5">
        <GlyphButton name="previous" label={t("上一章")} onPress={() => listenToChapter(-1)} />
        <GlyphButton name="rewind" label={t("上一句")} onPress={() => void step(-1)} />
        <PlayButton size={64} />
        <GlyphButton name="ahead" label={t("下一句")} onPress={() => void step(1)} />
        <GlyphButton name="next" label={t("下一章")} onPress={() => listenToChapter(1)} />
      </View>
      <View class="flex-row gap-2 self-stretch">
        <Setting sign={`${rate()}×`} name={t("朗读速度")} value={t("倍速")} onPress={popRates} />
        <Setting glyph="timer" name={t("定时停止")} value={sleepName(sleep())} onPress={popSleep} />
        <Setting glyph="headphones" name={t("朗读的声音")} value={voiceName()} onPress={() => voicesOpen.set(true)} />
      </View>
    </View>
  );
}

/** What is said on this page, as the words of a song go by: a press goes on from there. */
function Script() {
  const rows = new Map<number, ViewRef>();
  effect(() => {
    const { index } = said();
    sentences();
    setTimeout(() => rows.get(index)?.reveal(), 60);
  });
  return (
    <Scroll style={{ flex: 1, minHeight: 0 }} contentStyle={{ paddingVertical: 40, gap: 4 }} testID="script">
      {sentences().map((item, index) => {
          const now = () => said().index === index;
          return (
            <View
              role="button" accessibilityLabel={item.text} class="rounded-xl px-4 py-2 hover:bg-foreground/5" onPress={() => void listenAt(said().page, index)}
              ref={(node: ViewRef) => { rows.set(index, node); }}
            >
              <Text class={now() ? "font-semibold text-foreground" : "text-muted-foreground"} style={{ fontSize: now() ? 20 : 17, lineHeight: 30 }}>{item.text}</Text>
            </View>
          );
        })}
    </Scroll>
  );
}

function ChapterList() {
  return (
    <Scroll style={{ flex: 1, minHeight: 0 }} contentStyle={{ paddingVertical: 16 }}>
      {chapters().map((chapter, index) => {
        const here = () => chapterAt(said().page) === index;
        return (
          <View
            role="button" accessibilityLabel={chapter.title} accessibilityState={{ selected: here() }} class="flex-row items-center gap-3 rounded-lg px-4 hover:bg-foreground/5"
            style={{ height: 40 }} onPress={() => void listenAt(chapter.page)}
          >
            <Text class={`flex-1 text-sm ${here() ? "font-semibold text-primary" : "text-foreground"}`} style={{ numberOfLines: 1 }}>{chapter.title.trim()}</Text>
            <Caption>{`${chapter.page + 1}`}</Caption>
          </View>
        );
      })}
    </Scroll>
  );
}

/** The player: the book, what is being said, and all there is to choose. */
export function ListenPage() {
  const beside = signal<"script" | "chapters">("script");
  const wide = () => interfaceWidth() >= 900;
  return (
    <View testID="listen" class="flex-1 bg-background">
      <View desktop={{ windowDrag: true }} class="flex-row items-center px-3" style={{ height: TOP_BAR_HEIGHT }}>
        <WindowButtonsSpace side="left" />
        <IconButton class="self-center" icon="chevron-down" label={t("收起播放页")} onPress={() => listenOpen.set(false)} />
        <View class="flex-1" />
        <GlyphButton name="close" label={t("停止朗读")} onPress={stopSpeech} />
        <WindowButtonsSpace side="right" />
      </View>
      <View class="flex-1 flex-row justify-center gap-12 px-8 pb-6" style={{ minHeight: 0 }}>
        <View class="items-center justify-center"><Controls cover={Math.max(120, Math.min(300, readerSize().height - 400))} /></View>
        <If when={wide()}>
          <View class="flex-1" style={{ maxWidth: 620, minHeight: 0 }}>
            <If when={chapters().length > 1}>
              <View class="flex-row justify-center"><Choices
                label={t("播放页内容")} value={beside()} onChange={(value) => beside.set(value)}
                items={[{ value: "script", label: t("文稿") }, { value: "chapters", label: t("目录") }]}
              /></View>
            </If>
            <If when={beside() === "script"} else={<ChapterList />}><Script /></If>
          </View>
        </If>
      </View>
    </View>
  );
}

function Field(props: { label: string; children?: ViewProps["children"] }) {
  return <View class="gap-1"><Caption>{props.label}</Caption>{props.children}</View>;
}

/** Where the voice is chosen, and where a service gets its key. */
export function VoicesDialog() {
  const chosen = signal<"system" | ServiceId>("system");
  const draft = signal<ServiceSettings>({ address: "", model: "", voice: "" });
  const key = signal("");
  const hasKey = signal(false);
  const found = signal<ServiceVoice[]>([]);
  const busy = signal(false);
  const failure = signal("");
  const kept = signal(0);
  const service = () => chosen() === "system" ? undefined : serviceOf(chosen());
  let shown = 0;
  const show = (id: "system" | ServiceId) => {
    const own = ++shown;
    chosen.set(id);
    failure.set("");
    key.set("");
    hasKey.set(false);
    found.set([]);
    if (id === "system")
      return;
    draft.set(settingsOf(id));
    void keyOf(id).then((known) => own === shown && hasKey.set(known !== ""), () => undefined);
  };
  effect(() => {
    if (voicesOpen()) {
      queueMicrotask(() => {
        show(source());
        void Speech.keptSize().then((size) => kept.set(size), () => undefined);
        if (voices().length === 0)
          void Speech.voices().then((list) => voices.set(JSON.parse(list)), () => undefined);
      });
    }
  });
  const edit = (change: Partial<ServiceSettings>) => draft.set({ ...draft(), ...change });
  const theKey = async (id: ServiceId) => key().trim() || await keyOf(id).catch(() => "");
  /** Does something that may fail, and tells why it did. */
  const attempt = async (work: () => Promise<void>) => {
    busy.set(true);
    failure.set("");
    try {
      await work();
    } catch (error) {
      const message = errorText(error);
      failure.set(message.includes("missing: secret-tool") ? t("请先安装 libsecret（secret-tool），密钥要存进系统的密码库。") : message);
    } finally {
      busy.set(false);
    }
  };
  const refresh = () => attempt(async () => {
    const id = chosen() as ServiceId;
    const list = await voicesAt(id, draft(), await theKey(id));
    found.set(list);
    if (list.length > 0 && !list.some((voice) => voice.id === draft().voice))
      edit({ voice: list[0].id });
  });
  const hear = () => attempt(async () => {
    const id = chosen() as ServiceId;
    const text = t("你好，这是朗读的声音。");
    pauseSpeech();
    const sound = await synthesize(id, { settings: draft(), key: await theKey(id), text, language: "" });
    await playFile(await Speech.keep(nameOf(id, draft(), text), base64(sound)), rate());
  });
  const use = () => attempt(async () => {
    const id = chosen();
    if (id === "system") {
      chooseSystem();
    } else {
      if (serviceOf(id)!.needsKey && await theKey(id) === "")
        throw new Error(t("还没有填密钥"));
      if (draft().voice === "")
        throw new Error(t("还没有选声音"));
      await chooseService(id, draft(), await theKey(id));
    }
    voicesOpen.set(false);
    restart();
  });
  const own = () => voices().filter((voice) => speaks(voice, language()))
    .map(({ name }) => ({ value: name, label: name })).filter((item, index, all) => all.findIndex(({ value }) => value === item.value) === index);
  const offered = () => {
    const list = found().length > 0 ? found() : service()?.voices ?? [];
    const items = list.map(({ id, name }) => ({ value: id, label: name }));
    return draft().voice === "" || items.some(({ value }) => value === draft().voice) ? items : [{ value: draft().voice, label: draft().voice }, ...items];
  };
  return (
    <Dialog
      title={t("朗读的声音")} open={voicesOpen()} onOpenChange={({ open }) => voicesOpen.set(open)}
      footer={[
        <Button label={t("试听")} variant="ghost" disabled={busy() || chosen() === "system"} onPress={() => void hear()} />,
        <Button label={t("取消")} variant="ghost" onPress={() => voicesOpen.set(false)} />,
        <Button label={t("使用这个声音")} variant="primary" disabled={busy()} onPress={() => void use()} />,
      ]}
    >
      <View class="gap-3" testID="voices">
        <Field label={t("声音来源")}>
          <Select
            class="self-stretch" accessibilityLabel={t("声音来源")} value={chosen()} onChange={({ value }) => show(value as "system" | ServiceId)}
            items={[{ value: "system", label: t("系统声音") }, ...SERVICES.map(({ id, name }) => ({ value: id, label: t(name) }))]}
          />
        </Field>
        <If when={chosen() === "system"}>
          <If when={own().length > 0} else={<Caption>{t("系统里没有适合这种语言的声音。")}</Caption>}>
            <Field label={t("声音")}>
              <Select
                class="self-stretch" searchable={own().length > 12} accessibilityLabel={t("声音")} value={voiceFor(language(), voices(), chosenVoices())} items={own()}
                onChange={({ value }) => chosenVoices.update((all) => ({ ...all, [language()]: value }))}
              />
            </Field>
          </If>
        </If>
        <If when={chosen() !== "system"}>
          <Caption>{t(service()?.about ?? "")}</Caption>
          <Field label={t("服务地址")}>
            <Input class="self-stretch" accessibilityLabel={t("服务地址")} placeholder="https://" value={draft().address} onChange={({ value }) => edit({ address: value })} />
          </Field>
          <If when={chosen() !== "local"}>
            <Field label={t("密钥（API Key）")}>
              <Input
                masked class="self-stretch" accessibilityLabel={t("密钥（API Key）")} placeholder={hasKey() ? t("已保存，留空则不变") : ""} value={key()}
                onChange={({ value }) => key.set(value)}
              />
            </Field>
          </If>
          <If when={chosen() !== "azure"}>
            <Field label={t("模型")}>
              <If when={(service()?.models.length ?? 0) > 1} else={<Input class="self-stretch" accessibilityLabel={t("模型")} value={draft().model} onChange={({ value }) => edit({ model: value })} />}>
                <Select class="self-stretch" accessibilityLabel={t("模型")} value={draft().model} items={(service()?.models ?? []).map((value) => ({ value, label: value }))} onChange={({ value }) => edit({ model: value })} />
              </If>
            </Field>
          </If>
          <Field label={t("声音")}>
            <View class="flex-row items-center gap-2">
              <View class="flex-1" style={{ minWidth: 0 }}>
                <If when={offered().length > 1} else={<Input class="self-stretch" accessibilityLabel={t("声音")} value={draft().voice} onChange={({ value }) => edit({ voice: value })} />}>
                  <Select class="self-stretch" searchable accessibilityLabel={t("声音")} value={draft().voice} items={offered()} onChange={({ value }) => edit({ voice: value })} />
                </If>
              </View>
              <If when={service()?.list !== undefined}><Button class="self-center" label={t("刷新声音列表")} disabled={busy()} onPress={() => void refresh()} /></If>
            </View>
          </Field>
          <If when={chosen() !== "local"}>
            <Caption>{t("朗读时，读到的句子会发给这个服务，费用由你的账号承担。密钥只存在这台电脑的系统密码库里，不会进备份和同步。")}</Caption>
          </If>
        </If>
        <If when={failure() !== ""}><Text class="text-sm text-destructive">{failure()}</Text></If>
        <If when={kept() > 1e5}>
          <Button class="self-start" size="small" variant="ghost" label={t("清空语音缓存（{0} MB）", Math.max(0.1, Math.round(kept() / 1e5) / 10))} onPress={() => void Speech.forgetKept().then(() => {
            kept.set(0);
            toast({ id: "voices", title: t("已清空语音缓存"), timeout: 2500 });
          }, () => undefined)} />
        </If>
      </View>
    </Dialog>
  );
}
