//! Prints what the pages of documents name, and where that is: `references FILE…`.
fn main() {
    for file in std::env::args().skip(1) {
        let Ok(document) = ultra_pdf::Document::open(&file, "") else { continue };
        let start = std::time::Instant::now();
        let first = document.references(0).len();
        let took = start.elapsed();
        let (mut own, mut named, mut both, mut same) = (0, 0, 0, 0);
        for page in 0..document.page_count() {
            let links: Vec<_> = document.links(page).into_iter().filter(|link| link.link.page >= 0).collect();
            let references = document.references(page);
            (own, named) = (own + links.len(), named + references.len());
            for reference in &references {
                let rect = reference.rects[0];
                // The number is what a link lies on.
                let (x, y) = (rect.x + rect.width - 0.004, rect.y + rect.height / 2.0);
                let Some(link) = links.iter().find(|link| link.rects.iter().any(|own| x >= own.x && x <= own.x + own.width && y >= own.y && y <= own.y + own.height)) else { continue };
                both += 1;
                let text = document.select(page, ultra_pdf::PagePoint::new(rect.x, y), ultra_pdf::PagePoint::new(rect.x + rect.width, y), false).text;
                if link.link.page == reference.link.page { same += 1 } else if std::env::var("SHOW").is_ok() { println!("   p{} {text:?} own {} made {}", page + 1, link.link.page + 1, reference.link.page + 1) }
            }
        }
        println!("{:>5} pages  first {took:>10.1?}  own {own:>5}  named {named:>5}  of {both:>4} linked too {same:>4} agree ({first} on the first)  {}", document.page_count(), file.rsplit('/').next().unwrap_or_default());
    }
}
