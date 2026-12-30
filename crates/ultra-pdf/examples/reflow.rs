//! Prints a document as it is set anew: `reflow FILE [first page] [pages]`.
use ultra_pdf::FlowKind;

fn main() {
    let mut arguments = std::env::args().skip(1);
    let file = arguments.next().expect("a file");
    let mut number = |otherwise: i32| arguments.next().and_then(|text| text.parse().ok()).unwrap_or(otherwise);
    let (first, count) = (number(1), number(3));
    let document = ultra_pdf::Document::open(&file, "").expect("a document");
    let start = std::time::Instant::now();
    let Some(parts) = document.flow(|| true) else { return println!("no text") };
    println!("{} parts in {:?}", parts.len(), start.elapsed());
    for part in parts.iter().filter(|part| (first..first + count).contains(&(part.page + 1))) {
        match &part.kind {
            FlowKind::Heading(depth, text) => println!("{:>3} {} {text}", part.page + 1, "#".repeat(*depth as usize + 1)),
            FlowKind::Paragraph(text) => println!("{:>3} {text}", part.page + 1),
            FlowKind::Picture(area) => println!("{:>3} [{:.2} {:.2} {:.2} {:.2}]", part.page + 1, area.x, area.y, area.width, area.height),
        }
    }
}
