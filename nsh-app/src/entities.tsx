import { batch, computed, List, Scroll, signal, Text, View } from "nsh";
import type { ViewProps } from "nsh";
import { Button, Caption, IconButton, Input, ListItem, Progress } from "nsh-omarchy";
import { KindSign } from "./graph";
import { t } from "./i18n";
import { Glyph } from "./icons";
import {
  chosen, details, entities, hideEntity, jumpToText, KIND_NAMES, KINDS, partTitle, pauseReading, reading, readingFailure, TIE_NAMES, uniteEntities,
} from "./knowledge";
import type { Entity, EntityDetails, EntityKind, Relation, TextPlace } from "./knowledge";
import { recentDocuments } from "./library";
import { openKnown } from "./store";

/** Which kinds are shown, or all for none. */
export const shownKinds = signal<EntityKind[]>([]);
const wanted = signal("");
const order = signal<"weight" | "text">("weight");
/** One was chosen to be put together with another: as the same, or to see how they are connected. */
export const pairing = signal<{ what: "same" | "way"; id: string; name: string } | null>(null);
/** Shows how two are connected. The graph does it, where there is one. */
export const wayTo = signal<{ from: string; to: string } | null>(null);
/** Shows the graph around one. */
export const centre = signal("");

/** Which of two the book tells of first. What has no place comes last. */
function byPlace(one: Entity, other: Entity) {
  if (one.part === null || other.part === null || !one.at || !other.at)
    return (one.part ?? 1e9) - (other.part ?? 1e9);
  return one.part - other.part || one.at[0] - other.at[0] || one.at[1] - other.at[1] || one.at[2] - other.at[2];
}

const plain = (text: string) => text.toLowerCase().replace(/\s+/g, "");

const found = computed(() => {
  const text = plain(wanted());
  const kinds = shownKinds();
  const list = entities().filter((one) => (kinds.length === 0 || kinds.includes(one.kind)) &&
    (text === "" || [one.name, ...one.aliases].some((name) => plain(name).includes(text)) || plain(one.sort) === text));
  return order() === "weight" ? list : [...list].sort(byPlace);
});

/** The one that is wanted now, or the second of two. */
export function pick(id: string) {
  const pair = pairing();
  if (!pair || id === "" || id === pair.id) {
    chosen.set(id);
    return;
  }
  pairing.set(null);
  if (pair.what === "way") {
    centre.set("");
    wayTo.set({ from: pair.id, to: id });
  } else {
    void uniteEntities(pair.id, id);
  }
}

/** The kinds there are, which is also what the signs mean. */
export function KindFilter(props: { touch?: boolean }) {
  const counts = computed(() => KINDS.map((kind) => ({ kind, count: entities().filter((one) => one.kind === kind).length })).filter(({ count }) => count > 0));
  return (
    <View class="flex-row flex-wrap gap-1" role="group" accessibilityLabel={t("只看哪些种类")}>
      {counts().map(({ kind, count }) => (
        <View
          role="button" accessibilityLabel={t("只看{0}", t(KIND_NAMES[kind]))} accessibilityState={{ selected: shownKinds().includes(kind) }}
          class={`flex-row items-center gap-1 rounded-md px-1.5 ${shownKinds().includes(kind) ? "bg-foreground/15" : "hover:bg-foreground/5"}`} style={{ height: props.touch ? 34 : 22 }}
          onPress={() => shownKinds.update((all) => all.includes(kind) ? all.filter((other) => other !== kind) : [...all, kind])}
        >
          <KindSign kind={kind} size={11} />
          <Text class={`${props.touch ? "text-sm" : "text-xs"} text-foreground`}>{t(KIND_NAMES[kind])}</Text>
          <Text class={`${props.touch ? "text-sm" : "text-xs"} text-muted-foreground`}>{`${count}`}</Text>
        </View>
      ))}
    </View>
  );
}

export function PairingHint() {
  return (
    <If when={pairing() !== null}>
      <View class="flex-row items-center gap-2 bg-primary/10 px-3 py-1.5">
        <Text class="flex-1 text-xs text-foreground">
          {pairing()?.what === "same" ? t("“{0}”和谁是同一个？点选另一项。", pairing()?.name ?? "") : t("“{0}”和谁的联系？点选另一项。", pairing()?.name ?? "")}
        </Text>
        <IconButton icon="x" size="small" label={t("取消")} onPress={() => pairing.set(null)} />
      </View>
    </If>
  );
}

