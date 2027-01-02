import { Input, MenuButton } from "nsh/base";
import { keyboardFrame, safeArea, Scroll, Text, View } from "nsh";
import type { JSX } from "nsh";
import { chosenVoices, voiceFor, voices } from "./aloud";
import { t } from "./i18n";
import { Glyph } from "./icons";
import { leavePanel } from "./phone";
import { Sheet } from "./phone-sheet";
import { voiceChoice } from "./voice-choice";
import { OTHER_ADDRESS, SERVICES, source } from "./voices";
import type { ServiceId } from "./voices";

/** Whose voice reads aloud on a phone: one of the system, or one of a service the reader has a key for. */

function Row(props: { label: string; detail?: string; chosen: boolean; onPress: () => void }) {
  return (
    <View
      role="button" accessibilityLabel={props.label} accessibilityState={{ selected: props.chosen }} class="flex-row items-center gap-3 px-4 active:bg-foreground/5" style={{ minHeight: 48 }} onPress={props.onPress}
    >
      <View class="flex-1 py-2">
        <Text class="text-base text-foreground" style={{ numberOfLines: 1 }}>{props.label}</Text>
        <If when={(props.detail ?? "") !== ""}><Text class="text-xs text-muted-foreground">{props.detail ?? ""}</Text></If>
      </View>
      <If when={props.chosen}><Glyph name="finished" size={18} /></If>
    </View>
  );
}

export const Heading = (props: { children: string }) => <Text class="px-1 pb-1 pt-4 text-sm font-semibold text-muted-foreground">{props.children}</Text>;
export const Group = (props: { children: JSX.Element }) => <View class="overflow-hidden rounded-2xl bg-muted">{props.children}</View>;

export function Field(props: { label: string; value: string; placeholder?: string; secret?: boolean; onChange: (value: string) => void }) {
  return (
    <View class="gap-1">
      <Text class="px-1 text-sm text-muted-foreground">{props.label}</Text>
      <Input
        class="rounded-xl bg-muted px-3 text-base text-foreground" style={{ height: 44 }} accessibilityLabel={props.label} placeholder={props.placeholder ?? ""} masked={props.secret ?? false}
        autoCapitalize="none" autoCorrect={false} value={props.value} onChange={({ value }) => props.onChange(value)}
      />
    </View>
  );
}

/** The key of a service. One that is kept is not shown, only that it is there. */
export function KeyField(props: { value: string; hasKey: boolean; busy: boolean; onChange: (value: string) => void; onForget: () => void }) {
  return (
    <View class="gap-1">
      <Field label={t("密钥（API Key）")} secret value={props.value} placeholder={props.hasKey ? t("已保存，留空则不变") : ""} onChange={props.onChange} />
      <If when={props.hasKey}>
        <Text role="button" class="self-start px-1 py-2 text-base text-destructive active:opacity-50" onPress={() => { if (!props.busy) props.onForget(); }}>{t("删除密钥")}</Text>
      </If>
    </View>
  );
}

export function Choose(props: { label: string; value: string; items: { value: string; label: string }[]; onChange: (value: string) => void }) {
  const shown = () => props.items.find(({ value }) => value === props.value)?.label ?? props.value;
  return (
    <View class="gap-1">
      <Text class="px-1 text-sm text-muted-foreground">{props.label}</Text>
      <MenuButton
        accessibilityLabel={`${props.label}: ${shown()}`} title={props.label} items={props.items.map(({ value, label }) => ({ id: value, label, checked: value === props.value }))} onSelect={({ id }) => props.onChange(id)}
      >
        <View class="flex-row items-center rounded-xl bg-muted px-3" style={{ height: 44, pointerEvents: "none" }}>
          <Text class="flex-1 text-base text-foreground" style={{ numberOfLines: 1 }}>{shown()}</Text>
          <Glyph name="sort" size={16} />
        </View>
      </MenuButton>
    </View>
  );
}

export function Act(props: { label: string; primary?: boolean; disabled: boolean; onPress: () => void }) {
  return (
    <View
      role="button" accessibilityLabel={props.label} accessibilityState={{ disabled: props.disabled }} class={`flex-1 items-center justify-center rounded-xl active:opacity-60 ${props.primary ? "bg-primary" : "bg-muted"}`}
      style={{ minHeight: 48, paddingVertical: 6, opacity: props.disabled ? 0.5 : 1 }} onPress={() => { if (!props.disabled) props.onPress(); }}
    >
      <Text class={`px-3 text-center text-base font-semibold ${props.primary ? "text-primary-foreground" : "text-foreground"}`}>{props.label}</Text>
    </View>
  );
}

