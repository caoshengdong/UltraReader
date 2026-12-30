//! Compares the outline made from the headings of a document with the one it brings.
//! `headings FILE…` prints a line for each file; with one file, the outline that is made.
use std::time::{Duration, Instant};

fn main() {
    let files: Vec<String> = std::env::args().skip(1).collect();
    for file in &files {
        let Ok(document) = ultra_pdf::Document::open(file, "") else { continue };
        let start = Instant::now();
        let made = document.headings(start + Duration::from_secs(20), || true);
        let time = start.elapsed();
        let own = document.outline();
        let key = |text: &str| text.chars().filter(|c| c.is_alphabetic()).collect::<String>().to_lowercase();
        let has = |all: &[ultra_pdf::OutlineItem], item: &ultra_pdf::OutlineItem| all.iter().any(|other| (other.page - item.page).abs() <= 1 && {
            let (a, b) = (key(&other.title), key(&item.title));
            !a.is_empty() && !b.is_empty() && (a.contains(&b) || b.contains(&a))
        });
        let found = own.iter().filter(|item| has(&made, item)).count();
        let right = made.iter().filter(|item| has(&own, item)).count();
        println!("{:>4} pages {:>5} ms  own {:>4}  made {:>4}  found {:>3}%  right {:>3}%  {}", document.page_count(), time.as_millis(), own.len(), made.len(),
                 100 * found / own.len().max(1), 100 * right / made.len().max(1), file.rsplit('/').next().unwrap_or(file));
        if files.len() == 1 {
            for item in &made {
                println!("{:>4} {}{}", item.page + 1, "    ".repeat(item.depth as usize), item.title);
            }
        }
    }
}
