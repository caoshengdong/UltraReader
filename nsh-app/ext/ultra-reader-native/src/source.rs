//! From a place in a PDF to the line of the LaTeX source that set it, as the `.synctex` file beside
//! the PDF tells, which `latex -synctex=1` writes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Larger than what a book of thousands of pages has.
const LARGEST: usize = 512 << 20;
/// What is opened is source, whatever the file beside the PDF says.
const SOURCES: [&str; 17] = ["tex", "ltx", "latex", "bib", "bbl", "sty", "cls", "tikz", "pgf", "dtx", "rnw", "md", "txt", "toc", "typ", "inc", "def"];

/// The file that belongs to a PDF, if there is one.
pub fn beside(pdf: &Path) -> Option<PathBuf> {
    ["synctex.gz", "synctex"].into_iter().map(|extension| pdf.with_extension(extension)).find(|path| path.is_file())
}

/// What a gzip file holds. Not every one that is called so is one.
fn unpacked(data: Vec<u8>) -> Result<Vec<u8>, String> {
    if !data.starts_with(&[0x1F, 0x8B, 8]) {
        return Ok(data);
    }
    let broken = || "SyncTeX 文件已损坏".to_owned();
    let flags = *data.get(3).ok_or_else(broken)?;
    let mut at = 10;
    if flags & 4 != 0 {
        at += 2 + usize::from(*data.get(at).ok_or_else(broken)?) + (usize::from(*data.get(at + 1).ok_or_else(broken)?) << 8);
    }
    // The name of the file and a remark, each up to a zero.
    for flag in [8, 16] {
        if flags & flag != 0 {
            at += data.get(at..).and_then(|rest| rest.iter().position(|byte| *byte == 0)).ok_or_else(broken)? + 1;
        }
    }
    if flags & 2 != 0 {
        at += 2;
    }
    // A run that was cut off left a file that ends early: what there is of it is used.
    match miniz_oxide::inflate::decompress_to_vec_with_limit(data.get(at..).ok_or_else(broken)?, LARGEST) {
        Ok(text) => Ok(text),
        Err(error) if !error.output.is_empty() => Ok(error.output),
        Err(_) => Err(broken()),
    }
}

/// What was set at a place: a box, or a glyph, a space and the like, which have no size of their own.
#[derive(Clone, Copy)]
struct Node {
    kind: u8,
    file: u32,
    line: u32,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    depth: f64,
}

/// `(12,34:1000,2000:300,20,10`. A `=` stands for the height of the node before.
fn node(text: &str, last_y: &mut f64) -> Option<Node> {
    let kind = *text.as_bytes().first()?;
    let mut parts = text.get(1..)?.split(':');
    let mut origin = parts.next()?.split(',');
    let (file, line) = (origin.next()?.parse().ok()?, origin.next()?.parse().ok()?);
    let mut place = parts.next()?.split(',');
    let x = place.next()?.parse().ok()?;
    let y = match place.next()? {
        "=" => *last_y,
        y => y.parse().ok()?,
    };
    *last_y = y;
    let mut size = parts.next().unwrap_or("").split(',').map(|part| part.parse().unwrap_or(0.0));
    let mut next = || size.next().unwrap_or(0.0);
    Some(Node { kind, file, line, x, y, width: next(), height: next(), depth: next() })
}

impl Node {
    /// How far a place is from the box, and how large the box is. A box may go to the left.
    fn reach(&self, x: f64, y: f64) -> (f64, f64) {
        let (left, right) = (self.x.min(self.x + self.width), self.x.max(self.x + self.width));
        let (top, bottom) = (self.y - self.height, self.y + self.depth);
        let outside = (left - x).max(x - right).max(0.0) + (top - y).max(y - bottom).max(0.0) * 4.0;
        (outside, (right - left) * (bottom - top))
    }
}

