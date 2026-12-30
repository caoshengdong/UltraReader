//! Catalogs of books on the web: OPDS 1, which is Atom with links to the files of the books.

use crate::markup::{Doc, El, collapse};

/// A page of a catalog. Addresses are as they are written: they may be relative to the page's own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Catalog {
    pub title: String,
    /// The page that goes on where this one ends, or an empty text.
    pub next: String,
    /// Where to search, with `{searchTerms}` in it, or an empty text.
    pub search: String,
    /// A description that says where to search, for a catalog that does not say it itself.
    pub search_description: String,
    pub entries: Vec<Entry>,
}

/// A book, or a further page of the catalog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub title: String,
    pub author: String,
    /// What is said about it, in plain text.
    pub summary: String,
    /// The page this leads to, or an empty text.
    pub page: String,
    /// A small picture of the cover, or an empty text.
    pub cover: String,
    /// The files of the book: type and address, the ones that cost nothing only.
    pub files: Vec<(String, String)>,
}

const MOST_ENTRIES: usize = 1000;

fn is_catalog(kind: &str) -> bool {
    kind.starts_with("application/atom+xml")
}

fn text_of(parent: &El, name: &str) -> String {
    parent.child(name).map(|it| collapse(&it.text()).trim().to_string()).unwrap_or_default()
}

/// A text as it is meant to be read: some catalogs write it as HTML inside of the text.
fn plain(parent: &El, name: &str) -> String {
    let Some(element) = parent.child(name) else { return String::new() };
    let text = element.text();
    let text = if element.attr("type") == Some("html") && text.contains('<') { Doc::parse(&format!("<x>{text}</x>")).root().text() } else { text };
    collapse(&text).trim().to_string()
}

/// None for what is no catalog.
pub fn read_catalog(text: &str) -> Option<Catalog> {
    let doc = Doc::parse(text);
    let feed = if doc.root().name() == "feed" { doc.root() } else { doc.root().find("feed")? };
    let mut catalog = Catalog { title: text_of(&feed, "title"), ..Catalog::default() };
    for link in feed.children_named("link") {
        let (rel, kind, address) = (link.attr("rel").unwrap_or(""), link.attr("type").unwrap_or(""), link.attr("href").unwrap_or(""));
        match rel {
            "next" => catalog.next = address.to_string(),
            "search" if address.contains("{searchTerms}") => catalog.search = address.to_string(),
            "search" if kind.starts_with("application/opensearchdescription") => catalog.search_description = address.to_string(),
            _ => {}
        }
    }
    for item in feed.children_named("entry").take(MOST_ENTRIES) {
        let authors: Vec<String> = item.children_named("author").map(|author| text_of(&author, "name")).filter(|name| !name.is_empty()).collect();
        let mut entry = Entry { title: text_of(&item, "title"), author: authors.join(", "), summary: plain(&item, "summary"), ..Entry::default() };
        if entry.summary.is_empty() {
            entry.summary = plain(&item, "content");
        }
        for link in item.children_named("link") {
            let (rel, kind) = (link.attr("rel").unwrap_or(""), link.attr("type").unwrap_or(""));
            let Some(address) = link.attr("href").filter(|address| !address.is_empty()) else { continue };
            match rel {
                "http://opds-spec.org/acquisition" | "http://opds-spec.org/acquisition/open-access" => {
                    entry.files.push((kind.to_string(), address.to_string()));
                }
                "http://opds-spec.org/image/thumbnail" => entry.cover = address.to_string(),
                "http://opds-spec.org/image" if entry.cover.is_empty() => entry.cover = address.to_string(),
                // Other entries about the same thing are left out: the page of the entry itself is wanted.
                _ if is_catalog(kind) && entry.page.is_empty() && !matches!(rel, "related" | "self") => entry.page = address.to_string(),
                _ => {}
            }
        }
        if !entry.title.is_empty() && (!entry.page.is_empty() || !entry.files.is_empty()) {
            catalog.entries.push(entry);
        }
    }
    Some(catalog)
}

/// Where a description of a search (OpenSearch) says that a catalog is searched, with `{searchTerms}` in it.
pub fn search_address(description: &str) -> Option<String> {
    let doc = Doc::parse(description);
    let all = doc.root().find_all("url");
    all.iter().find(|url| url.attr("type").is_some_and(is_catalog))
        .and_then(|url| url.attr("template")).filter(|template| template.contains("{searchTerms}")).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_catalog_is_read() {
        let catalog = read_catalog(r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom"><title>Books:  all</title>
<link rel="search" type="application/opensearchdescription+xml" href="/osd.xml"/>
<link rel="next" type="application/atom+xml;profile=opds-catalog" href="?start=26&amp;q=a"/>
<entry><title>Popular</title><content type="text">Our most
 popular books.</content><link type="application/atom+xml;profile=opds-catalog" rel="subsection" href="/popular"/></entry>
<entry><title>Alice &amp; 爱丽丝</title><author><name>Carroll, Lewis</name></author><author><name>Someone</name></author>
<summary type="html">&lt;p&gt;A &lt;b&gt;white&lt;/b&gt; rabbit&lt;/p&gt;</summary>
<link type="application/epub+zip" rel="http://opds-spec.org/acquisition" href="11.epub"/>
<link type="application/pdf" rel="http://opds-spec.org/acquisition/buy" href="11.pdf"/>
<link type="image/jpeg" rel="http://opds-spec.org/image" href="big.jpg"/><link type="image/jpeg" rel="http://opds-spec.org/image/thumbnail" href="small.jpg"/>
<link type="application/atom+xml" rel="related" href="/author/7"/></entry>
<entry><title>Nothing to have</title></entry></feed>"#).unwrap();
        assert_eq!((catalog.title.as_str(), catalog.next.as_str(), catalog.search_description.as_str()), ("Books: all", "?start=26&q=a", "/osd.xml"));
        assert_eq!(catalog.entries.len(), 2);
        assert_eq!(catalog.entries[0], Entry { title: "Popular".into(), summary: "Our most popular books.".into(), page: "/popular".into(), ..Entry::default() });
        let alice = &catalog.entries[1];
        assert_eq!((alice.title.as_str(), alice.author.as_str(), alice.summary.as_str()), ("Alice & 爱丽丝", "Carroll, Lewis, Someone", "A white rabbit"));
        assert_eq!((alice.files.as_slice(), alice.cover.as_str(), alice.page.as_str()), ([("application/epub+zip".to_string(), "11.epub".to_string())].as_slice(), "small.jpg", ""));
    }

    #[test]
    fn what_is_no_catalog_is_none() {
        for text in ["", "{}", "<html><body>404</body></html>", "<feed", "<rss><channel/></rss>"] {
            assert!(read_catalog(text).is_none_or(|catalog| catalog.entries.is_empty()), "{text}");
        }
    }

    #[test]
    fn a_description_says_where_to_search() {
        let description = r#"<OpenSearchDescription xmlns="http://a9.com/-/spec/opensearch/1.1/"><Url type="text/html" template="https://a/h?q={searchTerms}"/>
<Url type="application/atom+xml;profile=opds-catalog" template="https://a/o?q={searchTerms}"/></OpenSearchDescription>"#;
        assert_eq!(search_address(description).as_deref(), Some("https://a/o?q={searchTerms}"));
        assert_eq!(search_address("<html/>"), None);
    }
}
