//! What every book is put through before it is handed out: no empty sections, no page breaks
//! that lead nowhere, and every link and outline entry pointing at a place that exists.

use std::collections::{HashMap, HashSet};

use crate::Error;
use crate::markup::collapse;
use crate::model::{Block, BlockKind, Book, Kind, OutlineEntry, Section, Target};
use crate::txt::heading_of;

/// The section of a link whose anchor is to be looked for in the whole book.
pub(crate) const ANYWHERE: usize = usize::MAX;

fn tidy(blocks: &mut Vec<Block>) {
    let mut kept: Vec<Block> = Vec::with_capacity(blocks.len());
    let mut carried: Vec<String> = Vec::new();
    for mut block in blocks.drain(..) {
        let empty = match block.kind {
            BlockKind::PageBreak => kept.last().is_none_or(|last| last.kind == BlockKind::PageBreak),
            BlockKind::Paragraph | BlockKind::Heading(_) | BlockKind::Preformatted => block.spans.is_empty(),
            BlockKind::Picture(_) | BlockKind::Rule => false,
        };
        if empty {
            carried.append(&mut block.anchors);
            continue;
        }
        if let BlockKind::Heading(level) = block.kind {
            block.kind = BlockKind::Heading(level.clamp(1, 6));
        }
        if block.kind != BlockKind::PageBreak && !carried.is_empty() {
            carried.append(&mut block.anchors);
            block.anchors = std::mem::take(&mut carried);
        }
        kept.push(block);
    }
    while kept.last().is_some_and(|last| last.kind == BlockKind::PageBreak) {
        kept.pop();
    }
    if let Some(last) = kept.last_mut() {
        last.anchors.append(&mut carried);
    }
    *blocks = kept;
}

pub(crate) fn finish(mut book: Book) -> Result<Book, Error> {
    for section in &mut book.sections {
        tidy(&mut section.blocks);
    }
    // Where each section is once the empty ones are gone: an empty one stands for the next.
    let mut moved = Vec::with_capacity(book.sections.len());
    let mut kept = 0usize;
    for section in &book.sections {
        moved.push((kept, !section.blocks.is_empty()));
        if !section.blocks.is_empty() {
            kept += 1;
        }
    }
    if kept == 0 {
        return Err(Error::Damaged("the book has nothing in it to read".into()));
    }
    book.sections.retain(|section| !section.blocks.is_empty());

    let mut anywhere: HashMap<String, usize> = HashMap::new();
    let mut names: Vec<HashSet<String>> = Vec::with_capacity(kept);
    for (index, section) in book.sections.iter().enumerate() {
        let mut here = HashSet::new();
        for anchor in section.blocks.iter().flat_map(|block| &block.anchors) {
            anywhere.entry(anchor.clone()).or_insert(index);
            here.insert(anchor.clone());
        }
        names.push(here);
    }
    let place = |section: usize, anchor: &str| -> Option<(usize, String)> {
        if section == ANYWHERE {
            return anywhere.get(anchor).map(|section| (*section, anchor.to_string()));
        }
        let (index, stayed) = *moved.get(section)?;
        let index = index.min(kept - 1);
        let known = stayed && !anchor.is_empty() && names[index].contains(anchor);
        Some((index, if known { anchor.to_string() } else { String::new() }))
    };
    for span in book.sections.iter_mut().flat_map(|section| &mut section.blocks).flat_map(|block| &mut block.spans) {
        if let Some(Target::Place { section, anchor }) = &span.link {
            span.link = place(*section, anchor).map(|(section, anchor)| Target::Place { section, anchor });
        }
    }
    let mut outline = Vec::with_capacity(book.outline.len());
    for mut entry in book.outline.drain(..) {
        entry.title = collapse(&entry.title);
        if entry.title.is_empty() {
            continue;
        }
        if let Some((section, anchor)) = place(entry.section, &entry.anchor) {
            entry.section = section;
            entry.anchor = anchor;
            outline.push(entry);
        }
    }
    if book.kind == Kind::Text {
        outline = with_chapters_of_text(&mut book.sections, outline);
    }
    // No entry lies more than one step deeper than the one before it.
    let mut depth_before = 0u8;
    for (index, entry) in outline.iter_mut().enumerate() {
        let most = if index == 0 { 0 } else { depth_before.saturating_add(1) };
        entry.depth = entry.depth.min(most);
        depth_before = entry.depth;
    }
    book.outline = outline;
    book.cover = book.cover.filter(|cover| *cover < book.pictures.len());
    book.title = collapse(&book.title);
    book.author = collapse(&book.author);
    book.language = book.language.trim().replace('_', "-");
    let language = book.language.split('-').next().unwrap_or("").to_ascii_lowercase();
    book.right_to_left |= ["ar", "he", "iw", "fa", "ur", "yi", "ps", "ug", "ckb", "sd", "dv"].contains(&language.as_str());
    Ok(book)
}