/// The file and the line, from 1, that set what is at a place of a page, from 0. `x` and `y` are in
/// points from its upper left corner.
fn line_at(text: &str, page: u32, x: f64, y: f64) -> Option<(String, u32)> {
    let mut files: HashMap<u32, &str> = HashMap::new();
    // The offset is left out: every engine counts from the corner of the page, also LuaTeX, which names an inch there.
    let (mut magnification, mut unit) = (1000.0, 1.0);
    let number = |text: &str| text.trim().parse::<f64>().ok();
    let opening = format!("{{{}", page + 1);
    let mut nodes: Vec<Node> = Vec::new();
    let (mut on_page, mut seen) = (false, false);
    let mut last_y = 0.0;
    for line in text.lines() {
        // Files are named where they are read first, also between the pages and after this one: the text is read to its end.
        if let Some(rest) = line.strip_prefix("Input:") {
            if let Some((name, path)) = rest.split_once(':') {
                if let Ok(name) = name.parse() {
                    files.insert(name, path);
                }
            }
        } else if let Some(value) = line.strip_prefix("Magnification:") {
            magnification = number(value).filter(|value| *value > 0.0).unwrap_or(1000.0);
        } else if let Some(value) = line.strip_prefix("Unit:") {
            unit = number(value).filter(|value| *value > 0.0).unwrap_or(1.0);
        } else if line == opening {
            on_page = !seen;
            seen = true;
        } else if line.starts_with('}') {
            on_page = false;
        } else if on_page && line.starts_with(['(', '[', 'h', 'v', 'k', 'g', 'r', '$', 'x', 'c']) {
            nodes.extend(node(line, &mut last_y));
        }
    }
    // What Lua code has put there may name no file at all.
    nodes.retain(|node| files.contains_key(&node.file));
    // 65536 units to a point of TeX, of which 72.27 make an inch.
    let scale = unit * magnification / 1000.0 / 65536.0 * 72.0 / 72.27;
    let (x, y) = (x / scale, y / scale);
    // The smallest line of text around the place, or the nearest one. What is as good and comes later lies within.
    let best = nodes.iter().enumerate().filter(|(_, node)| matches!(node.kind, b'(' | b'h') && node.width != 0.0 && node.height + node.depth > 0.0)
        .map(|(index, node)| (index, node.reach(x, y))).min_by(|(a, (far, large)), (b, (other_far, other_large))| {
            far.total_cmp(other_far).then(large.total_cmp(other_large)).then(b.cmp(a))
        });
    let (at, node) = match best {
        Some((index, (far, _))) if far * scale < 40.0 => (index, nodes[index]),
        _ => return None,
    };
    // Within it the letters and spaces tell the line better than the box, which was made at the end of the paragraph.
    let inside = nodes[at + 1..].iter().take_while(|other| !matches!(other.kind, b'(' | b'[') || other.reach(node.x, node.y).0 < node.width.abs())
        .filter(|other| matches!(other.kind, b'x' | b'k' | b'g' | b'$' | b'c') && (other.y - node.y).abs() * scale < 0.5 && node.reach(other.x, node.y).0 * scale < 1.0);
    let nearest = inside.min_by(|a, b| (a.x - x).abs().total_cmp(&(b.x - x).abs())).unwrap_or(&node);
    Some((files.get(&nearest.file)?.trim().to_owned(), nearest.line.max(1)))
}

/// The source of what is at a place of a page of a PDF: the file, and the line in it.
pub fn find(pdf: &Path, page: u32, x: f64, y: f64) -> Result<(PathBuf, u32), String> {
    let path = beside(pdf).ok_or("这份 PDF 旁边没有 SyncTeX 文件")?;
    let data = std::fs::read(&path).map_err(|error| error.to_string())?;
    let text = unpacked(data)?;
    let (name, line) = line_at(&String::from_utf8_lossy(&text), page, x, y).ok_or("这里没有对应的源文件")?;
    let folder = pdf.parent().unwrap_or(Path::new("."));
    let mut file = folder.join(&name);
    // The document was moved with its source, or came from another computer: the file may still lie beside it.
    if !file.is_file() {
        let parts: Vec<_> = Path::new(&name).components().filter(|part| matches!(part, std::path::Component::Normal(_))).collect();
        file = (0..parts.len()).map(|from| folder.join(parts[from..].iter().collect::<PathBuf>())).find(|file| file.is_file())
            .ok_or_else(|| "找不到源文件".to_owned())?;
    }
    // What it leads to counts, not what a link to it is called.
    let file = file.canonicalize().map_err(|error| error.to_string())?;
    let source = file.is_file() && file.extension().and_then(|extension| extension.to_str()).is_some_and(|extension| SOURCES.contains(&extension.to_lowercase().as_str()));
    if !source {
        return Err("这不是源文件".to_owned());
    }
    Ok((file, line))
}

