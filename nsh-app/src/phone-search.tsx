import { Input } from "nsh/base";
import { batch, computed, keyboardFrame, List, safeArea, signal, Text, token, View, windowSize } from "nsh";
import { Pdf } from "ultra-reader-native";
import { t } from "./i18n";
import { Glyph } from "./icons";
import { afterTurn, barsShown, documentId, jump, page, pages, panel, version } from "./phone";
import type { TextMatch } from "./types";

/** Searching the open book on a phone: a list of what was found, and marks on the pages. */

const TYPING_PAUSE = 300;
const MOST = 1000;

export const query = signal("");
export const matches = signal<TextMatch[]>([]);
/** The match the reader is at, from 0, or -1. */
export const active = signal(-1);
const searching = signal(false);

const byPage = computed(() => {
  const result = new Map<number, { match: TextMatch; at: number }[]>();
  matches().forEach((match, at) => result.set(match.page, [...result.get(match.page) ?? [], { match, at }]));
  return result;
});
export const matchesOn = (index: number) => byPage().get(index) ?? [];

let wish = 0;
let typing: ReturnType<typeof setTimeout> | undefined;

async function search(words: string) {
  const own = ++wish;
  of = documentId();
  batch(() => {
    matches.set([]);
    active.set(-1);
    searching.set(words !== "");
  });
  const before = version();
  const found: TextMatch[] = [];
  try {
    for (let from = 0; words !== "" && from < pages().length && found.length < MOST;) {
      const answer = JSON.parse(await Pdf.search(words, from)) as { matches: TextMatch[]; next: number };
      if (own !== wish || before !== version())
        return;
      from = Math.max(from + 1, answer.next);
      if (answer.matches.length > 0) {
        found.push(...answer.matches);
        matches.set([...found]);
      }
    }
  } catch {
    // What was found until then is shown.
  } finally {
    if (own === wish)
      searching.set(false);
  }
}

export function setQuery(words: string) {
  query.set(words);
  clearTimeout(typing);
  typing = setTimeout(() => void search(words.trim()), TYPING_PAUSE);
}

export function endSearch() {
  clearTimeout(typing);
  ++wish;
  batch(() => {
    query.set("");
    matches.set([]);
    active.set(-1);
    searching.set(false);
  });
}

let of = "";
// What was found is on other pages once a book is set in another size, and another book has other words.
afterTurn.push((anew) => {
  if (!anew || query().trim() === "")
    return;
  if (of === documentId())
    void search(query().trim());
  else
    endSearch();
});

function show(at: number) {
  const match = matches()[at];
  if (!match)
    return;
  batch(() => {
    active.set(at);
    panel.set("");
    barsShown.set(false);
  });
  if (match.page !== page())
    jump(match.page);
}

const step = (by: 1 | -1) => show((active() + by + matches().length) % matches().length);

/** The words before a match, as many as are of use. No word is cut. */
export const lead = (before: string) => before.length <= 24 ? before : `…${before.slice(-24).replace(/^[\p{Script=Latin}\p{Script=Cyrillic}\p{M}\p{N}'’-]+(?=.)/u, "").trimStart()}`;

/** The search field and what was found, over the whole screen. */
export function SearchPanel() {
  const told = () => query().trim() === "" ? "" : matches().length > 0 ? `${t("结果")}: ${matches().length}${matches().length >= MOST ? "+" : ""}` : searching() ? t("正在搜索…") : t("没有结果");
  return (
    <View testID="phone-search-panel" class="absolute inset-0 bg-background" style={{ paddingTop: safeArea().top + 8, paddingLeft: safeArea().left, paddingRight: safeArea().right }}>
      <View class="flex-row items-center gap-3 px-4 pb-2">
        <SearchField autoFocus value={query()} placeholder={t("搜索文档")} onChange={setQuery} />
        <View role="button" hitSlop={8} class="active:opacity-50" onPress={() => { if (active() < 0) endSearch(); panel.set(""); }}><Text class="text-base text-primary">{t("完成")}</Text></View>
      </View>
      <Text testID="phone-search-count" class="px-5 pb-1 text-sm text-muted-foreground">{told()}</Text>
      <List
        each={matches()} style={{ flex: 1, minHeight: 0 }} estimatedItemSize={76} keyboardDismissMode="on-drag"
        ref={(list) => { if (active() >= 0) setTimeout(() => list.scrollToIndex({ index: active(), animated: false, viewPosition: 0.3 }), 0); }}
        contentInset={{ bottom: Math.max(safeArea().bottom, keyboardFrame().height) + 8 }} keyExtractor={(match, at) => `${match.page}:${at}`}
      >
        {(match, at) => (
          <View
            role="button" accessibilityLabel={t("第 {0} 页：{1}{2}{3}", match().page + 1, match().before, match().text, match().after)}
            class={`gap-1 px-5 py-3 active:bg-foreground/5 ${at() === active() ? "bg-foreground/5" : ""}`} onPress={() => show(at())}
          >
            <Text class="text-xs text-muted-foreground">{t("第 {0} 页", match().page + 1)}</Text>
            <Text class="text-base text-foreground" style={{ numberOfLines: 2 }}>
              {lead(match().before)}
              <Text class="text-base font-semibold text-primary">{match().text}</Text>
              {match().after}
            </Text>
          </View>
        )}
      </List>
    </View>
  );
}

/** A field to search with, as wide as there is room. */
export function SearchField(props: { value: string; placeholder: string; autoFocus?: boolean; onChange: (value: string) => void }) {
  return (
    <View class="flex-1 flex-row items-center gap-2 rounded-xl bg-muted px-3" style={{ height: 40 }}>
      <Glyph name="search" size={16} color={token("muted-foreground")} />
      <Input
        class="flex-1 text-base text-foreground" style={{ height: 40 }} value={props.value} placeholder={props.placeholder} accessibilityLabel={props.placeholder}
        autoFocus={props.autoFocus} autoCorrect={false} autoCapitalize="none" returnKeyType="search" onChange={({ value }) => props.onChange(value)}
      />
      <If when={props.value !== ""}>
        <View role="button" accessibilityLabel={t("关闭搜索")} hitSlop={10} class="active:opacity-50" onPress={() => props.onChange("")}><Glyph name="close" size={14} color={token("muted-foreground")} /></View>
      </If>
    </View>
  );
}

/** Leads through what was found while the pages are shown. */
export function SearchBar() {
  const button = "items-center justify-center rounded-full active:opacity-50";
  return (
    <View class="absolute inset-x-0 items-center" style={{ bottom: safeArea().bottom + 34, pointerEvents: "box-none" }}>
      <View testID="phone-search-bar" class="flex-row items-center rounded-full border border-border bg-popover px-2 shadow-lg" style={{ height: 48, maxWidth: windowSize().width - 32 }}>
        <View role="button" accessibilityLabel={t("上一个结果")} class={button} style={{ width: 44, height: 44 }} onPress={() => step(-1)}><Glyph name="left" size={20} /></View>
        <View role="button" accessibilityLabel={t("列出全部结果")} class="px-2 active:opacity-50" onPress={() => panel.set("search")}>
          <Text class="text-base text-foreground">{`${active() + 1} / ${matches().length}`}</Text>
        </View>
        <View role="button" accessibilityLabel={t("下一个结果")} class={button} style={{ width: 44, height: 44 }} onPress={() => step(1)}><Glyph name="right" size={20} /></View>
        <View role="button" accessibilityLabel={t("关闭搜索")} class={button} style={{ width: 44, height: 44 }} onPress={endSearch}><Glyph name="close" size={18} /></View>
      </View>
    </View>
  );
}
