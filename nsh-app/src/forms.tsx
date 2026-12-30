import { t, tn } from "./i18n";
import { effect, keymap, signal, untracked, View } from "nsh";
import { Input } from "nsh/base";
import { Menu } from "nsh/desktop";
import { toast } from "nsh-omarchy";
import { Pdf } from "ultra-reader-native";
import { answersOf, forgetAnswers, keepAnswer } from "./answers";
import type { Answer } from "./answers";
import { beforeLeaving, plainId, currentSpread, documentId, documentPath, documentTitle, errorText, formEdits, hasForm, pageVersion, reloadDocument } from "./store";
import type { PageRect } from "./types";

/** A field of a form on its page. */
interface Field {
  index: number;
  kind: "text" | "check" | "radio" | "choice" | "list";
  rect: PageRect;
  label: string;
  value: string;
  options: string[];
  chosen: number[];
  checked: boolean;
  multiline: boolean;
  secret: boolean;
  editable: boolean;
  several: boolean;
  /** The most letters it takes, or 0. */
  most: number;
}

/** The fields of the pages that are shown, as they are filled in now, and whose they are. */
const known = signal<{ id: string; pages: Record<number, Field[]> }>({ id: "", pages: {} });
const fieldsOf = (page: number) => hasForm() && known().id === documentId() ? known().pages[page] ?? [] : [];
/** The text field that is being written in. */
const editing = signal<{ id: string; page: number; field: Field } | null>(null);
const typed = signal("");
/** Whether the reader was told in this session where the answers are kept. */
let told = false;

export const filledIn = () => {
  formEdits();
  return answersOf(plainId()).length > 0;
};

const inside = (rect: PageRect, point: { x: number; y: number }) =>
  point.x >= rect.x && point.x <= rect.x + rect.width && point.y >= rect.y && point.y <= rect.y + rect.height;

export const fieldUnder = (page: number, point: { x: number; y: number }) =>
  fieldsOf(page).findLast((field) => inside(field.rect, point));

async function fill(page: number, field: Field, answer: Answer) {
  const id = documentId();
  try {
    await Pdf.fill(JSON.stringify([{ page, field: field.index, answer }]));
  } catch (error) {
    toast({ id: "form", title: t("无法填写"), description: tn(errorText(error)), kind: "error" });
    return;
  }
  // What is hidden while it is typed is not kept on the disk either.
  if (!field.secret)
    keepAnswer(id, page, field.index, answer);
  if (id !== documentId())
    return;
  formEdits.update((edits) => edits + 1);
  if (!told) {
    told = true;
    toast({
      id: "form", title: t("填写的内容保存在这台电脑上"), description: t("原文件不会改动。填好后可以另存为新的 PDF。"), timeout: 6000,
      action: { label: t("另存为…"), onAction: () => void saveFilledCopy() },
    });
  }
}

function write(page: number, field: Field) {
  typed.set(field.value);
  editing.set({ id: documentId(), page, field });
}

/** Takes over what was typed, and closes the field. */
export async function finishField() {
  const now = editing();
  if (!now)
    return;
  editing.set(null);
  if (typed() !== now.field.value && now.id === documentId())
    await fill(now.page, now.field, { text: typed() });
}

beforeLeaving.push(() => finishField());

/** Goes on to the text field after this one on its page, or before it. */
function nextField(step: 1 | -1) {
  const now = editing();
  if (!now)
    return;
  const texts = fieldsOf(now.page).filter(({ kind }) => kind === "text");
  const next = texts[texts.findIndex(({ index }) => index === now.field.index) + step];
  void finishField();
  if (next)
    setTimeout(() => write(now.page, next), 0);
}

export function pressField(page: number, field: Field) {
  if (field.kind === "text") {
    write(page, field);
  } else if (field.kind === "check") {
    void fill(page, field, { checked: !field.checked });
  } else if (field.kind === "radio") {
    if (!field.checked)
      void fill(page, field, { checked: true });
  } else {
    void Menu.popup([
      ...field.options.map((label, index) => ({
        label, checked: field.chosen.includes(index),
        onSelect: () => void fill(page, field, {
          chosen: !field.several ? [index] : field.chosen.includes(index) ? field.chosen.filter((other) => other !== index) : [...field.chosen, index].sort((a, b) => a - b),
        }),
      })),
      ...(field.editable ? [{ type: "separator" as const }, { label: t("填写别的内容…"), onSelect: () => write(page, field) }] : []),
    ]);
  }
}

