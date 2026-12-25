//! Tags and text out of XML and HTML, however carelessly they were written, and a small tree
//! for the files that are read as data (OPF, NCX, FB2).

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;

pub(crate) struct Tag<'a> {
    /// In lower case, with its prefix (`dc:title`).
    pub name: Cow<'a, str>,
    /// Names in lower case; values with their entities resolved.
    pub attrs: Vec<(Cow<'a, str>, Cow<'a, str>)>,
    /// Written as `<a/>`.
    pub empty: bool,
}

impl Tag<'_> {
    /// The value of the attribute of exactly this name.
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_ref())
    }

    /// The value of the attribute of this name, whatever its prefix (`xlink:href`, `l:href`).
    pub fn attr_local(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(key, _)| local_name(key) == name).map(|(_, value)| value.as_ref())
    }
}

pub(crate) enum Kind<'a> {
    Open(Tag<'a>),
    Close(Cow<'a, str>),
    /// With its entities as written.
    Text(&'a str),
    /// Text taken literally: a CDATA section, the inside of a script or a style sheet.
    Raw(&'a str),
}

pub(crate) struct Token<'a> {
    pub start: usize,
    pub end: usize,
    pub kind: Kind<'a>,
}

pub(crate) fn local_name(name: &str) -> &str {
    name.rfind(':').map_or(name, |colon| &name[colon + 1..])
}

fn lower(text: &str) -> Cow<'_, str> {
    if text.bytes().any(|byte| byte.is_ascii_uppercase()) { Cow::Owned(text.to_ascii_lowercase()) } else { Cow::Borrowed(text) }
}

pub(crate) fn find(bytes: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    if from >= bytes.len() {
        return None;
    }
    let first = needle[0];
    let mut at = from;
    while let Some(step) = bytes[at..].iter().position(|byte| *byte == first) {
        at += step;
        if bytes[at..].starts_with(needle) {
            return Some(at);
        }
        at += 1;
        if at >= bytes.len() {
            break;
        }
    }
    None
}

fn find_ignoring_case(bytes: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    let mut at = from;
    while let Some(step) = bytes.get(at..)?.iter().position(|byte| *byte == b'<') {
        at += step;
        if bytes.len() - at >= needle.len() && bytes[at..at + needle.len()].eq_ignore_ascii_case(needle) {
            return Some(at);
        }
        at += 1;
    }
    None
}

/// The tags and the text of a document. `html` reads the inside of `script` and `style` as
/// literal text, as browsers do.
pub(crate) fn tokens(source: &str, html: bool) -> Vec<Token<'_>> {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut out = Vec::new();
    let mut at = 0usize;
    while at < len {
        if bytes[at] != b'<' {
            let end = bytes[at..].iter().position(|byte| *byte == b'<').map_or(len, |step| at + step);
            out.push(Token { start: at, end, kind: Kind::Text(&source[at..end]) });
            at = end;
            continue;
        }
        let rest = &bytes[at..];
        if rest.starts_with(b"<!--") {
            at = find(bytes, at + 4, b"-->").map_or(len, |end| end + 3);
            continue;
        }
        if rest.starts_with(b"<![CDATA[") {
            let end = find(bytes, at + 9, b"]]>");
            let stop = end.unwrap_or(len);
            out.push(Token { start: at, end: end.map_or(len, |end| end + 3), kind: Kind::Raw(&source[at + 9..stop]) });
            at = end.map_or(len, |end| end + 3);
            continue;
        }
        let next = rest.get(1).copied().unwrap_or(b' ');
        if next == b'!' || next == b'?' {
            at = find(bytes, at + 2, b">").map_or(len, |end| end + 1);
            continue;
        }
        if next == b'/' {
            let Some(end) = find(bytes, at + 2, b">") else {
                break;
            };
            let name = source[at + 2..end].trim();
            let name = name.split(|c: char| c.is_ascii_whitespace()).next().unwrap_or("");
            if !name.is_empty() {
                out.push(Token { start: at, end: end + 1, kind: Kind::Close(lower(name)) });
            }
            at = end + 1;
            continue;
        }
        if !(next.is_ascii_alphabetic() || next == b'_' || next == b':' || next >= 0x80) {
            // A lone `<` is text.
            let end = bytes[at + 1..].iter().position(|byte| *byte == b'<').map_or(len, |step| at + 1 + step);
            out.push(Token { start: at, end, kind: Kind::Text(&source[at..end]) });
            at = end;
            continue;
        }
        let Some((tag, end)) = read_tag(source, at) else {
            break;
        };
        let raw = html && !tag.empty && (tag.name == "script" || tag.name == "style");
        let closing: &[u8] = if tag.name == "script" { b"</script" } else { b"</style" };
        out.push(Token { start: at, end, kind: Kind::Open(tag) });
        at = end;
        if raw {
            let stop = find_ignoring_case(bytes, at, closing).unwrap_or(len);
            if stop > at {
                out.push(Token { start: at, end: stop, kind: Kind::Raw(&source[at..stop]) });
            }
            at = stop;
        }
    }
    out
}

