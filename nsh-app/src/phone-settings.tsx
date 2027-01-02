import { MenuButton } from "nsh/base";
import { keyboardFrame, safeArea, Scroll, signal, Text, token, View } from "nsh";
import type { JSX } from "nsh";
import { rate, RATES, setRate } from "./aloud";
import { serverAddress, setServer } from "./commons";
import { language, LANGUAGES, languageChoice, setLanguage, t } from "./i18n";
import { Glyph } from "./icons";
import type { GlyphName } from "./icons";
import { folderName, syncFolder } from "./in-step";
import { modelService, modelServiceOf, modelSettingsOf } from "./models";
import { leavePanel, openPanel, panel, settings } from "./phone";
import { ModelPanel } from "./phone-knowledge";
import { MARGIN, TABS } from "./phone-library";
import { Sheet } from "./phone-sheet";
import { SyncSheet } from "./phone-sync";
import { TypeControls } from "./phone-type";
import { Field, Group, Heading, VoicesPanel } from "./phone-voices";
import { chooseTheme, themeChoice, THEMES } from "./themes";
import { voiceName } from "./voice-choice";

/** All there is to set on a phone, in one list. */

/** What a line of the list shows: its name, and what is chosen now. */
function Line(props: { glyph: GlyphName; label: string; value: string; menu?: boolean }) {
  return (
    <View class="flex-row items-center gap-3 px-4" style={{ height: 52, pointerEvents: "none" }}>
      <Glyph name={props.glyph} size={20} color={token("primary")} />
      <Text class="text-base text-foreground" style={{ flexShrink: 0 }}>{props.label}</Text>
      <Text class="flex-1 text-right text-base text-muted-foreground" style={{ minWidth: 0, numberOfLines: 1 }}>{props.value}</Text>
      <Glyph name={props.menu ? "sort" : "right"} size={14} color={token("muted-foreground")} />
    </View>
  );
}

/** A line that leads on to a sheet of its own. */
function Leads(props: { glyph: GlyphName; label: string; value: string; testID: string; onPress: () => void }) {
  return (
    <View role="button" testID={props.testID} accessibilityLabel={`${props.label}: ${props.value}`} class="active:bg-foreground/5" onPress={props.onPress}>
      <Line glyph={props.glyph} label={props.label} value={props.value} />
    </View>
  );
}

/** A line whose choices fit in a menu. `now`: what the line shows, where the menu's own words would be too long for it. */
function Chooses(props: { glyph: GlyphName; label: string; value: string; now?: string; testID: string; items: { value: string; label: string }[]; onChange: (value: string) => void }) {
  const shown = () => props.now ?? props.items.find(({ value }) => value === props.value)?.label ?? props.value;
  return (
    <MenuButton
      testID={props.testID} accessibilityLabel={`${props.label}: ${shown()}`} title={props.label}
      items={props.items.map(({ value, label }) => ({ id: value, label, checked: value === props.value }))} onSelect={({ id }) => props.onChange(id)}
    >
      <Line glyph={props.glyph} label={props.label} value={shown()} menu />
    </MenuButton>
  );
}

const Between = () => <View class="bg-border" style={{ height: 0.5, marginLeft: 48 }} />;
const Part = (props: { title: string; children: JSX.Element }) => <View><Heading>{props.title}</Heading><Group>{props.children}</Group></View>;

