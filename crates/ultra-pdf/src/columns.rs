//! The parts a page is read in, one after the other: the columns of a paper, and what goes over all of them.
//!
//! They are told from what is printed, not from the text, so that scans have them too.

use std::ops::Range;

use crate::document::Document;
use crate::json;
use crate::{PageRect, PixelOrder};

/// The page is looked at in this many places across and down.
const ACROSS: usize = 420;
const DOWN: usize = 560;
/// The space between two columns is at least this wide.
const GAP: usize = ACROSS / 70;
/// Columns side by side are at least this high, or they are a row of a table or a few names.
const FEWEST_ROWS: usize = DOWN / 9;
/// What goes over all columns and is not higher belongs to its neighbor.
const LINE: usize = DOWN / 40;
const ROOM: f32 = 0.012;

/// Where something is printed.
struct Ink {
    marks: Vec<bool>,
}

#[derive(Clone, Debug, PartialEq)]
struct Part {
    across: Range<usize>,
    down: Range<usize>,
}

impl Ink {
    fn any(&self, row: usize, across: Range<usize>) -> bool {
        self.marks[row * ACROSS..][across].contains(&true)
    }

    /// The smallest part that has all that is printed in this one.
    fn shrink(&self, part: &Part) -> Option<Part> {
        let first = part.down.clone().find(|row| self.any(*row, part.across.clone()))?;
        let last = part.down.clone().rev().find(|row| self.any(*row, part.across.clone()))?;
        let printed = |column: &usize| (first..=last).any(|row| self.marks[row * ACROSS + column]);
        let left = part.across.clone().find(printed)?;
        let right = part.across.clone().rev().find(printed)?;
        Some(Part { across: left..right + 1, down: first..last + 1 })
    }

    /// The rows with something printed, as a share of all.
    fn filled(&self, part: &Part) -> f32 {
        part.down.clone().filter(|row| self.any(*row, part.across.clone())).count() as f32 / part.down.len().max(1) as f32
    }

    /// The spaces between the columns: free of ink over a good part of the page.
    fn gaps(&self, page: &Part) -> Vec<Range<usize>> {
        let width = page.across.len();
        let inner = page.across.start + width / 6..(page.across.end - width / 6).min(ACROSS - GAP);
        // For each place across, how many rows of the page have nothing there, where they have something at all.
        let rows: Vec<usize> = page.down.clone().filter(|row| self.any(*row, page.across.clone())).collect();
        let free = |column: usize| rows.iter().filter(|row| !self.any(**row, column..column + GAP)).count();
        let counts: Vec<(usize, usize)> = inner.map(|column| (column, free(column))).collect();
        let most = counts.iter().map(|(_, count)| *count).max().unwrap_or(0);
        if most * 5 < rows.len() * 2 {
            return Vec::new();
        }
        let mut gaps: Vec<Range<usize>> = Vec::new();
        for (column, _) in counts.iter().filter(|(_, count)| *count * 20 >= most * 19) {
            match gaps.last_mut() {
                Some(gap) if gap.end >= *column => gap.end = column + GAP,
                _ => gaps.push(*column..column + GAP),
            }
        }
        gaps
    }

    /// The columns of a stretch of the page. None where one of them is next to empty: that is no column.
    fn columns(&self, page: &Part, gaps: &[Range<usize>], down: Range<usize>) -> Option<Vec<Part>> {
        let mut left = page.across.start;
        let mut columns = Vec::new();
        for right in gaps.iter().map(|gap| (gap.start, gap.end)).chain([(page.across.end, page.across.end)]) {
            let column = Part { across: left..right.0, down: down.clone() };
            if column.across.len() * 6 < page.across.len() || self.filled(&column) < 0.3 {
                return None;
            }
            columns.push(self.shrink(&column)?);
            left = right.1;
        }
        Some(columns)
    }

    fn parts(&self) -> Vec<Part> {
        let Some(mut page) = self.shrink(&Part { across: 0..ACROSS, down: 0..DOWN }) else { return Vec::new() };
        // What is printed up the side of a page, as the number of a paper at arXiv.
        let empty = |column: usize| page.down.clone().all(|row| !self.any(row, column..column + GAP));
        if let Some(end) = (page.across.start..ACROSS / 12).find(|column| empty(*column)) {
            page = self.shrink(&Part { across: end..page.across.end, down: page.down.clone() }).unwrap_or(page);
        }
        let gaps = self.gaps(&page);
        let middle = (page.across.start + page.across.end) / 2;
        // Within a figure are gaps that are none between columns.
        let nearest = gaps.iter().min_by_key(|gap| ((gap.start + gap.end) / 2).abs_diff(middle)).cloned();
        self.parts_between(&page, &gaps).or_else(|| self.parts_between(&page, nearest.as_slice())).unwrap_or_else(|| vec![page])
    }