export function VoicesPanel() {
  const back = leavePanel;
  const { listing, chosen, draft, key, hasKey, losesKey, busy, failure, service, show, begin, edit, refresh, hear, use, own, offered, forgetKey, tongue, tongues, speakIn } = voiceChoice(back);
  queueMicrotask(begin);
  const spoken = () => source() === "system" ? voiceFor(tongue(), voices(), chosenVoices()) : "";
  const take = (name: string) => {
    chosenVoices.update((all) => ({ ...all, [tongue()]: name }));
    show("system");
    void use();
  };
  return (
    <Sheet title={chosen() === "system" ? t("朗读的声音") : t(service()?.name ?? "")} testID="phone-voices" toTheEdge onClose={() => chosen() === "system" || chosen() === source() ? back() : show("system")}>
      <Scroll class="shrink" keyboardDismissMode="on-drag" contentStyle={{ paddingHorizontal: 20, paddingBottom: Math.max(safeArea().bottom, keyboardFrame().height) + 16 }}>
        <If when={chosen() === "system"} else={
          <View class="gap-4">
            <Text class="text-sm text-muted-foreground">{t(service()?.about ?? "")}</Text>
            <KeyField value={key()} hasKey={hasKey()} busy={busy()} onChange={(value) => key.set(value)} onForget={() => void forgetKey()} />
            <Field label={t("服务地址")} value={draft().address} placeholder="https://" onChange={(value) => edit({ address: value })} />
            <If when={losesKey()}><Text class="text-sm text-muted-foreground">{t(OTHER_ADDRESS)}</Text></If>
            <If when={chosen() !== "azure"}>
              <If when={(service()?.models.length ?? 0) > 1} else={<Field label={t("模型")} value={draft().model} onChange={(value) => edit({ model: value })} />}>
                <Choose label={t("模型")} value={draft().model} items={(service()?.models ?? []).map((value) => ({ value, label: value }))} onChange={(value) => edit({ model: value })} />
              </If>
            </If>
            <If when={offered().length > 1} else={<Field label={t("声音")} value={draft().voice} onChange={(value) => edit({ voice: value })} />}>
              <Choose label={t("声音")} value={draft().voice} items={offered()} onChange={(value) => edit({ voice: value })} />
            </If>
            <If when={service()?.list !== undefined}>
              <View class="flex-row"><Act label={t("刷新声音列表")} disabled={busy()} onPress={() => void refresh()} /></View>
            </If>
            <Text class="text-xs text-muted-foreground">{t("朗读时，读到的句子会发给这个服务，费用由你的账号承担。密钥只存在这台手机的钥匙串里，不会进同步。")}</Text>
            <If when={failure() !== ""}><Text class="text-sm text-destructive">{failure()}</Text></If>
            <View class="flex-row gap-3">
              <Act label={t("试听")} disabled={busy()} onPress={() => void hear()} />
              <Act label={t("使用这个声音")} primary disabled={busy()} onPress={() => void use()} />
            </View>
          </View>
        }>
          <Heading>{t("系统声音")}</Heading>
          {/* Each language has its own voice. That of the open book comes first. */}
          <If when={tongues().length > 1}><View class="pb-3"><Choose label={t("语言")} value={tongue()} items={tongues()} onChange={speakIn} /></View></If>
          <If when={own().length > 0} else={<Text class="px-1 text-sm text-muted-foreground">{listing() ? "…" : t("系统里没有适合这种语言的声音。")}</Text>}>
            <Group>{own().map(({ value }) => <Row label={value} chosen={spoken() === value} onPress={() => take(value)} />)}</Group>
          </If>
          <Text class="px-1 pt-2 text-xs text-muted-foreground">{t("更自然的声音可以在系统设置的“辅助功能”里下载，下载后会出现在这里。")}</Text>
          <Heading>{t("用自己的密钥")}</Heading>
          <Group>{SERVICES.filter(({ id }) => id !== "local").map(({ id, name }) => <Row label={t(name)} chosen={source() === id} onPress={() => show(id as ServiceId)} />)}</Group>
        </If>
      </Scroll>
    </Sheet>
  );
}