/// Editors that are told the line, the likeliest first.
const EDITORS: [&str; 10] = [
    "code -g {file}:{line}", "codium -g {file}:{line}", "zed {file}:{line}", "subl {file}:{line}", "texstudio --line {line} {file}", "kate -l {line} {file}",
    "gnome-text-editor +{line} {file}", "gedit +{line} {file}", "gvim --remote-silent +{line} {file}", "emacsclient -n +{line} {file}",
];

/// Runs an editor without a shell. False where there is no such program.
fn run(editor: &str, file: &Path, line: u32) -> Result<bool, String> {
    let text = file.to_str().ok_or("找不到源文件")?;
    let mut parts = editor.split_whitespace().map(|part| part.replace("{line}", &line.to_string()).replace("{file}", text));
    let Some(program) = parts.next() else { return Ok(false) };
    let mut arguments: Vec<String> = parts.collect();
    if !editor.contains("{file}") {
        arguments.push(text.to_owned());
    }
    // A program that was started from the desktop does not know where a terminal finds its own.
    let path = std::env::var("PATH").unwrap_or_default() + ":/usr/local/bin:/opt/homebrew/bin:/snap/bin";
    let program = if program.contains('/') { Some(PathBuf::from(&program)) } else { path.split(':').map(|folder| Path::new(folder).join(&program)).find(|file| file.is_file()) };
    let Some(program) = program.filter(|program| program.is_file()) else { return Ok(false) };
    let mut child = Command::new(program).args(arguments).env("PATH", path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .spawn().map_err(|error| error.to_string())?;
    // Waited for, so that it leaves nothing behind when it ends.
    std::thread::spawn(move || child.wait());
    Ok(true)
}

/// Opens a file at a line in the reader's editor, or in one that is there.
pub fn edit(editor: &str, file: &Path, line: u32) -> Result<bool, String> {
    if !editor.trim().is_empty() {
        return if run(editor, file, line)? { Ok(true) } else { Err("找不到这个编辑器".to_owned()) };
    }
    for editor in EDITORS {
        if run(editor, file, line)? {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "SyncTeX Version:1\nInput:1:/work/./main.tex\nInput:2:/usr/share/article.cls\nOutput:pdf\nMagnification:1000\nUnit:1\nX Offset:0\nY Offset:0\nContent:\n!100\n{1\n[1,9:0,52428800:26214400,52428800,0\n(1,4:6553600,13107200:13107200,655360,131072\nx1,3:6553600,13107200\ng1,4:13107200,=\n)\nInput:3:./parts/one.tex\n(3,7:6553600,19660800:13107200,655360,131072\nh3,7:6553600,=:0,0,0\nx3,2:6553600,=\n)\n]\n}1\n{2\n[1,20:0,52428800:26214400,52428800,0\n(1,20:6553600,13107200:13107200,655360,131072\n)\n]\n}2\nPostamble:\n";

    #[test]
    fn a_place_leads_to_its_line() {
        // 100 points of TeX are 99.6 of those a page is measured in.
        assert_eq!(line_at(TEXT, 0, 101.0, 198.0), Some(("/work/./main.tex".into(), 3)));
        assert_eq!(line_at(TEXT, 0, 198.0, 198.0), Some(("/work/./main.tex".into(), 4)));
        assert_eq!(line_at(TEXT, 0, 120.0, 297.0), Some(("./parts/one.tex".into(), 2)));
        assert_eq!(line_at(TEXT, 1, 120.0, 199.0), Some(("/work/./main.tex".into(), 20)));
        assert_eq!(line_at(TEXT, 0, 120.0, 700.0), None, "far from every line");
        assert_eq!(line_at(TEXT, 2, 120.0, 199.0), None);
        for end in 0..TEXT.len() {
            let _ = line_at(&TEXT[..end], 0, 101.0, 198.0);
        }
    }

    #[test]
    fn the_source_is_found_beside_the_document_and_opened_in_an_editor() {
        let folder = std::env::temp_dir().join(format!("ultrareader-source-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("parts")).unwrap();
        let pdf = folder.join("main.pdf");
        assert!(beside(&pdf).is_none());
        assert!(find(&pdf, 0, 1.0, 1.0).is_err());
        // As gzip has it, with the name of the file in front.
        let mut packed = vec![0x1F, 0x8B, 8, 8, 0, 0, 0, 0, 0, 3];
        packed.extend(b"main.synctex\0");
        packed.extend(miniz_oxide::deflate::compress_to_vec(TEXT.as_bytes(), 6));
        packed.extend([0; 8]);
        std::fs::write(folder.join("main.synctex.gz"), &packed).unwrap();
        assert!(find(&pdf, 0, 101.0, 198.0).is_err(), "there is no source yet");
        std::fs::write(folder.join("main.tex"), "text").unwrap();
        std::fs::write(folder.join("parts/one.tex"), "text").unwrap();
        // `/work/main.tex` is not on this computer, but beside the PDF.
        assert_eq!(find(&pdf, 0, 101.0, 198.0).unwrap(), (folder.join("main.tex").canonicalize().unwrap(), 3));
        assert_eq!(find(&pdf, 0, 120.0, 297.0).unwrap(), (folder.join("parts/one.tex").canonicalize().unwrap(), 2));
        // What is called a source and leads to a program is none.
        #[cfg(unix)]
        {
            std::fs::write(folder.join("x.command"), "echo").unwrap();
            std::fs::remove_file(folder.join("main.tex")).unwrap();
            std::os::unix::fs::symlink(folder.join("x.command"), folder.join("main.tex")).unwrap();
            assert!(find(&pdf, 0, 101.0, 198.0).is_err());
            std::fs::remove_file(folder.join("main.tex")).unwrap();
            std::fs::write(folder.join("main.tex"), "text").unwrap();
        }
        for end in 0..packed.len() {
            let _ = unpacked(packed[..end].to_vec());
        }

        let said = folder.join("said");
        assert_eq!(run(&format!("/usr/bin/touch {}-{{line}}", said.display()), &folder.join("main.tex"), 3), Ok(true));
        let written = folder.join("said-3");
        for _ in 0..100 {
            if written.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(written.exists());
        assert!(edit("no-such-editor-anywhere {file}", &folder.join("main.tex"), 1).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// Of the documents in the folders of `ULTRAREADER_SOURCES`: whether each word of a page is on the line it leads to.
    #[test]
    #[ignore = "needs documents with their sources"]
    fn words_are_on_the_lines_they_lead_to() {
        let root = std::env::var("ULTRAREADER_SOURCES").unwrap();
        for folder in std::fs::read_dir(root).unwrap().flatten().filter(|entry| entry.path().is_dir()) {
            for pdf in std::fs::read_dir(folder.path()).unwrap().flatten().map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|kind| kind == "pdf")) {
                let document = ultra_pdf::Document::open(&pdf, "").unwrap();
                let (mut words, mut exact, mut near, mut none, mut wrong) = (0, 0, 0, 0, Vec::new());
                for page in 0..document.page_count() {
                    let size = &document.page_sizes()[page as usize];
                    let mut last = String::new();
                    for (down, across) in (0..160).flat_map(|down| (0..60).map(move |across| (down as f32 / 160.0, across as f32 / 60.0))) {
                        let place = ultra_pdf::PagePoint::new(across, down);
                        let found = document.select(page, place, place, true);
                        if found.text.chars().count() < 4 || !found.text.chars().all(|letter| letter.is_ascii_alphabetic()) || found.text == last {
                            continue;
                        }
                        last = found.text.clone();
                        let rect = &found.rects[0];
                        let (x, y) = ((rect.x + rect.width / 2.0) * size.width as f32, (rect.y + rect.height * 0.6) * size.height as f32);
                        words += 1;
                        match find(&pdf, page as u32, x.into(), y.into()) {
                            Ok((file, line)) => {
                                let text = String::from_utf8_lossy(&std::fs::read(file).unwrap()).into_owned();
                                let lines: Vec<&str> = text.lines().collect();
                                let has = |from: usize, to: usize| lines.get(from.min(lines.len())..to.min(lines.len())).unwrap().iter().any(|line| line.contains(&found.text));
                                let line = line as usize;
                                if has(line - 1, line) { exact += 1 } else if has(line.saturating_sub(4), line + 2) { near += 1 } else { wrong.push(format!("{} p{} -> {line}", found.text, page + 1)) }
                            }
                            Err(_) => none += 1,
                        }
                    }
                }
                println!("{}: {words} words, {exact} on the line, {near} within three, {none} nowhere, {} wrong {:?}", pdf.file_name().unwrap().to_string_lossy(), wrong.len(), wrong.iter().take(14).collect::<Vec<_>>());
            }
        }
    }
}