/// The tag that starts at `start` and where it ends, or `None` where the text ends within it.
fn read_tag(source: &str, start: usize) -> Option<(Tag<'_>, usize)> {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut at = start + 1;
    let name_start = at;
    while at < len && !bytes[at].is_ascii_whitespace() && bytes[at] != b'>' && !(bytes[at] == b'/' && bytes.get(at + 1) == Some(&b'>')) {
        at += 1;
    }
    let name = lower(&source[name_start..at]);
    let mut attrs = Vec::new();
    let mut empty = false;
    loop {
        while at < len && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        if at >= len {
            return None;
        }
        if bytes[at] == b'>' {
            at += 1;
            break;
        }
        if bytes[at] == b'/' {
            if bytes.get(at + 1) == Some(&b'>') {
                empty = true;
                at += 2;
                break;
            }
            at += 1;
            continue;
        }
        let key_start = at;
        while at < len && !bytes[at].is_ascii_whitespace() && bytes[at] != b'=' && bytes[at] != b'>' && !(bytes[at] == b'/' && bytes.get(at + 1) == Some(&b'>')) {
            at += 1;
        }
        let key = &source[key_start..at];
        while at < len && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        let mut value: &str = "";
        if at < len && bytes[at] == b'=' {
            at += 1;
            while at < len && bytes[at].is_ascii_whitespace() {
                at += 1;
            }
            if at >= len {
                return None;
            }
            let quote = bytes[at];
            if quote == b'"' || quote == b'\'' {
                let value_start = at + 1;
                // A quote that is never closed ends with its tag.
                let close = bytes[value_start..].iter().position(|byte| *byte == quote).map(|step| value_start + step);
                match close {
                    Some(close) => {
                        value = &source[value_start..close];
                        at = close + 1;
                    }
                    None => {
                        let close = find(bytes, value_start, b">")?;
                        value = &source[value_start..close];
                        at = close;
                    }
                }
            } else {
                let value_start = at;
                while at < len && !bytes[at].is_ascii_whitespace() && bytes[at] != b'>' {
                    at += 1;
                }
                let mut value_end = at;
                // `<img src=a/>` closes itself; `<a href=http://x/>` does not.
                let closes = matches!(name.as_ref(), "img" | "br" | "hr" | "image" | "meta" | "link" | "input" | "reference" | "mbp:pagebreak" | "col" | "area" | "base" | "embed" | "param");
                if closes && value_end > value_start && bytes[value_end - 1] == b'/' && at < len && bytes[at] == b'>' {
                    value_end -= 1;
                    empty = true;
                }
                value = &source[value_start..value_end];
            }
        }
        if !key.is_empty() && attrs.len() < 256 {
            attrs.push((lower(key), unescape(value)));
        } else if key.is_empty() && at < len && bytes[at] == b'=' {
            at += 1;
        }
    }
    Some((Tag { name, attrs, empty }, at))
}

/// Text with its entities (`&amp;`, `&#233;`, `&#xE9;`) resolved.
pub(crate) fn unescape(text: &str) -> Cow<'_, str> {
    let Some(first) = text.find('&') else {
        return Cow::Borrowed(text);
    };
    let mut out = String::with_capacity(text.len());
    out.push_str(&text[..first]);
    let mut rest = &text[first..];
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.bytes().take(34).position(|byte| byte == b';');
        let resolved = end.and_then(|end| entity(&rest[1..end]).map(|c| (c, end)));
        match resolved {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

fn entity(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse::<u32>().ok()?,
        };
        // What windows-1252 has where Unicode has controls, as browsers read them.
        const HIGH: [char; 32] = [
            '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}', '\u{90}', '‘', '’', '“', '”', '•', '–',
            '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
        ];
        return Some(match code {
            0 => '\u{FFFD}',
            0x80..=0x9F => HIGH[(code - 0x80) as usize],
            _ => char::from_u32(code).unwrap_or('\u{FFFD}'),
        });
    }
    static NAMES: OnceLock<HashMap<&'static str, u32>> = OnceLock::new();
    let names = NAMES.get_or_init(|| {
        let mut names = HashMap::new();
        for (index, name) in LATIN1.split(' ').enumerate() {
            names.insert(name, 160 + index as u32);
        }
        for pair in OTHERS.split(' ') {
            if let Some((name, code)) = pair.split_once('=') {
                names.insert(name, code.parse().unwrap_or(0xFFFD));
            }
        }
        names
    });
    names.get(name).and_then(|code| char::from_u32(*code))
}

