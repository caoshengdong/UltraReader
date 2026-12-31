//! A single page of HTML, and Markdown, which is read as the HTML it stands for. The pictures and
//! style sheets it names are read where they lie beside it or in folders there.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use markdown::{CompileOptions, Constructs, Options, ParseOptions};

use crate::css::Sheet;
use crate::encoding::decode_markup;
use crate::epub::{data_picture, has_scheme, outside_link};
use crate::finish::outline_from_headings;
use crate::html::{self, Host};
use crate::markup::{Doc, Tag};
use crate::model::{Book, Kind, Section, Target};
use crate::pictures::{Item, Store};
use crate::source::Source;
use crate::zip::percent_decode;
use crate::{Error, txt};

struct Page<'a> {
    folder: Option<&'a Path>,
    store: Store,
}

impl Page<'_> {
    /// The file an address in the page names. One outside the page's folder is not read.
    fn file(&self, address: &str) -> Option<PathBuf> {
        if has_scheme(address) || address.starts_with("//") {
            return None;
        }
        let path = percent_decode(address.split(['#', '?']).next()?);
        let path = Path::new(&path);
        let inside = path.components().all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
        let file = self.folder?.join(path);
        (inside && file.is_file()).then_some(file)
    }
}

impl Host for Page<'_> {
    fn link(&mut self, tag: &Tag<'_>) -> Option<Target> {
        let href = tag.attr_local("href")?.trim();
        match href.strip_prefix('#') {
            Some(anchor) => Some(Target::Place { section: 0, anchor: percent_decode(anchor) }),
            None => outside_link(href),
        }
    }

    fn picture(&mut self, tag: &Tag<'_>) -> Option<usize> {
        let src = tag.attr("src").or_else(|| tag.attr_local("href"))?.trim();
        if src.starts_with("data:") {
            return data_picture(src, &mut self.store);
        }
        let file = self.file(src)?;
        Some(self.store.add(src, Item::File(file)))
    }

    fn stylesheet(&mut self, href: &str) -> Option<Rc<Sheet>> {
        let text = decode_markup(&Source::open(&self.file(href)?).ok()?.read_all().ok()?);
        Some(Rc::new(Sheet::parse(&text, &mut |_| None)))
    }

    fn drawing(&mut self, svg: &str) -> Option<usize> {
        Some(self.store.add("drawing in the page", Item::Memory(svg.as_bytes().to_vec())))
    }
}

fn book_of(text: &str, stem: &str, folder: Option<&Path>) -> Book {
    let doc = Doc::parse(text);
    let mut page = Page { folder, store: Store::default() };
    let blocks = html::convert(text, &mut page, &[]);
    let mut sections = vec![Section { name: String::new(), blocks }];
    let outline = outline_from_headings(&mut sections, 3);
    let field = |name: &str| doc.root().find("head").and_then(|head| head.find(name)).map(|el| el.text()).unwrap_or_default();
    let author = doc.root().find_all("meta").into_iter().find(|meta| meta.attr("name").is_some_and(|name| name.eq_ignore_ascii_case("author")))
        .and_then(|meta| meta.attr("content")).unwrap_or("").to_owned();
    let title = Some(field("title")).filter(|title| !title.trim().is_empty()).unwrap_or_else(|| stem.to_owned());
    let root = doc.root().find("html");
    let attribute = |name: &str| root.as_ref().and_then(|html| html.attr(name)).unwrap_or("");
    Book {
        title, author, language: attribute("lang").to_owned(), kind: Kind::Text, sections, outline, pictures: Arc::new(page.store),
        cover: None, right_to_left: attribute("dir").eq_ignore_ascii_case("rtl"),
    }
}

pub(crate) fn open_html(data: &[u8], stem: &str, folder: Option<&Path>) -> Book {
    book_of(&decode_markup(data), stem, folder)
}

/// Whether the text begins with facts about it between two fences. A line `---` alone is only a rule,
/// which the parser takes for facts without an end, and then fails at the first list.
fn has_frontmatter(text: &str) -> bool {
    let mut lines = text.lines().map(str::trim_end);
    match lines.next() {
        Some(fence @ ("---" | "+++")) => lines.any(|line| line == fence),
        _ => false,
    }
}

pub(crate) fn open_markdown(data: &[u8], stem: &str, folder: Option<&Path>) -> Result<Book, Error> {
    let text = txt::decode(data)?;
    let options = Options {
        parse: ParseOptions { constructs: Constructs { frontmatter: has_frontmatter(&text), ..Constructs::gfm() }, ..ParseOptions::gfm() },
        // What HTML is in it is only read: nothing in a book is ever run.
        compile: CompileOptions { allow_dangerous_html: true, gfm_tagfilter: false, ..CompileOptions::gfm() },
    };
    // The parser gives up on some odd texts. They are still texts.
    let html = catch_unwind(AssertUnwindSafe(|| markdown::to_html_with_options(&text, &options)));
    let Ok(Ok(html)) = html else {
        return txt::open(data, stem);
    };
    let html = html.replace("<input type=\"checkbox\" disabled=\"\" checked=\"\" />", "\u{2611}").replace("<input type=\"checkbox\" disabled=\"\" />", "\u{2610}");
    let mut book = book_of(&html, stem, folder);
    // The first heading is what the text is called.
    if let Some(first) = book.outline.first().filter(|entry| entry.depth == 0) {
        book.title = first.title.clone();
    }
    Ok(book)
}
