import { t } from "./i18n";
import { batch, computed, List, signal, Text, View } from "nsh";
import { Caption, IconButton, Input, ListItem } from "nsh-omarchy";
import { Pdf } from "ultra-reader-native";
import { afterLayout, currentPage, documentVersion, jumpToPage, pages, showSidebar, sidebarTab } from "./store";
import type { TextMatch } from "./types";

const TYPING_PAUSE = 250;
const MAX_MATCHES = 2000;

export const searchOpen = signal(false);
export const searchQuery = signal("");
export const matches = signal<TextMatch[]>([]);
/** The match the reader is at, from 0, or -1. */
export const activeMatch = signal(-1);
const searching = signal(false);

let generation = 0;
let typingTimer: ReturnType<typeof setTimeout> | undefined;

/** The matches of each page with their place among all of them. */
const matchesByPage = computed<Map<number, { match: TextMatch; index: number }[]>>(() => {
  const result = new Map<number, { match: TextMatch; index: number }[]>();
  matches().forEach((match, index) => {
    const list = result.get(match.page);
    if (list)
      list.push({ match, index });
    else
      result.set(match.page, [{ match, index }]);
  });
  return result;
});

export const matchesOn = (page: number) => matchesByPage().get(page) ?? [];

export function showMatch(index: number) {
  const match = matches()[index];
  if (!match)
    return;
  activeMatch.set(index);
  jumpToPage(match.page + 1);
}

export function nextMatch(direction: 1 | -1) {
  const count = matches().length;
  if (count > 0)
    showMatch((activeMatch() + direction + count) % count);
}

/** Searches the document. With `stay`, the reader is not taken to a match: the page was only laid out anew. */
async function search(query: string, stay = false) {
  const own = ++generation;
  batch(() => {
    matches.set([]);
    activeMatch.set(-1);
    searching.set(query !== "");
  });
  if (query === "")
    return;
  const version = documentVersion();
  const startPage = currentPage() - 1;
  const found: TextMatch[] = [];
  try {
    for (let page = 0; page < pages().length && found.length < MAX_MATCHES;) {
      const answer = JSON.parse(await Pdf.search(query, page)) as { matches: TextMatch[]; next: number };
      if (own !== generation || version !== documentVersion())
        return;
      page = Math.max(page + 1, answer.next);
      if (answer.matches.length === 0)
        continue;
      found.push(...answer.matches);
      matches.set([...found]);
      // The first match from here on. The ones before come after the end.
      if (!stay && activeMatch() < 0) {
        const here = found.findIndex((match) => match.page >= startPage);
        if (here >= 0)
          showMatch(here);
      }
    }
    if (!stay && activeMatch() < 0)
      showMatch(0);
  } finally {
    if (own === generation)
      searching.set(false);
  }
}

// What was found is on other pages once a book is set in another size.
afterLayout.push(() => {
  if (searchQuery().trim() !== "")
    void search(searchQuery().trim(), true);
});

export function setQuery(query: string) {
  searchQuery.set(query);
  clearTimeout(typingTimer);
  typingTimer = setTimeout(() => void search(query.trim()), TYPING_PAUSE);
}

export function openSearch() {
  if (pages().length > 0)
    searchOpen.set(true);
}

export function closeSearch() {
  clearTimeout(typingTimer);
  ++generation;
  batch(() => {
    searchOpen.set(false);
    searchQuery.set("");
    matches.set([]);
    activeMatch.set(-1);
    searching.set(false);
    if (sidebarTab() === "search")
      sidebarTab.set("pages");
  });
}

function countText() {
  if (searchQuery().trim() === "")
    return "";
  if (matches().length === 0)
    return searching() ? t("正在搜索…") : t("没有结果");
  return `${activeMatch() + 1} / ${matches().length}${matches().length >= MAX_MATCHES ? "+" : ""}`;
}

/** The search field, over the corner of the document. */
export function SearchBar() {
  return (
    <If when={searchOpen()}>
      <View
        testID="search-bar"
        class="absolute flex-row items-center gap-1 border border-border bg-background px-2 py-2 shadow-md"
        style={{ top: 12, right: 16 }}
      >
        <Input
          autoFocus placeholder={t("搜索文档")} accessibilityLabel={t("搜索文档")} style={{ width: 200 }}
          value={searchQuery()} onChange={({ value }) => setQuery(value)} onSubmit={() => nextMatch(1)}
        />
        <View class="items-center" style={{ minWidth: 72 }}><Caption>{countText()}</Caption></View>
        <IconButton icon="chevron-up" label={t("上一个结果")} disabled={matches().length === 0} onPress={() => nextMatch(-1)} />
        <IconButton icon="chevron-down" label={t("下一个结果")} disabled={matches().length === 0} onPress={() => nextMatch(1)} />
        <IconButton
          icon="menu" label={t("列出全部结果")} disabled={matches().length === 0}
          selected={showSidebar() && sidebarTab() === "search"}
          onPress={() => batch(() => {
            showSidebar.set(true);
            sidebarTab.set("search");
          })}
        />
        <IconButton icon="x" label={t("关闭搜索")} onPress={closeSearch} />
      </View>
    </If>
  );
}

export function SearchResults() {
  return (
    <List
      each={matches()} style={{ flex: 1, minHeight: 0 }} estimatedItemSize={64} contentClass="p-2"
      keyExtractor={(match, index) => `${match.page}:${index}`}
    >
      {(match, index) => (
        <ListItem
          selected={activeMatch() === index()} onPress={() => showMatch(index())}
          accessibilityLabel={t("第 {0} 页：{1}{2}{3}", match().page + 1, match().before, match().text, match().after)}
          style={{ height: 64 }}
        >
          <View class="flex-1 gap-1" style={{ minWidth: 0 }}>
            <Caption>{t("第 {0} 页", match().page + 1)}</Caption>
            <Text class="text-xs text-foreground" style={{ numberOfLines: 2 }}>
              {`${match().before.length > 10 ? `…${match().before.slice(-10)}` : match().before}`}
              <Text class="text-xs font-semibold text-primary">{match().text}</Text>
              {match().after}
            </Text>
          </View>
        </ListItem>
      )}
    </List>
  );
}
