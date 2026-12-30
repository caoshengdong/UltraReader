//! As much of CSS as tells how a publisher meant the text to read: bold, italic, centred,
//! hidden, a new page. Selectors are tags, classes and ids, alone or one within another; the
//! rest is skipped.

use std::collections::HashMap;

use crate::model::{Align, Script};

/// What a rule or a `style` attribute says. `None` leaves a property as it was.
#[derive(Clone, Default, Debug, PartialEq)]
pub(crate) struct Props {
    pub hidden: Option<bool>,
    pub align: Option<Align>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    pub script: Option<Script>,
    pub mono: Option<bool>,
    pub pre: Option<bool>,
    pub break_before: Option<bool>,
    pub break_after: Option<bool>,
    pub no_marker: Option<bool>,
    /// `align` names a side of the page, not the start or the end of the line.
    pub by_side: Option<bool>,
}

impl Props {
    pub fn merge(&mut self, other: &Props) {
        macro_rules! take {
            ($($field:ident),*) => { $( if other.$field.is_some() { self.$field = other.$field; } )* };
        }
        take!(hidden, align, bold, italic, underline, strike, script, mono, pre, break_before, break_after, no_marker, by_side);
    }

    /// The declarations between the braces of a rule, or of a `style` attribute.
    pub fn parse(text: &str) -> Props {
        let mut props = Props::default();
        for declaration in text.split(';') {
            let Some((name, value)) = declaration.split_once(':') else {
                continue;
            };
            let name = name.trim().to_ascii_lowercase();
            let value = value.to_ascii_lowercase();
            let value = value.split('!').next().unwrap_or("").trim();
            let has = |word: &str| value.split(|c: char| c.is_ascii_whitespace() || c == ',').any(|part| part == word);
            match name.as_str() {
                "display" => props.hidden = Some(value == "none"),
                "visibility" => props.hidden = Some(value == "hidden" || value == "collapse"),
                "text-align" => {
                    props.align = match value {
                        "left" | "start" | "-webkit-left" | "-moz-left" => Some(Align::Start),
                        "right" | "end" | "-webkit-right" | "-moz-right" => Some(Align::End),
                        "center" | "-webkit-center" | "-moz-center" => Some(Align::Center),
                        "justify" => Some(Align::Auto),
                        _ => props.align,
                    };
                    if props.align.is_some() {
                        props.by_side = Some(value.ends_with("left") || value.ends_with("right"));
                    }
                }
                "font-weight" => {
                    props.bold = match value {
                        "bold" | "bolder" => Some(true),
                        "normal" | "lighter" => Some(false),
                        number => number.parse::<f32>().ok().map(|weight| weight >= 600.0).or(props.bold),
                    }
                }
                "font-style" => {
                    props.italic = match value {
                        "normal" => Some(false),
                        other if other.starts_with("italic") || other.starts_with("oblique") => Some(true),
                        _ => props.italic,
                    }
                }
                "text-decoration" | "text-decoration-line" => {
                    if has("none") {
                        props.underline = Some(false);
                        props.strike = Some(false);
                    }
                    if has("underline") {
                        props.underline = Some(true);
                    }
                    if has("line-through") {
                        props.strike = Some(true);
                    }
                }
                "vertical-align" => {
                    props.script = match value {
                        "super" => Some(Script::Superscript),
                        "sub" => Some(Script::Subscript),
                        "baseline" => Some(Script::Normal),
                        _ => props.script,
                    }
                }
                "font-family" => {
                    if ["monospace", "courier", "consolas", "menlo", "monaco", "mono", "typewriter", "inconsolata"].iter().any(|face| value.contains(face)) {
                        props.mono = Some(true);
                    }
                }
                "font" => {
                    if has("italic") || has("oblique") {
                        props.italic = Some(true);
                    }
                    if has("bold") {
                        props.bold = Some(true);
                    }
                    if has("monospace") {
                        props.mono = Some(true);
                    }
                }
                "white-space" => {
                    props.pre = match value {
                        "pre" | "pre-wrap" | "break-spaces" => Some(true),
                        "normal" | "nowrap" | "pre-line" => Some(false),
                        _ => props.pre,
                    }
                }
                "page-break-before" | "break-before" => props.break_before = Some(matches!(value, "always" | "page" | "left" | "right" | "recto" | "verso")),
                "page-break-after" | "break-after" => props.break_after = Some(matches!(value, "always" | "page" | "left" | "right" | "recto" | "verso")),
                "list-style" | "list-style-type" => props.no_marker = Some(has("none")),
                _ => {}
            }
        }
        props
    }
}