/** Everyone and everything the book tells of. */
const nameWithKind = (one: Entity) => `${t(KIND_NAMES[one.kind])} ${one.name}`;

const Row = (props: { of: Entity; touch?: boolean }) => (
  <View class="flex-1 flex-row items-center gap-2 py-1" style={{ minWidth: 0 }}>
    <KindSign kind={props.of.kind} />
    <Text class={`${props.touch ? "text-base" : "text-sm"} text-foreground`} style={{ flexShrink: 1, numberOfLines: 1 }}>{props.of.name}</Text>
    <Text class={`flex-1 text-right ${props.touch ? "text-sm" : "text-xs"} text-muted-foreground`} style={{ minWidth: 0, numberOfLines: 1 }}>
      {order() === "text" ? partTitle(props.of.part) : props.of.time || props.of.sort}
    </Text>
  </View>
);

export function EntityList(props: { touch?: boolean }) {
  return (
    <View testID="entities" class="flex-1" style={{ minHeight: 0 }}>
      <View class="gap-2 border-b border-border p-2">
        <View class="flex-row items-center gap-1">
          <View class="flex-1" style={{ minWidth: 0 }}>
            <Input size={props.touch ? "large" : "small"} placeholder={t("查找人物、事件、地点…")} accessibilityLabel={t("查找人物、事件、地点…")} value={wanted()} onChange={({ value }) => wanted.set(value)} />
          </View>
          <View
            role="button" class="items-center justify-center rounded-md hover:bg-foreground/10" style={{ width: props.touch ? 40 : 24, height: props.touch ? 40 : 24 }}
            accessibilityLabel={order() === "weight" ? t("改按在书中出现的先后排列") : t("改按重要程度排列")}
            onPress={() => order.update((now) => now === "weight" ? "text" : "weight")}
          >
            <Glyph name={order() === "weight" ? "sort" : "list"} size={props.touch ? 18 : 14} />
          </View>
        </View>
        <KindFilter touch={props.touch} />
      </View>
      <PairingHint />
      <If when={found().length > 0} else={<View class="flex-1 p-4"><Caption>{t("没有结果")}</Caption></View>}>
        <List each={found()} style={{ flex: 1, minHeight: 0 }} estimatedItemSize={props.touch ? 46 : 34} contentClass="p-1" keyExtractor={(one) => one.id}>
          {(one) => (
            <If when={props.touch} else={
              <ListItem selected={chosen() === one().id} accessibilityLabel={nameWithKind(one())} onPress={() => pick(one().id)}><Row of={one()} /></ListItem>
            }>
              <View
                role="button" accessibilityLabel={nameWithKind(one())} accessibilityState={{ selected: chosen() === one().id }} class="flex-row items-center rounded-lg px-3 active:bg-foreground/10"
                style={{ height: 46 }} onPress={() => pick(one().id)}
              ><Row of={one()} touch /></View>
            </If>
          )}
        </List>
      </If>
    </View>
  );
}

function Heading(props: { text: string }) {
  return <Text class="pt-1 text-xs font-semibold text-muted-foreground">{props.text}</Text>;
}

/** A row as high as what is in it: those of a list are all of one height. */
function TallRow(props: { label: string; touch?: boolean; onPress: () => unknown; children?: ViewProps["children"] }) {
  return (
    <View
      role="button" accessibilityLabel={props.label} class={`gap-0.5 rounded-md px-2 hover:bg-foreground/5 active:bg-foreground/10 ${props.touch ? "py-2.5" : "py-1"}`}
      onPress={() => void props.onPress()}
    >{props.children}</View>
  );
}

/** What one has to do with another, read from the one that is shown. */
export function tieText(relation: Relation, of: string) {
  const label = relation.label || t(TIE_NAMES[relation.tie]);
  const mutual = relation.tie === "family" || relation.tie === "social" || relation.tie === "conflict" || relation.tie === "other";
  return mutual ? label : relation.from === of ? `${label} →` : `← ${label}`;
}

/** The chapters one is named in, with how often and the first place. */
export function chaptersOfEntity(one: EntityDetails): TextPlace[] {
  const parts = new Map<number, TextPlace>();
  for (const place of one.mentions)
    parts.set(place.part, place);
  // An event has no name in the text: it is where it is told.
  for (const place of one.evidence) {
    const before = parts.get(place.part);
    parts.set(place.part, { ...place, count: before?.count });
  }
  return [...parts.values()].sort((a, b) => a.part - b.part);
}

