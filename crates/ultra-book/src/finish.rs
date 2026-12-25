//! What every book is put through before it is handed out: no empty sections, no page breaks
//! that lead nowhere, and every link and outline entry pointing at a place that exists.

use std::collections::{HashMap, HashSet};

use crate::Error;
use crate::markup::collapse;
use crate::model::{Block, BlockKind, Book, OutlineEntry, Section, Target};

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
    Ok(book)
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
