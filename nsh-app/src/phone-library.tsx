import { Image, safeArea, Scroll, Text, token, View, windowSize } from "nsh";
import { t } from "./i18n";
import { Glyph } from "./icons";
import { open, opening, ordered, progressOf, takeIn, taking } from "./phone";
import type { PhoneBook } from "./phone";

const MARGIN = 20;
const GAP = 18;
/** The width the books have, clear of what the screen has at its sides when it lies on one. */
const room = () => windowSize().width - safeArea().left - safeArea().right - 2 * MARGIN;
const columns = () => Math.max(2, Math.floor((room() + GAP) / (150 + GAP)));
const coverWidth = () => Math.floor((room() - (columns() - 1) * GAP) / columns());

const progressText = (book: PhoneBook) => {
  const share = progressOf(book);
  return share < 0 ? t("未读") : share >= 1 ? t("读完") : `${Math.max(1, Math.round(share * 100))}%`;
};

/** The cover of a book, or its title on a plain one. */
function Cover(props: { book: PhoneBook; width: number }) {
  const height = () => Math.round(props.width * 1.45);
  return (
    <View class="overflow-hidden rounded-md bg-muted shadow-md" style={{ width: props.width, height: height(), opacity: opening() === props.book.path ? 0.6 : 1 }}>
      <If when={props.book.cover !== ""} else={
        <View class="flex-1 justify-between p-3">
          <Text class="text-base font-semibold text-foreground" style={{ numberOfLines: 5 }}>{props.book.title}</Text>
          <Text class="text-xs text-muted-foreground" style={{ numberOfLines: 2 }}>{props.book.author}</Text>
        </View>
      }>
        <Image src={props.book.cover} style={{ width: props.width, height: height(), objectFit: "cover" }} />
      </If>
    </View>
  );
}

function Tile(props: { book: PhoneBook }) {
  return (
    <View
      role="button" accessibilityLabel={t("打开 {0}", props.book.title)} class="gap-2 active:opacity-70" style={{ width: coverWidth() }}
      onPress={() => void open(props.book)}
    >
      <Cover book={props.book} width={coverWidth()} />
      <View class="gap-0.5">
        <Text class="text-sm font-medium text-foreground" style={{ numberOfLines: 1 }}>{props.book.title}</Text>
        <Text class="text-xs text-muted-foreground" style={{ numberOfLines: 1 }}>{progressText(props.book)}</Text>
      </View>
    </View>
  );
}

/** The book read last, with a way straight back into it. */
function GoOn(props: { book: PhoneBook }) {
  return (
    <View
      role="button" accessibilityLabel={`${t("继续阅读")}: ${props.book.title}`} class="flex-row items-center gap-4 rounded-2xl bg-muted p-4 active:opacity-70"
      onPress={() => void open(props.book)}
    >
      <Cover book={props.book} width={76} />
      <View class="flex-1 gap-1">
        <Text class="text-xs font-semibold text-primary">{t("继续阅读")}</Text>
        <Text class="text-lg font-semibold text-foreground" style={{ numberOfLines: 2 }}>{props.book.title}</Text>
        <Text class="text-sm text-muted-foreground" style={{ numberOfLines: 1 }}>{props.book.author}</Text>
        <View class="mt-2 h-1 overflow-hidden rounded-full bg-foreground/10">
          <View class="h-1 rounded-full bg-primary" style={{ width: `${Math.max(2, progressOf(props.book) * 100)}%` }} />
        </View>
      </View>
    </View>
  );
}

/** All the books, on the first screen of a phone. */
export function PhoneLibrary() {
  const last = () => ordered().find((book) => progressOf(book) >= 0 && progressOf(book) < 1);
  return (
    <Scroll testID="phone-library" class="flex-1 bg-background" contentStyle={{ paddingTop: safeArea().top + 12, paddingBottom: safeArea().bottom + 24, paddingLeft: safeArea().left + MARGIN, paddingRight: safeArea().right + MARGIN, gap: 22 }}>
      <View class="flex-row items-center justify-between">
        <Text class="font-bold text-foreground" style={{ fontSize: 34 }}>{t("书架")}</Text>
        <View
          role="button" accessibilityLabel={t("打开文件")} testID="phone-add" class="items-center justify-center rounded-full bg-muted active:opacity-60"
          style={{ width: 40, height: 40, opacity: taking() ? 0.5 : 1 }} onPress={() => void takeIn()}
        >
          <Glyph name="plus" size={20} color={token("primary")} />
        </View>
      </View>
      <If when={ordered().length > 0} else={
        <View class="items-center gap-4" style={{ paddingTop: 140 }}>
          <Glyph name="library" size={44} color={token("muted-foreground")} />
          <Text class="text-base text-muted-foreground">{t("这里还没有书")}</Text>
          <View role="button" class="rounded-full bg-primary px-6 py-3 active:opacity-70" onPress={() => void takeIn()}>
            <Text class="text-base font-semibold text-primary-foreground">{t("打开文件")}</Text>
          </View>
        </View>
      }>
        <If when={last() !== undefined}><GoOn book={last()!} /></If>
        <View class="flex-row flex-wrap" style={{ columnGap: GAP, rowGap: 24 }}>
          <Each of={ordered()} key={(book) => book.path}>{(book) => <Tile book={book()} />}</Each>
        </View>
      </If>
    </Scroll>
  );
}
