use std::time::Instant;
use ultra_pdf::{Document, Engine, PagePoint};
fn main() {
    for file in std::env::args().skip(1) {
        let Ok(document) = Document::open(&file, "") else { continue };
        let pages = document.page_count().min(6);
        let mut said = false;
        for page in 0..pages {
            document.set_engine(Engine::Pdfium);
            let start = Instant::now();
            let a = document.links(page);
            let took = start.elapsed().as_millis();
            let ya: Vec<_> = a.iter().take(12).map(|l| document.link_at(page, PagePoint::new(l.rects[0].x + l.rects[0].width / 2.0, l.rects[0].y + l.rects[0].height / 2.0))).collect();
            document.set_engine(Engine::PdfiumRs);
            let b = document.links(page);
            let yb: Vec<_> = b.iter().take(12).map(|l| document.link_at(page, PagePoint::new(l.rects[0].x + l.rects[0].width / 2.0, l.rects[0].y + l.rects[0].height / 2.0))).collect();
            println!("page links={} ms={}", a.len(), took);
            if a != b && !said { said = true; println!("LISTS {file} {page} {} {}", a.len(), b.len()); }
            if ya != yb && !said { said = true; println!("TARGETS {file} {page} {:?} {:?}", ya.iter().zip(&yb).find(|(x, y)| x != y), yb.len()); }
        }
    }
}