/// Adds the chapters that are plain paragraphs of the text (`第一回 …`, `Chapter 1`) where the
/// book's own outline leaves them out: books made of a plain text by a program often have a
/// single entry for all of it. An outline that says anything about the chapters stays as it is.
fn with_chapters_of_text(sections: &mut [Section], outline: Vec<OutlineEntry>) -> Vec<OutlineEntry> {
    let mut found: Vec<(usize, usize, u8, String)> = Vec::new();
    for (index, section) in sections.iter().enumerate() {
        // Lines that follow each other are a list of the chapters, not the chapters.
        let mut run = 0usize;
        for (at, block) in section.blocks.iter().enumerate() {
            let is_text = matches!(block.kind, BlockKind::Paragraph | BlockKind::Heading(_)) && block.spans.iter().all(|span| span.link.is_none());
            let heading = is_text.then(|| chapter_title(block)).flatten();
            let is_heading = heading.is_some();
            if let Some((rank, title)) = heading {
                let follows = run > 0 && found.last().is_some_and(|last| last.2 == rank);
                run = if follows { run + 1 } else { 1 };
                found.push((index, at, rank, title));
            }
            if !is_heading || at + 1 == section.blocks.len() {
                if run >= 3 {
                    // The first chapter may come right after the list that names it too.
                    let list = found.split_off(found.len() - run);
                    let number = |title: &str| title.split_whitespace().take(if title.is_ascii() { 2 } else { 1 }).collect::<String>();
                    if let Some((last, others)) = list.split_last()
                        && others.iter().any(|other| number(&other.3) == number(&last.3))
                    {
                        found.push(last.clone());
                    }
                }
                run = 0;
            }
        }
    }
    if found.len() < 5 || found.len() < outline.len() * 3 {
        return outline;
    }
    let top = found.iter().map(|chapter| chapter.2).min().unwrap_or(1);
    let mut placed: Vec<((usize, usize), OutlineEntry)> = Vec::with_capacity(outline.len() + found.len());
    for entry in outline {
        let blocks = &sections[entry.section].blocks;
        let at = if entry.anchor.is_empty() { None } else { blocks.iter().position(|block| block.anchors.contains(&entry.anchor)) };
        placed.push(((entry.section, at.unwrap_or(0)), entry));
    }
    let own: HashSet<(usize, usize)> = placed.iter().map(|(place, _)| *place).collect();
    for (section, at, rank, title) in found {
        if own.contains(&(section, at)) {
            continue;
        }
        let anchors = &mut sections[section].blocks[at].anchors;
        if at > 0 && anchors.is_empty() {
            anchors.push(format!("chapter-{section}-{at}"));
        }
        let anchor = if at == 0 { String::new() } else { anchors[0].clone() };
        placed.push(((section, at), OutlineEntry { title, depth: rank - top, section, anchor }));
    }
    placed.sort_by_key(|(place, _)| *place);
    placed.into_iter().map(|(_, entry)| entry).collect()
}

/// The rank and the title of a paragraph that is the heading of a chapter. The lines some
/// texts are ruled with are left out of it.
fn chapter_title(block: &Block) -> Option<(u8, String)> {
    let length: usize = block.spans.iter().map(|span| span.text.len()).sum();
    if length > 1000 {
        return None;
    }
    let text = block.plain_text();
    let is_rule = |word: &&str| !(word.chars().count() > 2 && word.chars().all(|c| "—–-_=*－＿＝".contains(c)));
    let words: Vec<&str> = text.split_whitespace().filter(is_rule).collect();
    heading_of(&words.join(" "), true)
}

/// An outline made of the headings of the text, down to `deepest`. Headings that do not start
/// their section are given an anchor.
pub(crate) fn outline_from_headings(sections: &mut [Section], deepest: u8) -> Vec<OutlineEntry> {
    let levels = sections.iter().flat_map(|section| &section.blocks).filter_map(|block| match block.kind {
        BlockKind::Heading(level) if level <= deepest => Some(level),
        _ => None,
    });
    let Some(top) = levels.min() else {
        return Vec::new();
    };
    let mut outline = Vec::new();
    for (index, section) in sections.iter_mut().enumerate() {
        for (at, block) in section.blocks.iter_mut().enumerate() {
            let BlockKind::Heading(level) = block.kind else {
                continue;
            };
            if level > deepest {
                continue;
            }
            let mut title = collapse(&block.plain_text());
            if title.is_empty() {
                continue;
            }
            if title.chars().count() > 160 {
                title = title.chars().take(160).collect::<String>() + "…";
            }
            let anchor = if at == 0 {
                String::new()
            } else {
                if block.anchors.is_empty() {
                    block.anchors.push(format!("heading-{}", outline.len() + 1));
                }
                block.anchors[0].clone()
            };
            outline.push(OutlineEntry { title, depth: level - top, section: index, anchor });
        }
    }
    outline
}