/// The names of U+00A0 to U+00FF, in order.
const LATIN1: &str = "nbsp iexcl cent pound curren yen brvbar sect uml copy ordf laquo not shy reg macr deg plusmn sup2 sup3 acute micro para middot cedil sup1 ordm raquo frac14 frac12 frac34 iquest Agrave Aacute Acirc Atilde Auml Aring AElig Ccedil Egrave Eacute Ecirc Euml Igrave Iacute Icirc Iuml ETH Ntilde Ograve Oacute Ocirc Otilde Ouml times Oslash Ugrave Uacute Ucirc Uuml Yacute THORN szlig agrave aacute acirc atilde auml aring aelig ccedil egrave eacute ecirc euml igrave iacute icirc iuml eth ntilde ograve oacute ocirc otilde ouml divide oslash ugrave uacute ucirc uuml yacute thorn yuml";

const OTHERS: &str = "quot=34 amp=38 apos=39 lt=60 gt=62 OElig=338 oelig=339 Scaron=352 scaron=353 Yuml=376 fnof=402 circ=710 tilde=732 \
Alpha=913 Beta=914 Gamma=915 Delta=916 Epsilon=917 Zeta=918 Eta=919 Theta=920 Iota=921 Kappa=922 Lambda=923 Mu=924 Nu=925 Xi=926 Omicron=927 Pi=928 Rho=929 Sigma=931 Tau=932 Upsilon=933 Phi=934 Chi=935 Psi=936 Omega=937 \
alpha=945 beta=946 gamma=947 delta=948 epsilon=949 zeta=950 eta=951 theta=952 iota=953 kappa=954 lambda=955 mu=956 nu=957 xi=958 omicron=959 pi=960 rho=961 sigmaf=962 sigma=963 tau=964 upsilon=965 phi=966 chi=967 psi=968 omega=969 thetasym=977 upsih=978 piv=982 \
ensp=8194 emsp=8195 thinsp=8201 zwnj=8204 zwj=8205 lrm=8206 rlm=8207 ndash=8211 mdash=8212 lsquo=8216 rsquo=8217 sbquo=8218 ldquo=8220 rdquo=8221 bdquo=8222 dagger=8224 Dagger=8225 bull=8226 hellip=8230 permil=8240 prime=8242 Prime=8243 lsaquo=8249 rsaquo=8250 oline=8254 frasl=8260 euro=8364 image=8465 weierp=8472 real=8476 trade=8482 alefsym=8501 \
larr=8592 uarr=8593 rarr=8594 darr=8595 harr=8596 crarr=8629 lArr=8656 uArr=8657 rArr=8658 dArr=8659 hArr=8660 forall=8704 part=8706 exist=8707 empty=8709 nabla=8711 isin=8712 notin=8713 ni=8715 prod=8719 sum=8721 minus=8722 lowast=8727 radic=8730 prop=8733 infin=8734 ang=8736 and=8743 or=8744 cap=8745 cup=8746 int=8747 there4=8756 sim=8764 cong=8773 asymp=8776 ne=8800 equiv=8801 le=8804 ge=8805 sub=8834 sup=8835 nsub=8836 sube=8838 supe=8839 oplus=8853 otimes=8855 perp=8869 sdot=8901 lceil=8968 rceil=8969 lfloor=8970 rfloor=8971 lang=9001 rang=9002 loz=9674 spades=9824 clubs=9827 hearts=9829 diams=9830";

/// White space as HTML collapses it.
pub(crate) fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0C')
}