#[derive(Debug, Default)]
struct Compound {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
}

#[derive(Debug)]
struct Rule {
    /// From the element itself outwards; `true` where the next one must be the parent.
    chain: Vec<(Compound, bool)>,
    weight: u32,
    props: Props,
}

/// What a selector is asked about an element: its tag, its `id`, its `class` attribute.
pub(crate) struct Element<'a> {
    pub tag: &'a str,
    pub id: &'a str,
    pub class: &'a str,
}

#[derive(Default)]
pub(crate) struct Sheet {
    rules: Vec<Rule>,
    by_tag: HashMap<String, Vec<u32>>,
    by_class: HashMap<String, Vec<u32>>,
    by_id: HashMap<String, Vec<u32>>,
    any: Vec<u32>,
}

const MAX_RULES: usize = 100_000;

impl Sheet {
    /// `import` reads the style sheet an `@import` names.
    pub fn parse(css: &str, import: &mut dyn FnMut(&str) -> Option<String>) -> Sheet {
        let mut sheet = Sheet::default();
        sheet.add(css, import, 0);
        for (index, rule) in sheet.rules.iter().enumerate() {
            let key = &rule.chain[0].0;
            let list = if let Some(id) = &key.id {
                sheet.by_id.entry(id.clone()).or_default()
            } else if let Some(class) = key.classes.first() {
                sheet.by_class.entry(class.clone()).or_default()
            } else if let Some(tag) = &key.tag {
                sheet.by_tag.entry(tag.clone()).or_default()
            } else {
                &mut sheet.any
            };
            list.push(index as u32);
        }
        sheet
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    fn add(&mut self, css: &str, import: &mut dyn FnMut(&str) -> Option<String>, depth: u8) {
        let css = strip_comments(css);
        let bytes = css.as_bytes();
        let mut at = 0usize;
        while at < bytes.len() && self.rules.len() < MAX_RULES {
            while at < bytes.len() && (bytes[at].is_ascii_whitespace() || bytes[at] == b';' || bytes[at] == b'}') {
                at += 1;
            }
            if at >= bytes.len() {
                break;
            }
            let stop = bytes[at..].iter().position(|byte| *byte == b'{' || *byte == b';').map_or(bytes.len(), |step| at + step);
            let prelude = css[at..stop].trim();
            if stop >= bytes.len() || bytes[stop] == b';' {
                // A statement without a block: `@import`, `@charset`, `@namespace`.
                if let Some(target) = prelude.strip_prefix("@import")
                    && depth < 4
                    && let Some(text) = import(import_target(target))
                {
                    self.add(&text, import, depth + 1);
                }
                at = stop + 1;
                continue;
            }
            let close = block_end(bytes, stop);
            let body = &css[stop + 1..close.min(bytes.len())];
            at = close + 1;
            if let Some(query) = prelude.strip_prefix('@') {
                let query = query.to_ascii_lowercase();
                let printed_only = query.contains("print") && !query.contains("screen") && !query.contains("all");
                if query.starts_with("media") && !printed_only && !query.contains("amzn-mobi") && depth < 4 {
                    self.add(body, &mut |_| None, depth + 1);
                }
                continue;
            }
            let props = Props::parse(body);
            if props == Props::default() {
                continue;
            }
            for selector in prelude.split(',') {
                if let Some((chain, weight)) = parse_selector(selector) {
                    self.rules.push(Rule { chain, weight, props: props.clone() });
                }
            }
        }
    }

    /// Adds what this sheet says about the last element of `path` (the elements from the root
    /// down to it), each with the weight of its rule and its place in the sheet.
    fn matching<'s>(&'s self, path: &[Element<'_>], found: &mut Vec<(u32, u32, &'s Props)>) {
        let Some(element) = path.last() else {
            return;
        };
        let mut check = |list: Option<&Vec<u32>>| {
            for index in list.into_iter().flatten() {
                let rule = &self.rules[*index as usize];
                if rule_matches(rule, path) {
                    found.push((rule.weight, *index, &rule.props));
                }
            }
        };
        check(self.by_tag.get(element.tag));
        if !element.id.is_empty() {
            check(self.by_id.get(element.id));
        }
        for class in element.class.split_ascii_whitespace() {
            check(self.by_class.get(class));
        }
        check(Some(&self.any));
    }
}

