// The page for whoever looks at what was given. All of that comes from strangers: it is put in as text only.
"use strict";
const TEXTS = {
  en: {
    title: "Review contributions", pending: "Waiting", accepted: "Handed out", token: "Admin token", open: "Open",
    tokenAbout: "The value of ULTRA_ADMIN_TOKEN on the server. It is not kept: enter it again after reloading.",
    wrong: "This is not the admin token.", failed: "The server did not answer as expected.", nonePending: "Nothing is waiting.", noneAccepted: "Nothing is handed out yet.",
    accept: "Accept", reject: "Reject", take: "Withdraw it from readers", sure: "Really? Its content is deleted", done: "Done.", choose: "Choose one from the list.",
    counts: (entries, relations) => `${entries} ${entries === 1 ? "entry" : "entries"} · ${relations} ${relations === 1 ? "relation" : "relations"}`, by: (model) => `Read by ${model || "an unknown model"}`, noAuthor: "Author not given",
    look: "Look for insults, advertising, claims about living people, and long passages copied from a book in copyright.", entries: "Entries", relations: "Relations", aka: "also",
    kinds: { person: "Person", group: "Group", place: "Place", event: "Event", thing: "Thing", work: "Work", idea: "Idea" },
  },
  zh: {
    title: "审核贡献", pending: "等待审核", accepted: "已公开", token: "管理口令", open: "进入",
    tokenAbout: "服务器上 ULTRA_ADMIN_TOKEN 的值。这里不会保存，刷新后要重新填。",
    wrong: "管理口令不对。", failed: "服务器没有正常回答。", nonePending: "没有等待审核的贡献。", noneAccepted: "还没有公开的贡献。",
    accept: "收下并公开", reject: "拒绝", take: "不再公开", sure: "确定吗？内容会被删除", done: "已处理。", choose: "从列表里选一份。",
    counts: (entries, relations) => `${entries} 项 · ${relations} 条关系`, by: (model) => `由 ${model || "未知的模型"} 读出`, noAuthor: "没有写作者",
    look: "留意辱骂、广告、对在世者的不实说法，以及从有版权的书里大段抄来的文字。", entries: "条目", relations: "关系", aka: "又名",
    kinds: { person: "人物", group: "群体", place: "地点", event: "事件", thing: "事物", work: "作品", idea: "概念" },
  },
};
const isChinese = navigator.language.toLowerCase().startsWith("zh");
const t = isChinese ? TEXTS.zh : TEXTS.en;
document.documentElement.lang = isChinese ? "zh" : "en";
document.title = `UltraReader · ${t.title}`;
for (const one of document.querySelectorAll("[data-text]")) one.textContent = t[one.dataset.text];

const $ = (id) => document.getElementById(id);
let token = "";
let state = "pending";
let all = [];
/** Counts what was asked for: an answer that comes after another was chosen is left out. */
let turn = 0;

function make(name, content = [], more = {}) {
  const made = Object.assign(document.createElement(name), more);
  made.append(...[content].flat());
  return made;
}
const say = (text) => { $("message").textContent = text; };

async function ask(path, method = "GET") {
  const answer = await fetch(`/v1/contributions${path}`, { method, headers: { Authorization: `Bearer ${token}` }, cache: "no-store" });
  if (answer.status === 401) throw new Error(t.wrong);
  if (!answer.ok) throw new Error(t.failed);
  return answer.json();
}

async function show() {
  const own = ++turn;
  const { contributions } = await ask(`?state=${state}`);
  if (own !== turn) return;
  all = contributions.sort((one, other) => one.given - other.given);
  for (const one of $("states").children) one.setAttribute("aria-pressed", String(one.dataset.state === state));
  $("enter").hidden = true;
  $("states").hidden = $("work").hidden = false;
  $("list").replaceChildren(...all.map((one) => {
    const button = make("button", [make("b", one.book.title), make("small", `${one.book.author || t.noAuthor} · ${t.counts(one.entities, one.relations)}`), make("small", new Date(one.given * 1000).toLocaleString())], { type: "button" });
    button.addEventListener("click", () => attempt(() => open(one, button)));
    return make("li", button);
  }));
  $("one").hidden = false;
  $("one").replaceChildren(make("p", all.length > 0 ? t.choose : state === "pending" ? t.nonePending : t.noneAccepted, { className: "quiet" }));
}

const table = (rows) => make("table", make("tbody", rows.map((cells) => make("tr", cells.map((cell) => make("td", cell))))));

async function open(about, button) {
  const own = ++turn;
  const { findings } = await ask(`/${about.id}`);
  if (own !== turn) return;
  for (const one of $("list").querySelectorAll("button")) one.setAttribute("aria-current", String(one === button));
  const { claims = [], links = [] } = findings;
  const name = (index) => claims[index]?.name ?? "?";
  const judge = (label, verdict, className) => {
    const act = make("button", label, { type: "button", className });
    let isSure = verdict === "accept";
    act.addEventListener("click", () => {
      if (!isSure) {
        // What is refused cannot be had back.
        isSure = true;
        act.textContent = t.sure;
        return;
      }
      act.disabled = true;
      void attempt(async () => {
        await ask(`/${about.id}/${verdict}`, "POST");
        await show();
        say(t.done);
      }).finally(() => { act.disabled = false; });
    });
    return act;
  };
  $("one").replaceChildren(
    make("h2", about.book.title), make("p", `${about.book.author || t.noAuthor} · ${t.by(about.model)}`, { className: "quiet" }), make("p", t.look, { className: "quiet" }),
    make("div", state === "pending" ? [judge(t.accept, "accept", "primary"), judge(t.reject, "reject", "danger")] : [judge(t.take, "reject", "danger")], { className: "acts" }),
    make("h3", `${t.entries} · ${claims.length}`),
    table(claims.map((one) => [t.kinds[one.kind] ?? one.kind, [make("b", one.name), ...(one.aliases?.length ? [` ${t.aka} ${one.aliases.join(isChinese ? "、" : ", ")}`] : []), make("div", [one.time, one.about].filter(Boolean).join(" · "), { className: "quiet" })]])),
    make("h3", `${t.relations} · ${links.length}`),
    table(links.map((one) => [one.label || one.tie, [`${name(one.from)} → ${name(one.to)}`, make("div", one.about ?? "", { className: "quiet" })]])),
  );
  scrollTo({ top: 0 });
}

async function attempt(work) {
  say("");
  try {
    await work();
  } catch (error) {
    say(error instanceof TypeError ? t.failed : error.message);
  }
}

$("enter").addEventListener("submit", (event) => {
  event.preventDefault();
  token = $("token").value.trim();
  void attempt(async () => {
    await show();
    $("token").value = "";
  });
});
$("states").addEventListener("click", ({ target }) => {
  if (!target.dataset.state) return;
  state = target.dataset.state;
  void attempt(show);
});
