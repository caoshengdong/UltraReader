import { signal, Text, View } from "nsh";
import type { ViewProps } from "nsh";
import { Button, Caption, Input, Select, toast } from "nsh-omarchy";
import { t } from "./i18n";
import { chooseModel, forgetModelKey, isKeyFor, MODEL_SERVICES, modelKeyOf, modelsAt, modelService, modelServiceOf, modelSettingsOf } from "./models";
import type { ModelServiceId, ModelSettings } from "./models";
import { errorText } from "./store";
import { OTHER_ADDRESS } from "./voices";

/** Choosing a model, and giving a service its key. `done` is called once one is taken. */
export function modelChoice(done: () => void) {
  const service = signal<ModelServiceId>("anthropic");
  const draft = signal<ModelSettings>({ address: "", model: "" });
  const key = signal("");
  const isKept = signal(false);
  const hasKey = () => isKept() && isKeyFor(service(), draft().address);
  /** The key that is kept will be given up: it is for the address before. */
  const losesKey = () => isKept() && !isKeyFor(service(), draft().address) && key().trim() === "";
  const found = signal<string[]>([]);
  const busy = signal(false);
  const failure = signal("");
  let shown = 0;
  const show = (id: ModelServiceId) => {
    const own = ++shown;
    service.set(id);
    draft.set(modelSettingsOf(id));
    key.set("");
    isKept.set(false);
    found.set([]);
    failure.set("");
    void modelKeyOf(id).then((known) => own === shown && isKept.set(known !== ""), () => undefined);
  };
  const begin = () => show(modelService() ?? "anthropic");
  const edit = (change: Partial<ModelSettings>) => draft.set({ ...draft(), ...change });
  const theKey = async () => key().trim() || (isKeyFor(service(), draft().address) ? await modelKeyOf(service()).catch(() => "") : "");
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
  /** Asks the service for its models, which also shows that the key is right. */
  const refresh = () => attempt(async () => {
    const own = shown;
    const list = await modelsAt(service(), draft(), await theKey());
    // Another service may be shown by now.
    if (own !== shown)
      return;
    found.set(list);
    if (list.length === 0)
      throw new Error(service() === "ollama" ? t("Ollama 里还没有模型，请先下载一个") : t("这个服务没有列出模型，请手动填写名称"));
    if (!list.includes(draft().model) && !(modelServiceOf(service())?.models ?? []).includes(draft().model))
      edit({ model: list[0] });
  });
  const use = () => attempt(async () => {
    // All of one moment: the fields may show another service before the answer comes.
    const [id, own, settings] = [service(), shown, { address: draft().address.trim(), model: draft().model.trim() }];
    const mine = await theKey();
    // A mistake shows here, and not in the middle of a book.
    const list = await modelsAt(id, settings, mine).catch((error: unknown) => {
      if (id === "other")
        return [];
      throw error;
    });
    if (list.length > 0 && own === shown)
      found.set(list);
    if (settings.model === "")
      throw new Error(t("还没有选模型"));
    await chooseModel(id, settings, mine);
    if (own === shown) {
      key.set("");
      isKept.set(mine !== "");
    }
    toast({ id: "model", title: t("已连接 {0}", t(modelServiceOf(id)!.name)), description: settings.model, kind: "success", timeout: 2500 });
    done();
  });
  /** Lets go of the key. A service that needs one is not asked any more then. */
  const forgetKey = () => attempt(async () => {
    await forgetModelKey(service());
    isKept.set(false);
    toast({ id: "model", title: t("密钥已删除"), timeout: 2500 });
  });
  /** None where nothing is known to choose from: then the name is typed, and a menu would take its place at the first letter. */
  const offered = () => {
    const list = [...new Set([...(modelServiceOf(service())?.models ?? []), ...found()])];
    return list.length === 0 ? [] : (draft().model === "" || list.includes(draft().model) ? list : [draft().model, ...list]).map((value) => ({ value, label: value }));
  };
  return { service, draft, key, hasKey, losesKey, busy, failure, show, begin, edit, refresh, use, offered, forgetKey };
}

export function Field(props: { label: string; children?: ViewProps["children"] }) {
  return <View class="gap-1"><Caption>{props.label}</Caption>{props.children}</View>;
}

/** The key of a service. One that is kept is not shown, only that it is there. */
export function KeyField(props: { value: string; hasKey: boolean; losesKey: boolean; busy: boolean; onChange: (value: string) => void; onForget: () => void }) {
  return (
    <View class="gap-1">
      <Field label={t("密钥（API Key）")}>
        <View class="flex-row items-center gap-2">
          <View class="flex-1" style={{ minWidth: 0 }}>
            <Input
              masked class="self-stretch" accessibilityLabel={t("密钥（API Key）")} placeholder={props.hasKey ? t("已保存，留空则不变") : ""} value={props.value}
              onChange={({ value }) => props.onChange(value)}
            />
          </View>
          <If when={props.hasKey}><Button class="self-center" label={t("删除密钥")} variant="ghost" disabled={props.busy} onPress={props.onForget} /></If>
        </View>
      </Field>
      <If when={props.losesKey}><Caption>{t(OTHER_ADDRESS)}</Caption></If>
    </View>
  );
}

/** The fields of the choice. */
export function ModelFields(props: { choice: ReturnType<typeof modelChoice> }) {
  const { service, draft, key, hasKey, losesKey, busy, failure, show, edit, refresh, offered, forgetKey } = props.choice;
  const about = () => modelServiceOf(service())?.about ?? "";
  return (
    <View class="gap-3" testID="models">
      <Field label={t("模型服务")}>
        <Select
          class="self-stretch" accessibilityLabel={t("模型服务")} value={service()} onChange={({ value }) => show(value as ModelServiceId)}
          items={MODEL_SERVICES.map(({ id, name }) => ({ value: id, label: t(name) }))}
        />
      </Field>
      <If when={about() !== ""}><Caption>{t(about())}</Caption></If>
      <Field label={t("服务地址")}>
        <Input class="self-stretch" accessibilityLabel={t("服务地址")} placeholder="https://" value={draft().address} onChange={({ value }) => edit({ address: value })} />
      </Field>
      <If when={service() !== "ollama"}><KeyField value={key()} hasKey={hasKey()} losesKey={losesKey()} busy={busy()} onChange={(value) => key.set(value)} onForget={() => void forgetKey()} /></If>
      <Field label={t("模型")}>
        <View class="flex-row items-center gap-2">
          <View class="flex-1" style={{ minWidth: 0 }}>
            <If when={offered().length > 0} else={<Input class="self-stretch" accessibilityLabel={t("模型")} value={draft().model} onChange={({ value }) => edit({ model: value })} />}>
              <Select class="self-stretch" searchable={offered().length > 12} accessibilityLabel={t("模型")} value={draft().model} items={offered()} onChange={({ value }) => edit({ model: value })} />
            </If>
          </View>
          <Button class="self-center" label={t("刷新模型列表")} disabled={busy()} onPress={() => void refresh()} />
        </View>
      </Field>
      <If when={service() !== "ollama"}>
        <Caption>{t("读书时，正文会一章一章地发给这个服务，费用由你的账号承担。密钥只存在这台电脑的系统密码库里，不会进备份和同步。")}</Caption>
      </If>
      <If when={failure() !== ""}><Text class="text-sm text-destructive">{failure()}</Text></If>
    </View>
  );
}
