import { computed, signal } from "nsh";
import { toast } from "nsh-omarchy";
import { Speech } from "ultra-reader-native";
import { chosenVoices, pauseSpeech, rate, restart, saidLanguage, sentences, speaks, voiceFor, voices } from "./aloud";
import type { Voice } from "./aloud";
import { language, LANGUAGES, t } from "./i18n";
import { base64, chooseService, chooseSystem, forgetVoiceKey, isVoiceKeyFor, keyOf, nameOf, playFile, serviceOf, settingsOf, source, synthesize, voicesAt } from "./voices";
import type { ServiceId, ServiceSettings, ServiceVoice } from "./voices";

const errorText = (error: unknown) => error instanceof Error ? error.message : String(error).replace(/^Error: /, "");

/** The language that is read aloud, or would be. With no text at hand it is that of the interface. */
export const spokenLanguage = computed(() => sentences().length > 0 ? saidLanguage() : language().split("-")[0]);

/** Whose voice it is, in a few words. */
export function voiceName() {
  const id = source();
  if (id !== "system")
    return t(serviceOf(id)!.name);
  return voiceFor(spokenLanguage(), voices(), chosenVoices()) || t("系统声音");
}

/** Choosing a voice, and giving a service its key. `done` is called once one is taken. */
export function voiceChoice(done: () => void) {
  const chosen = signal<"system" | ServiceId>("system");
  const draft = signal<ServiceSettings>({ address: "", model: "", voice: "" });
  const key = signal("");
  const isKept = signal(false);
  const found = signal<ServiceVoice[]>([]);
  const busy = signal(false);
  const failure = signal("");
  const kept = signal(0);
  /** The system is still asked for its voices: until then nothing is known to be missing. */
  const listing = signal(false);
  const service = () => chosen() === "system" ? undefined : serviceOf(chosen());
  const hasKey = () => isKept() && chosen() !== "system" && isVoiceKeyFor(chosen() as ServiceId, draft().address);
  /** The key that is kept will be given up: it is for the address before. */
  const losesKey = () => isKept() && chosen() !== "system" && !isVoiceKeyFor(chosen() as ServiceId, draft().address) && key().trim() === "";
  let shown = 0;
  const show = (id: "system" | ServiceId) => {
    const own = ++shown;
    chosen.set(id);
    failure.set("");
    key.set("");
    isKept.set(false);
    found.set([]);
    if (id === "system")
      return;
    draft.set(settingsOf(id));
    void keyOf(id).then((known) => own === shown && isKept.set(known !== ""), () => undefined);
  };
  /** Begins with what is chosen now. */
  const begin = () => {
    show(source());
    void Speech.keptSize().then((size) => kept.set(size), () => undefined);
    if (voices().length > 0)
      return;
    listing.set(true);
    void Speech.voices().then((list) => voices.set(JSON.parse(list) as Voice[])).catch(() => undefined).then(() => listing.set(false));
  };
  const edit = (change: Partial<ServiceSettings>) => draft.set({ ...draft(), ...change });
  const theKey = async (id: ServiceId) => key().trim() || (isVoiceKeyFor(id, draft().address) ? await keyOf(id).catch(() => "") : "");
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
    const own = shown;
    const list = await voicesAt(id, draft(), await theKey(id));
    if (own !== shown)
      return;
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
      // All of one moment: the fields may show another service before the key is there.
      const [settings, own] = [draft(), shown];
      const mine = await theKey(id);
      if (serviceOf(id)!.needsKey && mine === "")
        throw new Error(t("还没有填密钥"));
      if (settings.voice === "")
        throw new Error(t("还没有选声音"));
      await chooseService(id, settings, mine);
      if (own === shown) {
        key.set("");
        isKept.set(mine !== "");
      }
    }
    done();
    restart();
  });
  /** The language a voice is looked for, where the reader wants another one than what is read. */
  const other = signal("");
  const tongue = () => other() || spokenLanguage();
  /** The languages the system has voices for. */
  const tongues = () => LANGUAGES.map(({ code, name }) => ({ value: code.split("-")[0], label: code === "zh-Hans" ? "中文" : name.replace(/ \(.*/, "") }))
    .filter(({ value }, index, all) => all.findIndex((one) => one.value === value) === index && (value === tongue() || voices().some((voice) => speaks(voice, value))));
  const own = () => voices().filter((voice) => speaks(voice, tongue()))
    .map(({ name }) => ({ value: name, label: name })).filter((item, index, all) => all.findIndex(({ value }) => value === item.value) === index);
  const offered = () => {
    const list = found().length > 0 ? found() : service()?.voices ?? [];
    const items = list.map(({ id, name }) => ({ value: id, label: name }));
    return draft().voice === "" || items.some(({ value }) => value === draft().voice) ? items : [{ value: draft().voice, label: draft().voice }, ...items];
  };
  const forgetKey = () => attempt(async () => {
    await forgetVoiceKey(chosen() as ServiceId);
    isKept.set(false);
    toast({ id: "voices", title: t("密钥已删除"), timeout: 2500 });
  });
  const forget = () => Speech.forgetKept().then(() => {
    kept.set(0);
    toast({ id: "voices", title: t("已清空语音缓存"), timeout: 2500 });
  }, () => undefined);
  return { listing, chosen, draft, key, hasKey, losesKey, busy, failure, kept, service, show, begin, edit, refresh, hear, use, own, offered, forget, forgetKey, tongue, tongues, speakIn: (value: string) => other.set(value) };
}