/// What the sheets, in their order, say about the last element of `path`.
pub(crate) fn cascade(sheets: &[std::rc::Rc<Sheet>], path: &[Element<'_>], props: &mut Props) {
    let mut found: Vec<(u32, u32, u32, &Props)> = Vec::new();
    let mut one = Vec::new();
    for (order, sheet) in sheets.iter().enumerate() {
        one.clear();
        sheet.matching(path, &mut one);
        found.extend(one.iter().map(|(weight, index, props)| (*weight, order as u32, *index, *props)));
    }
    found.sort_by_key(|(weight, order, index, _)| (*weight, *order, *index));
    for (_, _, _, rule) in found {
        props.merge(rule);
    }
}

fn compound_matches(compound: &Compound, element: &Element<'_>) -> bool {
    compound.tag.as_deref().is_none_or(|tag| tag == element.tag)
        && compound.id.as_deref().is_none_or(|id| id == element.id)
        && compound.classes.iter().all(|class| element.class.split_ascii_whitespace().any(|have| have == class))
}

fn rule_matches(rule: &Rule, path: &[Element<'_>]) -> bool {
    let mut at = path.len() - 1;
    if !compound_matches(&rule.chain[0].0, &path[at]) {
        return false;
    }
    let mut parent_only = rule.chain[0].1;
    for (compound, next_parent_only) in &rule.chain[1..] {
        loop {
            if at == 0 {
                return false;
            }
            at -= 1;
            if compound_matches(compound, &path[at]) {
                break;
            }
            if parent_only {
                return false;
            }
        }
        parent_only = *next_parent_only;
    }
    true
}

fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        out.push(' ');
        rest = rest[start + 2..].find("*/").map_or("", |end| &rest[start + 2 + end + 2..]);
    }
    out.push_str(rest);
    // What XHTML wraps a style sheet in.
    for wrapper in ["<![CDATA[", "]]>", "<!--", "-->"] {
        if out.contains(wrapper) {
            out = out.replace(wrapper, " ");
        }
    }
    out
}

/// The index of the brace that closes the block opened at `open`.
fn block_end(bytes: &[u8], open: usize) -> usize {
    let mut depth = 0usize;
    let mut at = open;
    let mut quote = 0u8;
    while at < bytes.len() {
        let byte = bytes[at];
        if quote != 0 {
            if byte == b'\\' {
                at += 1;
            } else if byte == quote {
                quote = 0;
            }
        } else if byte == b'"' || byte == b'\'' {
            quote = byte;
        } else if byte == b'{' {
            depth += 1;
        } else if byte == b'}' {
            depth -= 1;
            if depth == 0 {
                return at;
            }
        }
        at += 1;
    }
    bytes.len()
}

fn import_target(text: &str) -> &str {
    let text = text.trim();
    let text = text.strip_prefix("url(").map_or(text, |inner| inner.split(')').next().unwrap_or(""));
    let text = text.trim();
    let quote = text.chars().next().filter(|c| *c == '"' || *c == '\'');
    match quote {
        Some(quote) => text[1..].split(quote).next().unwrap_or(""),
        None => text.split_ascii_whitespace().next().unwrap_or(""),
    }
}