    /// The parts of a page with these gaps between its columns, if it has any columns.
    fn parts_between(&self, page: &Part, gaps: &[Range<usize>]) -> Option<Vec<Part>> {
        if gaps.is_empty() {
            return None;
        }
        // Stretches of the page that keep to the columns, and the others.
        let mut stretches: Vec<(bool, Range<usize>)> = Vec::new();
        for row in page.down.clone() {
            let kept = gaps.iter().all(|gap| {
                let middle = (gap.start + gap.end) / 2;
                !self.any(row, middle - GAP / 2..middle + GAP / 2)
            });
            match stretches.last_mut() {
                Some((same, down)) if *same == kept => down.end = row + 1,
                _ => stretches.push((kept, row..row + 1)),
            }
        }
        let mut parts: Vec<Part> = Vec::new();
        // What goes over all columns, until columns follow.
        let mut whole: Option<Range<usize>> = None;
        for (kept, down) in stretches {
            let columns = if kept && down.len() >= FEWEST_ROWS { self.columns(page, gaps, down.clone()) } else { None };
            match columns {
                Some(columns) => {
                    parts.extend(whole.take().and_then(|down| self.shrink(&Part { across: page.across.clone(), down })));
                    parts.extend(columns);
                }
                None => whole = Some(whole.map_or(down.start, |whole| whole.start)..down.end),
            }
        }
        if parts.is_empty() {
            return None;
        }
        parts.extend(whole.and_then(|down| self.shrink(&Part { across: page.across.clone(), down })));
        // A running head or a page number is no step of its own.
        let edge = |part: &Part| part.down.len() <= LINE && (part.down.start == page.down.start || part.down.end == page.down.end);
        if parts.iter().any(|part| !edge(part)) {
            parts.retain(|part| !edge(part));
        }
        Some(parts)
    }
}

impl Document {
    /// The parts of a page in the order they are read: each column, and what goes over all of them. A page of one
    /// column is one part, an empty page has none.
    pub fn reading_parts(&self, page: i32) -> Vec<PageRect> {
        let Ok(image) = self.render(page, 2 * ACROSS as i32, 2 * DOWN as i32, 0, 1.0, 1.0, PixelOrder::Bgra) else { return Vec::new() };
        let (width, height) = (image.width as usize, image.height as usize);
        let pixels = image.pixels.as_chunks::<4>().0;
        let Some(paper) = pixels.first() else { return Vec::new() };
        // Pages of every shape are looked at in the same places.
        let mut marks = vec![false; ACROSS * DOWN];
        for (index, pixel) in pixels.iter().enumerate() {
            if (0..3).map(|part| u32::from(pixel[part].abs_diff(paper[part]))).sum::<u32>() > 90 {
                marks[index / width * DOWN / height * ACROSS + index % width * ACROSS / width] = true;
            }
        }
        Ink { marks }.parts().into_iter().map(|part| {
            let share = |at: usize, of: usize, room: f32| (at as f32 / of as f32 + room).clamp(0.0, 1.0);
            let (x, y) = (share(part.across.start, ACROSS, -ROOM), share(part.down.start, DOWN, -ROOM));
            PageRect { x, y, width: share(part.across.end, ACROSS, ROOM) - x, height: share(part.down.end, DOWN, ROOM) - y }
        }).collect()
    }

    /// [`Document::reading_parts`] as JSON: `[{"x","y","width","height"}]`.
    pub fn reading_parts_json(&self, page: i32) -> String {
        let parts: Vec<String> = self.reading_parts(page).iter().map(|part| json::content_box(Some(part))).collect();
        format!("[{}]", parts.join(","))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines of text, each two rows high with two rows between.
    fn page(blocks: &[(Range<usize>, Range<usize>)]) -> Vec<Part> {
        let mut marks = vec![false; ACROSS * DOWN];
        for (across, down) in blocks {
            for row in down.clone().filter(|row| (row - down.start) % 4 < 2) {
                marks[row * ACROSS..][across.clone()].fill(true);
            }
        }
        Ink { marks }.parts()
    }

    #[test]
    fn a_paper_is_read_column_by_column() {
        // A title, two columns, and a page number.
        let parts = page(&[(100..320, 40..90), (40..200, 110..500), (220..380, 110..500), (205..212, 520..526)]);
        let across: Vec<_> = parts.iter().map(|part| part.across.clone()).collect();
        assert_eq!(across, [100..320, 40..200, 220..380]);
        assert!(parts[0].down.end <= 90 && parts[1].down.start == 110 && parts[2].down.end >= 498);
        // A figure over both columns parts them in two above it and two below.
        let parts = page(&[(40..200, 40..200), (220..380, 40..200), (60..360, 210..300), (40..200, 310..500), (220..380, 310..500)]);
        assert_eq!(parts.iter().map(|part| part.across.start).collect::<Vec<_>>(), [40, 220, 60, 40, 220]);
        let parts = page(&[(20..130, 40..500), (150..260, 40..500), (280..390, 40..400)]);
        assert_eq!(parts.len(), 3);
        // The number up the side, and a figure with gaps of its own in the left column.
        let parts = page(&[(8..16, 100..300), (40..80, 40..500), (100..140, 40..500), (160..200, 40..500), (220..380, 40..500)]);
        assert_eq!(parts.iter().map(|part| part.across.clone()).collect::<Vec<_>>(), [40..200, 220..380]);
    }

    #[test]
    fn other_pages_are_one_part() {
        assert_eq!(page(&[(40..380, 40..500)]), [Part { across: 40..380, down: 40..498 }]);
        assert!(page(&[]).is_empty());
        // No more than a mark in the last corner.
        assert_eq!(page(&[(395..ACROSS, 500..DOWN)]).len(), 1);
        // Short lines leave the right side free, but there is no column there.
        assert_eq!(page(&[(40..180, 40..500), (200..380, 40..60)]).len(), 1);
        // The rows of a small table below a text.
        assert_eq!(page(&[(40..380, 40..400), (40..180, 420..460), (240..380, 420..460)]).len(), 1);
    }
}
