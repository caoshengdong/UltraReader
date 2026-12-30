//! Fills every field of a form in, saves a copy and tells what does not come back from it.
use std::path::Path;
use ultra_pdf::{Answer, Document, FieldKind};

fn main() {
    let target = std::env::temp_dir().join("ultrareader-form-check.pdf");
    for path in std::env::args().skip(1) {
        let Ok(document) = Document::open(&path, "") else { println!("{path}: not opened"); continue };
        let start = std::time::Instant::now();
        let (mut count, mut failed, mut slowest) = (0, 0, 0);
        let mut wanted = Vec::new();
        for page in 0..document.page_count() {
            for field in document.fields(page) {
                let answer = match field.kind {
                    FieldKind::Text => Answer::Text("12 ab".chars().take(if field.most > 0 { field.most as usize } else { 9 }).collect()),
                    FieldKind::Check | FieldKind::Radio => Answer::Checked(true),
                    FieldKind::Choice | FieldKind::List if field.options.is_empty() => continue,
                    _ => Answer::Chosen(vec![field.options.len() - 1]),
                };
                count += 1;
                let begun = std::time::Instant::now();
                if let Err(_error) = document.fill(page, field.index, &answer) { failed += 1; }
                slowest = slowest.max(begun.elapsed().as_millis());
            }
        }
        for page in 0..document.page_count() {
            wanted.push(document.fields(page).into_iter().map(|field| (field.value, field.checked)).collect::<Vec<_>>());
        }
        let saved = document.save_with_marks(&[], &target);
        let same = saved.is_ok() && Document::open(&target, "").is_ok_and(|copy| wanted.iter().enumerate().all(|(page, fields)|
            copy.fields(page as i32).into_iter().map(|field| (field.value, field.checked)).collect::<Vec<_>>() == *fields));
        let filled = wanted.iter().flatten().filter(|(value, checked)| *checked || !value.is_empty()).count();
        println!("{}: {count} fields, {failed} failed, {filled} with something, copy the same: {same}, slowest {slowest} ms, all {} ms {:?}",
            Path::new(&path).file_name().unwrap().to_string_lossy(), start.elapsed().as_millis(), saved.err());
    }
    let _ = std::fs::remove_file(&target);
}