fn parse_selector(text: &str) -> Option<(Vec<(Compound, bool)>, u32)> {
    let text = text.trim();
    if text.is_empty() || text.contains([':', '[', '+', '~', '\\', '(', '|', '@', '%']) {
        return None;
    }
    // From the left: each compound, and whether it must be the parent of the next.
    let mut compounds: Vec<(Compound, bool)> = Vec::new();
    let mut weight = 0u32;
    for piece in text.replace('>', " > ").split_ascii_whitespace() {
        if piece == ">" {
            compounds.last_mut()?.1 = true;
            continue;
        }
        let mut compound = Compound::default();
        let mut rest = piece;
        let name_end = rest.find(['.', '#']).unwrap_or(rest.len());
        let tag = &rest[..name_end];
        rest = &rest[name_end..];
        if !tag.is_empty() && tag != "*" {
            if !tag.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
                return None;
            }
            compound.tag = Some(tag.to_ascii_lowercase());
            weight = weight.saturating_add(1);
        }
        while !rest.is_empty() {
            let mark = rest.as_bytes()[0];
            let body = &rest[1..];
            let end = body.find(['.', '#']).unwrap_or(body.len());
            let name = &body[..end];
            if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
                return None;
            }
            if mark == b'#' {
                compound.id = Some(name.to_string());
                weight = weight.saturating_add(1 << 16);
            } else {
                compound.classes.push(name.to_string());
                weight = weight.saturating_add(1 << 8);
            }
            rest = &body[end..];
        }
        compounds.push((compound, false));
    }
    if compounds.is_empty() || compounds.len() > 8 || compounds.last()?.1 {
        return None;
    }
    // Outwards from the element: the flag of each says whether the next one is its parent.
    let mut chain = Vec::with_capacity(compounds.len());
    let flags: Vec<bool> = compounds.iter().map(|(_, parent)| *parent).collect();
    for (index, (compound, _)) in compounds.into_iter().enumerate().rev() {
        let parent_only = index > 0 && flags[index - 1];
        chain.push((compound, parent_only));
    }
    Some((chain, weight))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    fn props_for(css: &str, path: &[(&str, &str, &str)]) -> Props {
        let sheet = Rc::new(Sheet::parse(css, &mut |_| None));
        let path: Vec<Element> = path.iter().map(|(tag, id, class)| Element { tag, id, class }).collect();
        let mut props = Props::default();
        cascade(&[sheet], &path, &mut props);
        props
    }

    #[test]
    fn simple_selectors_and_weights() {
        let css = "/* c */ p { font-weight: bold } .quiet, h2.quiet { font-weight: normal; text-align: center }\n#one { font-style: italic !important } @media print { p { display: none } } @font-face { font-family: x }";
        let plain = props_for(css, &[("body", "", ""), ("p", "", "")]);
        assert_eq!(plain.bold, Some(true));
        assert_eq!(plain.hidden, None);
        let quiet = props_for(css, &[("p", "one", "loud quiet")]);
        assert_eq!(quiet.bold, Some(false));
        assert_eq!(quiet.align, Some(Align::Center));
        assert_eq!(quiet.italic, Some(true));
    }

    #[test]
    fn descendants_and_children() {
        let css = "div.poem p { font-style: italic } ul > li { font-weight: 700 } a:hover { font-weight: bold } p::first-letter { font-weight: bold }";
        assert_eq!(props_for(css, &[("div", "", "poem"), ("section", "", ""), ("p", "", "")]).italic, Some(true));
        assert_eq!(props_for(css, &[("div", "", ""), ("p", "", "")]).italic, None);
        assert_eq!(props_for(css, &[("ul", "", ""), ("li", "", "")]).bold, Some(true));
        assert_eq!(props_for(css, &[("ul", "", ""), ("div", "", ""), ("li", "", "")]).bold, None);
        assert_eq!(props_for(css, &[("a", "", "")]).bold, None);
        assert_eq!(props_for(css, &[("p", "", "")]).bold, None);
    }

    #[test]
    fn declarations() {
        let props = Props::parse("text-decoration: underline line-through; vertical-align: super; font-family: 'Courier New', monospace; page-break-before: always; display: none");
        assert_eq!((props.underline, props.strike), (Some(true), Some(true)));
        assert_eq!(props.script, Some(Script::Superscript));
        assert_eq!(props.mono, Some(true));
        assert_eq!(props.break_before, Some(true));
        assert_eq!(props.hidden, Some(true));
    }

    #[test]
    fn imports_and_garbage() {
        let mut asked = Vec::new();
        let sheet = Sheet::parse("@import url(\"more.css\"); p { font-weight: bold } }}} {{{ x", &mut |name| {
            asked.push(name.to_string());
            Some("em { font-style: normal }".to_string())
        });
        assert_eq!(asked, ["more.css"]);
        assert_eq!(sheet.rules.len(), 2);
        Sheet::parse("p { color: red", &mut |_| None);
        Sheet::parse("{{{{", &mut |_| None);
        Sheet::parse("}}}}@", &mut |_| None);
    }
}