/// Text with every run of white space made one space, and none at its ends.
pub(crate) fn collapse(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split(is_space).filter(|word| !word.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// How deep the tree and the readers of HTML follow nested elements; deeper ones are read as if
/// they stood at this depth.
pub(crate) const MAX_DEPTH: usize = 200;

pub(crate) enum Child<'a> {
    Node(usize),
    Text(&'a str),
    Raw(&'a str),
}

pub(crate) struct Node<'a> {
    pub tag: Tag<'a>,
    pub children: Vec<Child<'a>>,
}

/// A document as a tree. Node 0 stands above everything in it.
pub(crate) struct Doc<'a> {
    nodes: Vec<Node<'a>>,
}

#[derive(Clone, Copy)]
pub(crate) struct El<'d, 'a> {
    doc: &'d Doc<'a>,
    index: usize,
}

impl<'a> Doc<'a> {
    pub fn parse(source: &'a str) -> Self {
        let mut nodes = vec![Node { tag: Tag { name: Cow::Borrowed(""), attrs: Vec::new(), empty: false }, children: Vec::new() }];
        let mut stack = vec![0usize];
        for token in tokens(source, false) {
            let top = *stack.last().unwrap_or(&0);
            match token.kind {
                Kind::Text(text) => nodes[top].children.push(Child::Text(text)),
                Kind::Raw(text) => nodes[top].children.push(Child::Raw(text)),
                Kind::Open(tag) => {
                    let empty = tag.empty;
                    let index = nodes.len();
                    nodes.push(Node { tag, children: Vec::new() });
                    nodes[top].children.push(Child::Node(index));
                    if !empty && stack.len() < MAX_DEPTH {
                        stack.push(index);
                    }
                }
                Kind::Close(name) => {
                    if let Some(depth) = stack.iter().rposition(|index| *index != 0 && nodes[*index].tag.name == name) {
                        stack.truncate(depth);
                    }
                }
            }
        }
        Self { nodes }
    }

    pub fn root(&self) -> El<'_, 'a> {
        El { doc: self, index: 0 }
    }
}

impl<'d, 'a> El<'d, 'a> {
    fn node(&self) -> &'d Node<'a> {
        &self.doc.nodes[self.index]
    }

    /// Without its prefix.
    pub fn name(&self) -> &'d str {
        local_name(&self.node().tag.name)
    }

    pub fn attr(&self, name: &str) -> Option<&'d str> {
        self.node().tag.attr(name)
    }

    pub fn attr_local(&self, name: &str) -> Option<&'d str> {
        self.node().tag.attr_local(name)
    }

    pub fn parts(&self) -> impl Iterator<Item = Part<'d, 'a>> + use<'d, 'a> {
        let doc = self.doc;
        self.node().children.iter().map(move |child| match child {
            Child::Node(index) => Part::El(El { doc, index: *index }),
            Child::Text(text) => Part::Text(unescape(text)),
            Child::Raw(text) => Part::Text(Cow::Borrowed(text)),
        })
    }

    pub fn children(&self) -> impl Iterator<Item = El<'d, 'a>> + use<'d, 'a> {
        let doc = self.doc;
        self.node().children.iter().filter_map(move |child| match child {
            Child::Node(index) => Some(El { doc, index: *index }),
            _ => None,
        })
    }

    pub fn children_named(&self, name: &'static str) -> impl Iterator<Item = El<'d, 'a>> + use<'d, 'a> {
        self.children().filter(move |child| child.name() == name)
    }

    pub fn child(&self, name: &str) -> Option<El<'d, 'a>> {
        self.children().find(|child| child.name() == name)
    }

    /// The first element of this name below this one, in the order of the document.
    pub fn find(&self, name: &str) -> Option<El<'d, 'a>> {
        let mut pending: Vec<El<'d, 'a>> = self.children().collect();
        pending.reverse();
        while let Some(el) = pending.pop() {
            if el.name() == name {
                return Some(el);
            }
            let from = pending.len();
            pending.extend(el.children());
            pending[from..].reverse();
        }
        None
    }

    /// Every element of this name below this one, in the order of the document.
    pub fn find_all(&self, name: &str) -> Vec<El<'d, 'a>> {
        let mut found = Vec::new();
        let mut pending: Vec<El<'d, 'a>> = self.children().collect();
        pending.reverse();
        while let Some(el) = pending.pop() {
            if el.name() == name {
                found.push(el);
            }
            let from = pending.len();
            pending.extend(el.children());
            pending[from..].reverse();
        }
        found
    }

    /// All the text below this element, its white space collapsed.
    pub fn text(&self) -> String {
        let mut out = String::new();
        let mut pending = vec![(self.index, 0usize)];
        while let Some((index, at)) = pending.pop() {
            let children = &self.doc.nodes[index].children;
            if at >= children.len() {
                continue;
            }
            pending.push((index, at + 1));
            match &children[at] {
                Child::Node(child) => pending.push((*child, 0)),
                Child::Text(text) => out.push_str(&unescape(text)),
                Child::Raw(text) => out.push_str(text),
            }
        }
        collapse(&out)
    }
}

pub(crate) enum Part<'d, 'a> {
    El(El<'d, 'a>),
    Text(Cow<'a, str>),
}