const MANY = 8;

/** Everything about one of them. `onJump` is called after a jump into the text. */
export function EntityCard(props: { onJump?: () => void; onClose: () => void; graph?: boolean; touch?: boolean; onBook?: (id: string) => void }) {
  const all = signal(false);
  const jump = (place: TextPlace) => void jumpToText(place).then((found) => found && props.onJump?.());
  const chapters = () => {
    const one = details();
    return one ? chaptersOfEntity(one) : [];
  };
  const quotes = () => (details()?.evidence ?? []).filter(({ quote }) => (quote ?? "") !== "").slice(0, 5);
  /** One for each other, with all that is said between them. */
  const relations = () => details()?.relations ?? [];
  const pair = (what: "same" | "way") => pairing.set({ what, id: details()?.id ?? "", name: details()?.name ?? "" });
  return (
    <If when={details()}>
      <View testID="entity" class="flex-1" style={{ minHeight: 0 }}>
        <View class="flex-row items-center gap-2 border-b border-border p-3">
          <If when={props.touch}>
            <View role="button" accessibilityLabel={t("关闭详情")} hitSlop={12} class="active:opacity-50" onPress={props.onClose}><Glyph name="left" size={20} /></View>
          </If>
          <KindSign kind={details()?.kind ?? "person"} size={16} />
          <Text class="flex-1 text-base font-semibold text-foreground" style={{ numberOfLines: 2 }}>{details()?.name ?? ""}</Text>
          <If when={!props.touch}><IconButton icon="x" size="small" label={t("关闭详情")} onPress={props.onClose} /></If>
        </View>
        <Scroll style={{ flex: 1, minHeight: 0 }}>
          <View class="gap-2 p-3">
            <Caption>{[t(KIND_NAMES[details()?.kind ?? "person"]), details()?.sort, details()?.time].filter(Boolean).join(" · ")}</Caption>
            <If when={(details()?.aliases.length ?? 0) > 0}><Caption>{t("又称：{0}", (details()?.aliases ?? []).join("、"))}</Caption></If>
            <If when={(details()?.about ?? "") !== ""}><Text class="text-sm text-foreground">{details()?.about ?? ""}</Text></If>
            <If when={chapters().length > 0}>
              <Heading text={t("出现的章节")} />
              <View>
                {(all() ? chapters() : chapters().slice(0, MANY)).map((place) => (
                  <ListItem accessibilityLabel={t("跳到：{0}", partTitle(place.part))} onPress={() => jump(place)}>
                    <Text class="flex-1 text-sm text-foreground" style={{ minWidth: 0, numberOfLines: 1 }}>{partTitle(place.part)}</Text>
                    <If when={(place.count ?? 0) > 0}><Caption>{t("{0} 次", place.count ?? 0)}</Caption></If>
                  </ListItem>
                ))}
                <If when={!all() && chapters().length > MANY}>
                  <Button class="self-start" size="small" variant="ghost" label={t("显示全部 {0} 章", chapters().length)} onPress={() => all.set(true)} />
                </If>
              </View>
            </If>
            <If when={relations().length > 0}>
              <Heading text={t("关系")} />
              <View>
                {relations().map((relation) => (
                  <View class="flex-row items-center">
                    <View class="flex-1" style={{ minWidth: 0 }}>
                      <TallRow touch={props.touch} label={`${tieText(relation, details()?.id ?? "")} ${relation.other.name}`} onPress={() => pick(relation.other.id)}>
                        <View class="flex-row items-center gap-1.5">
                          <Text class="text-xs text-muted-foreground" style={{ flexShrink: 0, maxWidth: 110, numberOfLines: 1 }}>{tieText(relation, details()?.id ?? "")}</Text>
                          <KindSign kind={relation.other.kind} size={11} />
                          <Text class="flex-1 text-sm text-foreground" style={{ minWidth: 0, numberOfLines: 1 }}>{relation.other.name}</Text>
                        </View>
                        <If when={relation.about !== ""}><Text class="text-xs text-muted-foreground" style={{ numberOfLines: 3 }}>{relation.about}</Text></If>
                        <If when={relation.concluded}><Text class="text-xs text-muted-foreground italic">{t("由模型从全书归纳，原文没有直接说")}</Text></If>
                      </TallRow>
                    </View>
                    <If when={relation.places.length > 0}>
                      <View
                        role="button" accessibilityLabel={t("看原文：{0}", relation.other.name)} class="items-center justify-center rounded-md hover:bg-foreground/10" style={{ width: props.touch ? 44 : 26, height: props.touch ? 44 : 26 }}
                        onPress={() => jump(relation.places[0])}
                      >
                        <Glyph name="book" size={14} />
                      </View>
                    </If>
                  </View>
                ))}
              </View>
            </If>
            <If when={quotes().length > 0}>
              <Heading text={t("原文依据")} />
              <View class="gap-1">
                {quotes().map((place) => (
                  <View role="button" accessibilityLabel={t("看原文：{0}", place.quote ?? "")} class="rounded-md border-l-2 border-border py-1 pl-2 pr-1 hover:bg-foreground/5" onPress={() => jump(place)}>
                    <Text class="text-sm text-foreground" style={{ numberOfLines: 4 }}>{place.quote ?? ""}</Text>
                    <Caption>{partTitle(place.part)}</Caption>
                  </View>
                ))}
              </View>
            </If>
            <If when={(details()?.elsewhere.length ?? 0) > 0}>
              <Heading text={t("其他书里也有")} />
              {(details()?.elsewhere ?? []).map((other) => (
                <TallRow
                  touch={props.touch} label={t("打开《{0}》", other.title)}
                  onPress={() => {
                    if (props.onBook)
                      return props.onBook(other.book);
                    const book = recentDocuments().find(({ id }) => id === other.book);
                    if (book)
                      void openKnown(book);
                    return undefined;
                  }}
                >
                  <Text class="text-sm text-foreground" style={{ numberOfLines: 1 }}>{other.title}</Text>
                  <Text class="text-xs text-muted-foreground" style={{ numberOfLines: 2 }}>{other.about}</Text>
                </TallRow>
              ))}
            </If>
            <View class="flex-row flex-wrap gap-1 pt-2">
              <If when={props.graph}>
                <Button size="small" label={t("以此为中心")} onPress={() => batch(() => {
                  wayTo.set(null);
                  centre.set(details()?.id ?? "");
                })} />
                <Button size="small" label={t("和谁的联系…")} onPress={() => pair("way")} />
              </If>
              <Button size="small" variant="ghost" label={t("和另一项是同一个…")} onPress={() => pair("same")} />
              <Button size="small" variant="ghost" label={t("不要这一项")} onPress={() => void hideEntity(details()?.id ?? "")} />
            </View>
          </View>
        </Scroll>
      </View>
    </If>
  );
}