/** Begins with the first text field of the pages that are shown. */
export function startForm() {
  for (const page of currentSpread()) {
    const field = fieldsOf(page).find(({ kind }) => kind === "text");
    if (field) {
      write(page, field);
      return;
    }
  }
  toast({ id: "form", title: t("这一页没有可以填写的文字栏"), timeout: 2000 });
}

export async function saveFilledCopy() {
  try {
    const name = documentPath().split(/[\\/]/).at(-1)?.replace(/\.pdf$/i, "") ?? documentTitle();
    const path = await Pdf.pickTarget(t("另存为填好的 PDF"), `${t("{0}（已填写）", name)}.pdf`, "PDF", "pdf");
    if (path === "")
      return;
    await Pdf.saveWithMarks(path, "[]");
    toast({ id: "form", title: t("已保存填好的 PDF"), description: path, kind: "success", timeout: 2500 });
  } catch (error) {
    toast({ id: "form", title: t("无法保存填好的 PDF"), description: tn(errorText(error)), kind: "error" });
  }
}

/** Takes away what was filled in. It can be brought back for a moment. */
export async function clearForm() {
  const id = plainId();
  const before = answersOf(id);
  editing.set(null);
  forgetAnswers(id);
  await reloadDocument(false);
  toast({
    id: "form", title: t("已清空填写的内容"), timeout: 6000,
    action: {
      label: t("撤销"),
      onAction: () => {
        before.forEach(({ page, field, answer }) => keepAnswer(id, page, field, answer));
        if (id === plainId())
          void reloadDocument(false);
      },
    },
  });
}

/** The least height to type in, in points: a field of a page shown small is lower. */
const EDITOR_HEIGHT = 22;

function Editor(props: { field: Field | undefined; place: (rect: PageRect) => PageRect; size: () => { width: number; height: number } }) {
  const field = untracked(() => props.field);
  const box = () => {
    const rect = props.place(field?.rect ?? { x: 0, y: 0, width: 0, height: 0 });
    const height = Math.max(EDITOR_HEIGHT, rect.height * props.size().height);
    const top = (rect.y + rect.height / 2) * props.size().height - height / 2;
    return { left: rect.x * props.size().width, top, width: Math.max(60, rect.width * props.size().width), height };
  };
  keymap.bind("escape", () => editing.set(null), { when: "always" });
  keymap.bind("tab", () => nextField(1), { when: "always" });
  keymap.bind("shift+tab", () => nextField(-1), { when: "always" });
  return (
    <Input
      testID="form-editor" autoFocus selectTextOnFocus accessibilityLabel={field?.label ?? ""} multiline={field?.multiline ?? false}
      masked={field?.secret ?? false} {...(field && field.most > 0 ? { maxLength: field.most } : {})}
      value={typed()} onChange={({ value }) => typed.set(value)} onSubmit={finishField} onBlur={finishField}
      submitBehavior={field?.multiline ? "newline" : "blurAndSubmit"}
      class="absolute border border-primary"
      // Written on white, whatever colors the page has.
      style={{
        ...box(), paddingHorizontal: 3, paddingVertical: field?.multiline ? 2 : 0, backgroundColor: "#ffffff", color: "#18191e",
        fontSize: field?.multiline ? 13 : Math.max(11, Math.min(18, box().height * 0.62)),
      }}
    />
  );
}

/** Shows where a page can be filled in, and the field that is written in. */
export function FormFields(props: { index: () => number; place: (rect: PageRect) => PageRect; size: () => { width: number; height: number } }) {
  effect(() => {
    const page = props.index();
    const version = pageVersion();
    const id = documentId();
    if (!hasForm())
      return;
    void Pdf.fields(page).then((answer) => {
      if (version === pageVersion())
        known.update((before) => ({ id, pages: { ...(before.id === id ? before.pages : {}), [page]: JSON.parse(answer) as Field[] } }));
    }).catch(() => undefined);
  });
  const own = () => fieldsOf(props.index());
  return (
    <>
      <If when={own().length > 0}>
        <View class="absolute" style={{ left: 0, top: 0, right: 0, bottom: 0, pointerEvents: "none" }}>
          {own().map((field) => (
            <View
              testID={`field-${field.index}`} class="absolute"
              style={{
                left: `${props.place(field.rect).x * 100}%`, top: `${props.place(field.rect).y * 100}%`,
                width: `${props.place(field.rect).width * 100}%`, height: `${props.place(field.rect).height * 100}%`, backgroundColor: "#3b82f61f",
              }}
            />
          ))}
        </View>
      </If>
      {[editing()].filter((now) => now?.page === props.index() && now.id === documentId()).map((now) => (
        <Editor field={now?.field} place={props.place} size={props.size} />
      ))}
    </>
  );
}
