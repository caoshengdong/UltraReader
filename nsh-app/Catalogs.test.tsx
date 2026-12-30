import { expect, open } from "nsh/test";
import { fixturePath, headless } from "./src/test-support";

const ATOM = { "content-type": "application/atom+xml" };
const page = (title: string, rest: string) => ({ headers: ATOM, body: `<?xml version="1.0"?><feed xmlns="http://www.w3.org/2005/Atom"><title>${title}</title>${rest}</feed>` });
const leaf = (title: string, href: string) => `<entry><title>${title}</title><content type="text">说明</content><link type="application/atom+xml;profile=opds-catalog" rel="subsection" href="${href}"/></entry>`;
const book = (title: string, links: string) => `<entry><title>${title}</title><author><name>Carroll</name></author>${links}</entry>`;
const file = (type: string, href: string) => `<link type="${type}" rel="http://opds-spec.org/acquisition" href="${href}"/>`;

headless("a catalog is gone through and searched, and a book is fetched from it", async () => {
  const kept: unknown[][] = [];
  const app = await open("./App.tsx", {
    width: 1200, height: 800, platform: "linux", locale: "zh-CN",
    network: {
      "https://books.test/opds/": page("Books", `<link rel="search" type="application/atom+xml" href="/find?q={searchTerms}"/>${leaf("Popular", "popular")}`),
      "https://books.test/opds/popular": page("Popular", `<link rel="next" type="application/atom+xml" href="?at=2"/>${book("Only on paper", file("application/zip", "a.zip"))}`),
      "https://books.test/opds/popular?at=2": page("Popular", book("Second page", file("application/pdf", "b.pdf"))),
      "https://books.test/find?q=white%20rabbit": page("Found", book("Alice", file("application/pdf", "/alice.pdf") + file("application/epub+zip", "/alice.epub"))),
      "https://books.test/alice.epub": { headers: { "content-type": "application/epub+zip" }, body: "PK book" },
      "https://books.test/opds/gone": { status: 404 },
    },
    modules: { "ultra-reader-native": {
      "Pdf.pickFolder": () => fixturePath("books").replace(/\/$/, ""),
      "Pdf.keepBook": (...parts: unknown[]) => {
        kept.push(parts);
        return fixturePath("books/sample.epub");
      },
    } },
  });
  await app.press("从网上的书库找书…");
  await app.waitFor("打开书库 Project Gutenberg");
  // Nothing goes out before a catalog is chosen.
  expect(app.requests()).toHaveLength(0);
  await app.press("添加书库…");
  await app.type("书库地址", "books.test/opds/");
  await app.press("添加");
  await app.press("查看 Popular");
  await app.waitFor("text:没有能读的格式");
  await app.press("更多");
  await app.waitFor("下载 Second page");
  await app.waitFor("text:Only on paper");
  await app.type("在书库里搜索", "white rabbit");
  await app.submit("在书库里搜索");
  await app.press("下载 Alice");
  await app.waitFor("text:已下载《Alice》");
  // The EPUB is taken rather than the PDF, as it is.
  expect(kept[0]?.slice(1)).toEqual(["Alice", "epub", btoa("PK book")]);
  await app.press("上一页");
  await app.waitFor("text:Only on paper");
  await app.press("打开");
  await app.waitFor("第 1 页");
  expect(JSON.parse(app.storage().catalogs ?? "{}").sources).toHaveLength(2);
});

headless("a catalog that cannot be read says why", async () => {
  const app = await open("./App.tsx", {
    width: 1200, height: 800, platform: "linux", locale: "zh-CN",
    storage: { catalogs: JSON.stringify({ sources: [{ name: "Gone", url: "https://a.test/" }, { name: "Page", url: "https://b.test/" }, { name: "Bad", url: "file:///etc" }] }) },
    network: { "https://a.test/": { status: 503 }, "https://b.test/": { body: "<html><body>Hello</body></html>" } },
  });
  await app.press("从网上的书库找书…");
  await app.press("打开书库 Gone");
  await app.waitFor("text:服务器回答 503");
  await app.press("上一页");
  await app.press("打开书库 Page");
  await app.waitFor("text:这个地址不是书库（OPDS）");
  await app.press("上一页");
  expect(app.count("打开书库 Bad")).toBe(0);
  await app.keyboard.press("escape");
  await app.waitFor("打开文件…");
});