/** How far the reading is, wherever the reader is meanwhile. */
export function ReadingBar() {
  return (
    <If when={reading()}>
      <View testID="reading" class="gap-1.5 border-b border-border px-3 py-2">
        <View class="flex-row items-center gap-2">
          <Text class="flex-1 text-xs text-foreground" style={{ numberOfLines: 1 }}>
            {reading()?.state === "joining" ? t("正在归纳全书…") : reading()?.state === "pausing" ? t("读完手上这几章就停…")
              : t("正在读《{0}》：{1}/{2}", reading()?.title ?? "", reading()?.done ?? 0, reading()?.wanted ?? 0)}
          </Text>
          <Button size="small" variant="ghost" label={reading()?.state === "running" ? t("暂停") : t("立即停止")} onPress={pauseReading} />
        </View>
        <Progress value={100 * (reading()?.done ?? 0) / Math.max(1, reading()?.wanted ?? 1)} indeterminate={reading()?.state === "joining"} />
        <Caption>{t("已用约 {0} 个 token", ((reading()?.input ?? 0) + (reading()?.output ?? 0)).toLocaleString())}</Caption>
      </View>
    </If>
  );
}

export function ReadingFailure() {
  return (
    <If when={readingFailure() !== null && reading() === null}>
      <View class="flex-row items-center gap-2 border-b border-border px-3 py-2">
        <Text class="flex-1 text-xs text-destructive">{readingFailure()?.message ?? ""}</Text>
        <IconButton icon="x" size="small" label={t("知道了")} onPress={() => readingFailure.set(null)} />
      </View>
    </If>
  );
}

/** The side of the window: the list, or the one that was chosen. */
export function KnowledgeSide() {
  return (
    <View class="flex-1" style={{ minHeight: 0 }}>
      <ReadingBar />
      <If when={chosen() !== "" && pairing() === null} else={<EntityList />}><EntityCard onClose={() => chosen.set("")} /></If>
    </View>
  );
}