/** The list. It is the same on its own tab and over an open book. */
function SettingsList() {
  /** The model's own name, which tells whose it is. With the service's the line would be too long. */
  const model = () => {
    const id = modelService();
    return id === null ? t("未设置") : modelSettingsOf(id).model || t(modelServiceOf(id)?.name ?? "");
  };
  return (
    <View class="gap-2">
      <Part title={t("外观")}>
        <Chooses
          glyph="letters" label={t("主题")} testID="phone-set-theme" value={themeChoice()} onChange={chooseTheme}
          items={[{ value: "system", label: t("跟随系统") }, ...THEMES.map(({ id, name }) => ({ value: id, label: t(name) }))]}
        />
        <Between />
        <Chooses
          glyph="globe" label={t("语言")} testID="phone-set-language" value={languageChoice()} onChange={setLanguage}
          now={LANGUAGES.find(({ code }) => code === language())?.name}
          // The language that the system's choice comes to is named by itself, for who cannot read the one shown.
          items={[{ value: "auto", label: `${t("跟随系统")} (${LANGUAGES.find(({ code }) => code === language())?.name ?? ""})` }, ...LANGUAGES.map(({ code, name }) => ({ value: code, label: name }))]}
        />
      </Part>
      <Part title={t("阅读")}>
        <Leads glyph="book" label={t("主题与版式")} testID="phone-set-type" value={t("字号 {0}", settings().fontSize)} onPress={() => openPanel("look")} />
      </Part>
      <Part title={t("知识图谱")}>
        <Leads glyph="graph" label={t("模型")} testID="phone-set-model" value={model()} onPress={() => openPanel("model")} />
        <Between />
        <Leads glyph="list" label={t("服务器地址")} testID="phone-set-server" value={serverAddress().replace(/^https?:\/\//, "") || t("未设置")} onPress={() => openPanel("server")} />
      </Part>
      <Part title={t("朗读")}>
        <Leads glyph="headphones" label={t("声音")} testID="phone-set-voice" value={voiceName()} onPress={() => openPanel("voices")} />
        <Between />
        <Chooses
          glyph="timer" label={t("语速")} testID="phone-set-rate" value={`${rate()}`} onChange={(value) => setRate(Number(value))}
          items={RATES.map((value) => ({ value: `${value}`, label: `${value}×` }))}
        />
      </Part>
      <Part title={t("数据")}>
        <Leads glyph="sync" label={t("同步")} testID="phone-set-sync" value={syncFolder() === "" ? t("未设置") : folderName()} onPress={() => openPanel("sync")} />
      </Part>
    </View>
  );
}

/** The third tab of the first screen. */
export function PhoneSettingsTab() {
  return (
    <Scroll
      testID="phone-settings" class="flex-1 bg-background"
      contentStyle={{ paddingTop: safeArea().top + 12, paddingBottom: safeArea().bottom + TABS + 24, paddingLeft: safeArea().left + MARGIN, paddingRight: safeArea().right + MARGIN }}
    >
      <Text class="font-bold text-foreground" style={{ fontSize: 34 }}>{t("设置")}</Text>
      <SettingsList />
    </Scroll>
  );
}

function LookSheet() {
  return (
    <Sheet title={t("主题与版式")} testID="phone-look" onClose={leavePanel}>
      <View class="px-5 pb-4 pt-2"><TypeControls letters /></View>
    </Sheet>
  );
}

/** Where what was found in books is shared. */
function ServerSheet() {
  const address = signal(serverAddress());
  return (
    <Sheet title={t("贡献和获取")} testID="phone-server" toTheEdge onClose={leavePanel}>
      <View class="gap-2 px-5" style={{ paddingBottom: Math.max(safeArea().bottom, keyboardFrame().height) + 16 }}>
        <Field label={t("服务器地址")} value={address()} placeholder="https://" onChange={(value) => {
          address.set(value);
          setServer(value);
        }} />
        <Text class="text-xs text-muted-foreground">{t("服务器程序随 UltraReader 开源，可以自己架设。填好地址之前，什么都不会联网。")}</Text>
      </View>
    </Sheet>
  );
}

/** The sheets that the list leads to, and the list itself over an open book. */
export function SettingsSheets() {
  return (
    <>
      <If when={panel() === "settings"}>
        <Sheet title={t("设置")} testID="phone-settings-sheet" toTheEdge>
          <Scroll class="shrink" contentStyle={{ paddingHorizontal: 20, paddingBottom: safeArea().bottom + 16 }}><SettingsList /></Scroll>
        </Sheet>
      </If>
      <If when={panel() === "look"}><LookSheet /></If>
      <If when={panel() === "server"}><ServerSheet /></If>
      <If when={panel() === "model"}><ModelPanel /></If>
      <If when={panel() === "voices"}><VoicesPanel /></If>
      <If when={panel() === "sync"}><SyncSheet /></If>
    </>
  );
}
