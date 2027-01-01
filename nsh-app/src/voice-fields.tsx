import { Text, View } from "nsh";
import { Button, Caption, Input, Select } from "nsh-omarchy";
import { t } from "./i18n";
import { KeyField, Field } from "./model-choice";
import { chosenVoices, voiceFor, voices } from "./aloud";
import { spokenLanguage } from "./voice-choice";
import type { voiceChoice } from "./voice-choice";
import { SERVICES } from "./voices";
import type { ServiceId } from "./voices";

/** Where the voice is chosen, and where a service gets its key. */
export function VoiceFields(props: { choice: ReturnType<typeof voiceChoice> }) {
  const { listing, chosen, draft, key, hasKey, losesKey, busy, failure, kept, service, show, edit, refresh, own, offered, forget, forgetKey } = props.choice;
  return (
    <View class="gap-3" testID="voices">
      <Field label={t("声音来源")}>
        <Select
          class="self-stretch" accessibilityLabel={t("声音来源")} value={chosen()} onChange={({ value }) => show(value as "system" | ServiceId)}
          items={[{ value: "system", label: t("系统声音") }, ...SERVICES.map(({ id, name }) => ({ value: id, label: t(name) }))]}
        />
      </Field>
      <If when={chosen() === "system"}>
        <If when={own().length > 0} else={<Caption>{listing() ? "…" : t("系统里没有适合这种语言的声音。")}</Caption>}>
          <Field label={t("声音")}>
            <Select
              class="self-stretch" searchable={own().length > 12} accessibilityLabel={t("声音")} value={voiceFor(spokenLanguage(), voices(), chosenVoices())} items={own()}
              onChange={({ value }) => chosenVoices.update((all) => ({ ...all, [spokenLanguage()]: value }))}
            />
          </Field>
        </If>
      </If>
      <If when={chosen() !== "system"}>
        <Caption>{t(service()?.about ?? "")}</Caption>
        <Field label={t("服务地址")}>
          <Input class="self-stretch" accessibilityLabel={t("服务地址")} placeholder="https://" value={draft().address} onChange={({ value }) => edit({ address: value })} />
        </Field>
        <If when={chosen() !== "local"}><KeyField value={key()} hasKey={hasKey()} losesKey={losesKey()} busy={busy()} onChange={(value) => key.set(value)} onForget={() => void forgetKey()} /></If>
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
        <Button class="self-start" size="small" variant="ghost" label={t("清空语音缓存（{0} MB）", Math.max(0.1, Math.round(kept() / 1e5) / 10))} onPress={() => void forget()} />
      </If>
    </View>
  );
}
