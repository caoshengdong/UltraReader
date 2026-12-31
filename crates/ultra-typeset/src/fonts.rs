//! The fonts of the system: which family is used for which writing, the faces that were
//! opened, and the outlines of their glyphs.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use crate::chars;

/// The type a book is set in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Family {
    #[default]
    Serif,
    Sans,
}

/// Which East Asian fonts come first for the characters the languages share.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Region {
    Simplified,
    Traditional,
    Japanese,
    Korean,
}

impl Region {
    pub(crate) fn of_language(language: &str) -> Self {
        let tag = language.to_ascii_lowercase();
        if tag.starts_with("ja") {
            Region::Japanese
        } else if tag.starts_with("ko") {
            Region::Korean
        } else if tag.starts_with("zh") && (tag.contains("hant") || tag.contains("tw") || tag.contains("hk") || tag.contains("mo")) {
            Region::Traditional
        } else {
            Region::Simplified
        }
    }
}

/// What the reader chose to set text in: a family of the stacks below, and before it one by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Choice {
    pub family: Family,
    /// 0 for none, else one more than its place among the names that were asked for.
    font: u32,
}

impl From<Family> for Choice {
    fn from(family: Family) -> Self {
        Self { family, font: 0 }
    }
}

/// A family of the system that text can be set in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledFont {
    /// What [`crate::Settings::font`] names it by.
    pub name: String,
    /// Its name in its own language, or empty.
    pub native: String,
    /// It has Chinese, Japanese or Korean letters.
    pub east: bool,
}

const SERIF_LATIN: &[&str] = &["Georgia", "Times New Roman", "Noto Serif", "DejaVu Serif", "Liberation Serif"];
const SERIF_SC: &[&str] = &["Songti SC", "Noto Serif CJK SC", "Source Han Serif SC", "AR PL UMing CN"];
const SERIF_TC: &[&str] = &["Songti TC", "Noto Serif CJK TC", "Source Han Serif TC", "AR PL UMing TW"];
const SERIF_JP: &[&str] = &["Hiragino Mincho ProN", "Noto Serif CJK JP", "Source Han Serif", "Source Han Serif JP", "IPAMincho"];
const SERIF_KR: &[&str] = &["AppleMyungjo", "Noto Serif CJK KR", "Source Han Serif K", "Source Han Serif KR", "NanumMyeongjo"];
const SANS_LATIN: &[&str] = &["Helvetica Neue", "Inter", "Noto Sans", "DejaVu Sans", "Liberation Sans"];
const SANS_SC: &[&str] = &["PingFang SC", ".PingFang UI SC", "Hiragino Sans GB", "Noto Sans CJK SC", "Source Han Sans SC", "WenQuanYi Micro Hei"];
const SANS_TC: &[&str] = &["PingFang TC", ".PingFang UI TC", "Noto Sans CJK TC", "Source Han Sans TC"];
const SANS_JP: &[&str] = &["Hiragino Sans", "Hiragino Kaku Gothic ProN", "Noto Sans CJK JP", "Source Han Sans", "Source Han Sans JP", "IPAGothic"];
const SANS_KR: &[&str] = &["Apple SD Gothic Neo", "Noto Sans CJK KR", "Source Han Sans K", "Source Han Sans KR", "NanumGothic"];
const MONO: &[&str] = &["Menlo", "SF Mono", "DejaVu Sans Mono", "Liberation Mono", "Noto Sans Mono"];
/// Tried first for a character no family of the stacks has.
const FALLBACK_FIRST: &[&str] = &[
    "Arial Unicode MS",
    "Apple Symbols",
    "STIX Two Math",
    "Noto Sans Symbols",
    "Noto Sans Symbols 2",
    "DejaVu Sans",
    "Symbola",
    "Geeza Pro",
    "Noto Sans Arabic",
    "Arial Hebrew",
    "Noto Sans Hebrew",
    "Thonburi",
    "Kohinoor Devanagari",
];

/// A face that was opened: its tables for shaping, its measures, and the outlines asked of it.
pub(crate) struct Face {
    pub family: String,
    pub hb: rustybuzz::Face<'static>,
    pub upem: f32,
    /// Above and below the base line, in ems; both positive.
    pub ascent: f32,
    pub descent: f32,
    /// Where the line under the text is, below the base line, and how thick, in ems.
    pub underline: (f32, f32),
    /// Where the line through the text is, above the base line, in ems.
    pub strike: f32,
    /// The hyphen that ends a line broken at a soft hyphen: its glyph and its advance in ems.
    pub hyphen: Option<(u16, f32)>,
    /// The width of a space in ems.
    pub space: f32,
    outlines: RwLock<HashMap<u16, Option<Arc<Outline>>>>,
    /// The face has pictures for glyphs: an emoji font.
    pub pictures: bool,
    /// The same font as the system has it, which draws the outlines where the file is not understood.
    #[cfg(target_vendor = "apple")]
    system: Option<crate::system_font::SystemFont>,
    bitmaps: RwLock<Bitmaps>,
}

/// By glyph and the size of its strike.
type Bitmaps = HashMap<(u16, u16), Option<Arc<Bitmap>>>;

/// The picture of a glyph, as an emoji font has them.
pub(crate) struct Bitmap {
    pub picture: crate::pictures::Decoded,
    /// From the pen to its left edge and from the base line to its bottom edge, in its
    /// own pixels, and how many of those an em has.
    pub x: f32,
    pub y: f32,
    pub em: f32,
}

/// The outline of a glyph in the units of its font, the y axis pointing up.
pub(crate) struct Outline {
    pub path: tiny_skia::Path,
}

struct Builder(tiny_skia::PathBuilder);

impl ttf_parser::OutlineBuilder for Builder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.quad_to(x1, y1, x, y);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.cubic_to(x1, y1, x2, y2, x, y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

impl Face {
    fn new(family: String, data: &'static [u8], index: u32, weight: Option<f32>) -> Option<Self> {
        let mut hb = rustybuzz::Face::from_slice(data, index)?;
        if let Some(weight) = weight {
            hb.set_variations(&[rustybuzz::Variation { tag: ttf_parser::Tag::from_bytes(b"wght"), value: weight }]);
        }
        let upem = hb.units_per_em() as f32;
        if upem.is_nan() || upem <= 0.0 {
            return None;
        }
        let mut ascent = hb.ascender() as f32 / upem;
        let mut descent = -(hb.descender() as f32) / upem;
        if ascent.is_nan() || descent.is_nan() || ascent <= 0.0 || descent < 0.0 || ascent + descent > 3.0 {
            ascent = 0.9;
            descent = 0.25;
        }
        let underline = hb
            .underline_metrics()
            .map(|m| (-(m.position as f32) / upem, m.thickness as f32 / upem))
            .filter(|(position, thickness)| *position > 0.0 && *position < 0.4 && *thickness > 0.0 && *thickness < 0.2)
            .unwrap_or((0.1, 0.055));
        let strike = hb
            .strikeout_metrics()
            .map(|m| m.position as f32 / upem)
            .filter(|position| *position > 0.1 && *position < 0.6)
            .unwrap_or(0.26);
        let advance = |c: char| {
            let glyph = hb.glyph_index(c)?;
            Some((glyph.0, hb.glyph_hor_advance(glyph)? as f32 / upem))
        };
        let hyphen = advance('-').or_else(|| advance('\u{2010}'));
        let space = advance(' ').map(|(_, width)| width).filter(|width| *width > 0.05).unwrap_or(0.28);
        let pictures = hb.tables().sbix.is_some() || hb.tables().cbdt.is_some();
        #[cfg(target_vendor = "apple")]
        let system = Self::of_the_system(&hb, &family, weight.is_some_and(|weight| weight >= 600.0), upem);
        Some(Self {
            family,
            hb,
            upem,
            ascent,
            descent,
            underline,
            strike,
            hyphen,
            space,
            outlines: RwLock::default(),
            pictures,
            #[cfg(target_vendor = "apple")]
            system,
            bitmaps: RwLock::default(),
        })
    }

    /// The Chinese font of Apple's newer systems, whose outlines are in a table only the system reads.
    #[cfg(target_vendor = "apple")]
    fn of_the_system(hb: &rustybuzz::Face, family: &str, bold: bool, upem: f32) -> Option<crate::system_font::SystemFont> {
        hb.raw_face().table(ttf_parser::Tag::from_bytes(b"hvgl"))?;
        let region = family.strip_prefix(".PingFang UI ").or_else(|| family.strip_prefix("PingFang "))?;
        let name = format!("PingFang{region}-{}", if bold { "Semibold" } else { "Regular" });
        // Its glyphs are asked for by the numbers they have in the file: both have to be the same font.
        crate::system_font::SystemFont::named(&name, upem)
            .filter(|font| ['一', '的', '。', 'a'].into_iter().all(|c| font.glyph(c) == hb.glyph_index(c).map(|glyph| glyph.0)))
    }

    /// The picture of a glyph for type of `size` pixels, where the face has one.
    pub(crate) fn bitmap(&self, glyph: u16, size: f32) -> Option<Arc<Bitmap>> {
        if !self.pictures {
            return None;
        }
        let wanted = size.ceil().clamp(1.0, 4096.0) as u16;
        let image = self.hb.glyph_raster_image(ttf_parser::GlyphId(glyph), wanted)?;
        let key = (glyph, image.pixels_per_em);
        if let Some(found) = self.bitmaps.read().unwrap_or_else(|e| e.into_inner()).get(&key) {
            return found.clone();
        }
        let bitmap = (image.format == ttf_parser::RasterImageFormat::PNG && image.pixels_per_em > 0)
            .then(|| std::panic::catch_unwind(|| image::load_from_memory_with_format(image.data, image::ImageFormat::Png).ok()).ok().flatten())
            .flatten()
            .map(|picture| {
                let picture = picture.into_rgba8();
                let (width, height) = picture.dimensions();
                Arc::new(Bitmap {
                    picture: crate::pictures::Decoded { width, height, rgba: picture.into_raw(), opaque: false },
                    x: image.x as f32,
                    y: image.y as f32,
                    em: image.pixels_per_em as f32,
                })
            })
            .filter(|bitmap| bitmap.picture.width > 0 && bitmap.picture.height > 0);
        let mut bitmaps = self.bitmaps.write().unwrap_or_else(|e| e.into_inner());
        if bitmaps.len() > 512 {
            bitmaps.clear();
        }
        bitmaps.insert(key, bitmap.clone());
        bitmap
    }

    pub(crate) fn has(&self, c: char) -> bool {
        self.hb.glyph_index(c).is_some()
    }

    pub(crate) fn outline(&self, glyph: u16) -> Option<Arc<Outline>> {
        if let Some(found) = self.outlines.read().unwrap_or_else(|e| e.into_inner()).get(&glyph) {
            return found.clone();
        }
        let mut builder = Builder(tiny_skia::PathBuilder::new());
        let outline = self
            .hb
            .outline_glyph(ttf_parser::GlyphId(glyph), &mut builder)
            .and_then(|_| builder.0.finish());
        #[cfg(target_vendor = "apple")]
        let outline = outline.or_else(|| self.system.as_ref()?.outline(glyph));
        let outline = outline.map(|path| Arc::new(Outline { path }));
        self.outlines.write().unwrap_or_else(|e| e.into_inner()).insert(glyph, outline.clone());
        outline
    }
}

/// A face, and what has to be made up because the family has no such face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Font {
    pub face: u32,
    /// Thicken the outlines: there is no bold face.
    pub embolden: bool,
    /// Slant the outlines: there is no italic face.
    pub slant: bool,
}

impl Font {
    /// No font has the character: a small box is drawn.
    pub(crate) const MISSING: Font = Font { face: u32::MAX, embolden: false, slant: false };

    pub(crate) fn is_missing(self) -> bool {
        self.face == u32::MAX
    }
}

/// The faces one style of text is set in, by writing, in the order they are tried.
pub(crate) struct Stack {
    latin: Vec<Font>,
    simplified: Vec<Font>,
    traditional: Vec<Font>,
    japanese: Vec<Font>,
    korean: Vec<Font>,
    bold: bool,
    italic: bool,
    chosen: Chosen,
}

/// The fonts characters were given, so that each is looked for once: a book asks millions of
/// times, from every thread, for a few hundred characters. One table for each way of asking,
/// in pages of 256 characters that are made when they are needed.
struct Chosen(Vec<OnceLock<Box<[AtomicU32; 256]>>>);

impl Chosen {
    /// The characters up to here are kept: those behind are rare.
    const END: usize = 0x20000;
    /// Says that an entry was made. The others are the face, and whether to embolden and slant.
    const KNOWN: u32 = 1 << 31;
    const EMBOLDEN: u32 = 1 << 30;
    const SLANT: u32 = 1 << 29;
    const FACE: u32 = Self::SLANT - 1;

    fn new() -> Self {
        Self((0..Self::END / 256 * 8).map(|_| OnceLock::new()).collect())
    }

    fn entry(&self, c: char, region: Region, square: bool) -> Option<&AtomicU32> {
        let c = c as usize;
        let way = region as usize * 2 + usize::from(square);
        let page = (c < Self::END).then(|| self.0.get(way * (Self::END / 256) + c / 256))??;
        Some(&page.get_or_init(|| Box::new([const { AtomicU32::new(0) }; 256]))[c % 256])
    }

    fn pack(font: Font) -> u32 {
        let face = if font.is_missing() { Self::FACE } else { font.face };
        Self::KNOWN | if font.embolden { Self::EMBOLDEN } else { 0 } | if font.slant { Self::SLANT } else { 0 } | face
    }

    fn unpack(entry: u32) -> Option<Font> {
        if entry & Self::KNOWN == 0 {
            return None;
        }
        let face = entry & Self::FACE;
        let face = if face == Self::FACE { Font::MISSING.face } else { face };
        Some(Font { face, embolden: entry & Self::EMBOLDEN != 0, slant: entry & Self::SLANT != 0 })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct StackKey {
    choice: Choice,
    mono: bool,
    bold: bool,
    italic: bool,
}

pub(crate) struct Fonts {
    db: Mutex<fontdb::Database>,
    faces: RwLock<Vec<&'static Face>>,
    opened: Mutex<Opened>,
    stacks: Mutex<HashMap<StackKey, Arc<Stack>>>,
    /// Faces outside the stacks that had a character once: tried first for the next one.
    recent: RwLock<Vec<u32>>,
    fallback: RwLock<HashMap<char, Option<u32>>>,
    /// Every face of the system, the likely ones first.
    order: Vec<fontdb::ID>,
    /// For every face of `order`, which runs of 256 characters it has any of: made when a
    /// character is first looked for outside the stacks.
    coverage: OnceLock<Vec<[u64; BLOCKS]>>,
    names: Mutex<Vec<String>>,
    installed: OnceLock<Vec<InstalledFont>>,
}

/// By face and whether its bold is asked for: the face and whether it is that bold.
type Opened = HashMap<(fontdb::ID, bool), Option<(u32, bool)>>;

/// Runs of 256 characters, in words of 64 bits.
const BLOCKS: usize = 0x110000 / 256 / 64;

fn coverage(db: &fontdb::Database, id: fontdb::ID) -> [u64; BLOCKS] {
    let mut blocks = [0u64; BLOCKS];
    db.with_face_data(id, |data, index| {
        let Ok(face) = ttf_parser::Face::parse(data, index) else { return };
        let Some(cmap) = face.tables().cmap else { return };
        for subtable in cmap.subtables {
            if subtable.is_unicode() {
                subtable.codepoints(|c| {
                    let block = (c >> 8) as usize;
                    if block < BLOCKS * 64 {
                        blocks[block / 64] |= 1 << (block % 64);
                    }
                });
            }
        }
    });
    blocks
}

pub(crate) fn fonts() -> &'static Fonts {
    static FONTS: OnceLock<Fonts> = OnceLock::new();
    FONTS.get_or_init(Fonts::load)
}

impl Fonts {
    fn load() -> Self {
        let mut db = fontdb::Database::new();
        #[cfg(not(target_os = "ios"))]
        db.load_system_fonts();
        #[cfg(target_os = "ios")]
        {
            let (folders, files) = crate::system_font::phone_fonts();
            folders.iter().for_each(|folder| db.load_fonts_dir(folder));
            files.iter().for_each(|file| { let _ = db.load_font_file(file); });
        }
        // What `load_system_fonts` leaves out on some systems; a directory read twice costs
        // nothing, its files are skipped.
        let known = |db: &fontdb::Database, name: &str| db.faces().any(|face| face.families.iter().any(|f| f.0 == name));
        if cfg!(target_os = "macos") {
            if !known(&db, "Georgia") {
                db.load_fonts_dir("/System/Library/Fonts/Supplemental");
            }
            if !known(&db, "PingFang SC") {
                for path in [
                    "/System/Library/Fonts/PingFang.ttc",
                    "/System/Library/PrivateFrameworks/FontServices.framework/Versions/A/Resources/Reserved/PingFangUI.ttc",
                    "/System/Library/PrivateFrameworks/FontServices.framework/Resources/Reserved/PingFangUI.ttc",
                ] {
                    if db.load_font_file(path).is_ok() && known(&db, "PingFang SC") {
                        break;
                    }
                }
            }
        }

        let mut order: Vec<(usize, fontdb::ID)> = db
            .faces()
            .filter(|face| !face.families.iter().any(|f| f.0.contains("LastResort")))
            .map(|face| {
                let name = face.families.first().map(|f| f.0.as_str()).unwrap_or("");
                let first = FALLBACK_FIRST.iter().position(|n| *n == name).unwrap_or(FALLBACK_FIRST.len());
                let plain = face.style == fontdb::Style::Normal && (350..=500).contains(&face.weight.0);
                let emoji = name.contains("Emoji");
                (first * 4 + usize::from(!plain) * 2 + usize::from(emoji) * 100, face.id)
            })
            .collect();
        order.sort_by_key(|(rank, _)| *rank);

        Self {
            db: Mutex::new(db),
            faces: RwLock::default(),
            opened: Mutex::default(),
            stacks: Mutex::default(),
            recent: RwLock::default(),
            fallback: RwLock::default(),
            order: order.into_iter().map(|(_, id)| id).collect(),
            coverage: OnceLock::new(),
            names: Mutex::default(),
            installed: OnceLock::new(),
        }
    }

    pub(crate) fn face(&self, index: u32) -> Option<&'static Face> {
        self.faces.read().unwrap_or_else(|e| e.into_inner()).get(index as usize).copied()
    }

    /// Every face that was opened, for drawing a page without asking for each glyph.
    pub(crate) fn faces(&self) -> Vec<&'static Face> {
        self.faces.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Opens a face of the system: its number, and whether it is a bold one. With `bold`, a
    /// face that can be any weight is opened as a bold one.
    fn open(&self, id: fontdb::ID, bold: bool) -> Option<(u32, bool)> {
        let mut opened = self.opened.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(found) = opened.get(&(id, bold)) {
            return *found;
        }
        let made = (|| {
            let mut db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            let info = db.face(id)?;
            let family = info.families.first().map(|f| f.0.clone()).unwrap_or_default();
            let weight = info.weight.0;
            // The file of the font is mapped and stays mapped: the faces are kept for as long
            // as the program runs. The fonts of the system do not change under it.
            let (data, index) = unsafe { db.make_shared_face_data(id) }?;
            drop(db);
            let data: &'static [u8] = (*Box::leak(Box::new(data))).as_ref().as_ref();
            let mut is_bold = weight >= 600;
            let mut variation = None;
            if bold && !is_bold {
                let face = ttf_parser::Face::parse(data, index).ok()?;
                let axis = face.variation_axes().into_iter().find(|axis| axis.tag == ttf_parser::Tag::from_bytes(b"wght"));
                if let Some(axis) = axis.filter(|axis| axis.max_value >= 600.0) {
                    variation = Some(axis.max_value.min(700.0));
                    is_bold = true;
                }
            }
            if variation.is_none() && bold && opened.contains_key(&(id, false)) {
                // The same face as the one opened without `bold`.
                return opened.get(&(id, false)).copied().flatten();
            }
            let face: &'static Face = Box::leak(Box::new(Face::new(family, data, index, variation)?));
            let mut faces = self.faces.write().unwrap_or_else(|e| e.into_inner());
            faces.push(face);
            Some((faces.len() as u32 - 1, is_bold))
        })();
        opened.insert((id, bold), made);
        made
    }

    fn family(&self, names: &[&str], bold: bool, italic: bool, slant: bool) -> Vec<Font> {
        let mut found = Vec::new();
        for name in names {
            let query = fontdb::Query {
                families: &[fontdb::Family::Name(name)],
                weight: if bold { fontdb::Weight::BOLD } else { fontdb::Weight::NORMAL },
                stretch: fontdb::Stretch::Normal,
                style: if italic { fontdb::Style::Italic } else { fontdb::Style::Normal },
            };
            let matched = {
                let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                db.query(&query).and_then(|id| db.face(id).map(|info| (id, info.style != fontdb::Style::Normal)))
            };
            let Some((id, is_italic)) = matched else { continue };
            let Some((face, is_bold)) = self.open(id, bold) else { continue };
            let font = Font { face, embolden: bold && !is_bold, slant: slant && italic && !is_italic };
            if !found.contains(&font) {
                found.push(font);
            }
        }
        found
    }

    pub(crate) fn choice(&self, family: Family, font: &str) -> Choice {
        let font = font.trim();
        if font.is_empty() {
            return family.into();
        }
        let mut names = self.names.lock().unwrap_or_else(|e| e.into_inner());
        let index = names.iter().position(|name| name == font).unwrap_or_else(|| {
            names.push(font.to_owned());
            names.len() - 1
        });
        Choice { family, font: index as u32 + 1 }
    }

    pub(crate) fn installed(&self) -> &[InstalledFont] {
        self.installed.get_or_init(|| {
            // One face speaks for its family. The database is not held while the fonts are read.
            let mut found = std::collections::BTreeMap::new();
            {
                let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                for face in db.faces() {
                    let Some((name, _)) = face.families.first() else { continue };
                    // A name with a point is the system's own, not for others to use.
                    if name.starts_with('.') || name.contains("LastResort") || name.contains("Emoji") || found.contains_key(name) {
                        continue;
                    }
                    let native = face.families.iter().map(|(name, _)| name).find(|name| !name.is_ascii()).cloned().unwrap_or_default();
                    found.insert(name.clone(), (face.id, native));
                }
            }
            let read: Vec<_> = found.into_iter().collect();
            use rayon::prelude::*;
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner()).clone();
            read.into_par_iter()
                .filter_map(|(name, (id, native))| {
                    let (latin, east) = db.with_face_data(id, |data, index| {
                        let face = ttf_parser::Face::parse(data, index).ok()?;
                        let has = |c| face.glyph_index(c).is_some();
                        // A font of signs may keep them where the letters are.
                        let letters = !face.tables().cmap.is_some_and(|cmap| cmap.subtables.into_iter().all(|table| !table.is_unicode()));
                        Some((letters && has('a') && has('e'), has('一') || has('あ') || has('가')))
                    })??;
                    (latin || east).then_some(InstalledFont { name, native, east })
                })
                .collect()
        })
    }

    pub(crate) fn stack(&self, choice: impl Into<Choice>, mono: bool, bold: bool, italic: bool) -> Arc<Stack> {
        let choice = choice.into();
        let family = choice.family;
        let key = StackKey { choice, mono, bold, italic };
        if let Some(stack) = self.stacks.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
            return stack.clone();
        }
        let serif = family == Family::Serif && !mono;
        let latin = if mono {
            MONO
        } else if serif {
            SERIF_LATIN
        } else {
            SANS_LATIN
        };
        let mut latin = self.family(latin, bold, italic, true);
        if mono {
            // A system without any of the typewriter faces still sets code in something.
            latin.extend(self.family(SANS_LATIN, bold, italic, true));
            latin.extend(self.family(SERIF_LATIN, bold, italic, true));
        } else {
            latin.extend(self.family(if serif { SANS_LATIN } else { SERIF_LATIN }, bold, italic, true));
        }
        // East Asian type is not slanted: where a family has no italic, the upright is used.
        let pick = |a: &[&str], b: &[&str]| {
            let mut fonts = self.family(if serif { a } else { b }, bold, italic, false);
            fonts.extend(self.family(if serif { b } else { a }, bold, italic, false));
            fonts
        };
        // The font chosen by name goes before the others, for the writings it has: the marks that
        // Latin and Chinese share come from one of the font around them.
        let named = choice.font.checked_sub(1).filter(|_| !mono).and_then(|index| {
            self.names.lock().unwrap_or_else(|e| e.into_inner()).get(index as usize).cloned()
        });
        let named = |letter: char, slant: bool, others: Vec<Font>| {
            let Some(name) = named.as_deref() else { return others };
            let mut fonts = self.family(&[name], bold, italic, slant);
            fonts.retain(|font| self.face(font.face).is_some_and(|face| face.has(letter)));
            fonts.extend(others);
            fonts
        };
        let stack = Arc::new(Stack {
            latin: named('a', true, latin),
            simplified: named('这', false, pick(SERIF_SC, SANS_SC)),
            traditional: named('這', false, pick(SERIF_TC, SANS_TC)),
            japanese: named('の', false, pick(SERIF_JP, SANS_JP)),
            korean: named('한', false, pick(SERIF_KR, SANS_KR)),
            bold,
            italic,
            chosen: Chosen::new(),
        });
        self.stacks.lock().unwrap_or_else(|e| e.into_inner()).insert(key, stack.clone());
        stack
    }

    /// Any face of the system with the character.
    fn any(&self, c: char) -> Option<u32> {
        if let Some(found) = self.fallback.read().unwrap_or_else(|e| e.into_inner()).get(&c) {
            return *found;
        }
        // The pictures of an emoji font come before the outlines another font may have.
        let emoji = c as u32 >= 0x1F000;
        let recent = self.recent.read().unwrap_or_else(|e| e.into_inner()).clone();
        let known = |pictures: bool| {
            recent.iter().copied().find(|face| self.face(*face).is_some_and(|face| face.has(c) && (!pictures || face.pictures)))
        };
        let mut found = if emoji { known(true) } else { known(false) };
        if found.is_none() {
            let candidate = {
                let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                // Threads of their own: the pool that lays the book out may be waiting for
                // the fonts this thread holds.
                let coverage = self.coverage.get_or_init(|| {
                    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
                    let chunk = self.order.len().div_ceil(threads).max(1);
                    let db = &*db;
                    std::thread::scope(|scope| {
                        let workers: Vec<_> = self
                            .order
                            .chunks(chunk)
                            .map(|ids| scope.spawn(move || ids.iter().map(|id| coverage(db, *id)).collect::<Vec<_>>()))
                            .collect();
                        workers.into_iter().flat_map(|worker| worker.join().unwrap_or_default()).collect()
                    })
                });
                let block = (c as u32 >> 8) as usize;
                let has_block = |index: usize| coverage.get(index).is_some_and(|blocks| blocks[block / 64] & (1 << (block % 64)) != 0);
                let with_glyph: Vec<fontdb::ID> =
                    self.order.iter().copied().enumerate().filter(|(index, _)| has_block(*index)).map(|(_, id)| id).collect();
                let is_emoji = |id: &fontdb::ID| db.face(*id).is_some_and(|info| info.families.iter().any(|f| f.0.contains("Emoji")));
                let first = with_glyph.iter().copied().filter(|id| emoji && is_emoji(id));
                let rest = with_glyph.iter().copied().filter(|id| !(emoji && is_emoji(id)));
                first.chain(rest).find(|id| {
                    db.with_face_data(*id, |data, index| {
                        ttf_parser::Face::parse(data, index).is_ok_and(|face| {
                            face.glyph_index(c).is_some_and(|glyph| {
                                if face.glyph_raster_image(glyph, 64).is_some() {
                                    return true;
                                }
                                // A glyph without an outline (a picture of an emoji) cannot be drawn.
                                struct Nothing;
                                impl ttf_parser::OutlineBuilder for Nothing {
                                    fn move_to(&mut self, _: f32, _: f32) {}
                                    fn line_to(&mut self, _: f32, _: f32) {}
                                    fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {}
                                    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
                                    fn close(&mut self) {}
                                }
                                face.outline_glyph(glyph, &mut Nothing).is_some()
                            })
                        })
                    })
                    .unwrap_or(false)
                })
            };
            found = candidate.and_then(|id| self.open(id, false)).map(|(face, _)| face).or_else(|| known(false));
            if let Some(face) = found {
                let mut recent = self.recent.write().unwrap_or_else(|e| e.into_inner());
                if !recent.contains(&face) {
                    recent.push(face);
                }
            }
        }
        self.fallback.write().unwrap_or_else(|e| e.into_inner()).insert(c, found);
        found
    }

    /// The families a setting leads to on this system, for telling what a book is set in.
    pub(crate) fn report(&self, family: Family) -> Vec<(&'static str, String)> {
        let name = |fonts: &[Font]| {
            fonts.first().and_then(|font| self.face(font.face)).map(|face| face.family.clone()).unwrap_or_else(|| "(none)".to_string())
        };
        let body = self.stack(family, false, false, false);
        let mono = self.stack(family, true, false, false);
        vec![
            ("latin", name(&body.latin)),
            ("simplified chinese", name(&body.simplified)),
            ("traditional chinese", name(&body.traditional)),
            ("japanese", name(&body.japanese)),
            ("korean", name(&body.korean)),
            ("mono", name(&mono.latin)),
        ]
    }
}

impl Stack {
    /// The font a character is set in. `square` says the text around it is East Asian, so
    /// that the punctuation both writings share comes from the East Asian font.
    pub(crate) fn pick(&self, c: char, region: Region, square: bool) -> Font {
        let entry = self.chosen.entry(c, region, square);
        if let Some(font) = entry.and_then(|entry| Chosen::unpack(entry.load(Ordering::Relaxed))) {
            return font;
        }
        let font = self.look_for(c, region, square);
        if let Some(entry) = entry {
            entry.store(Chosen::pack(font), Ordering::Relaxed);
        }
        font
    }

    fn look_for(&self, c: char, region: Region, square: bool) -> Font {
        // A character of a private use area means what the font of its book says, and that
        // font is not here: whatever a font of the system draws for it would be wrong.
        if matches!(c as u32, 0xE000..=0xF8FF | 0xF0000..=0x10FFFF) {
            return Font::MISSING;
        }
        let fonts = fonts();
        let has = |font: &Font| fonts.face(font.face).is_some_and(|face| face.has(c));
        let asian = [&self.simplified, &self.traditional, &self.japanese, &self.korean];
        let home = match region {
            Region::Simplified => 0,
            Region::Traditional => 1,
            Region::Japanese => 2,
            Region::Korean => 3,
        };
        let first = if chars::is_hangul(c) {
            3
        } else if chars::is_kana(c) {
            2
        } else {
            home
        };
        let east = chars::is_cjk(c) || (square && chars::is_shared_punctuation(c));
        let mut order: Vec<&Vec<Font>> = Vec::with_capacity(6);
        if !east {
            order.push(&self.latin);
        }
        order.push(asian[first]);
        if first != home {
            order.push(asian[home]);
        }
        for (index, list) in asian.iter().enumerate() {
            if index != first && index != home {
                order.push(list);
            }
        }
        if east {
            order.push(&self.latin);
        }
        for list in order {
            if let Some(font) = list.iter().find(|font| has(font)) {
                return *font;
            }
        }
        match fonts.any(c) {
            Some(face) => Font {
                face,
                embolden: self.bold && !fonts.face(face).is_some_and(|f| f.hb.is_bold()),
                slant: self.italic && !chars::is_cjk(c),
            },
            None => Font::MISSING,
        }
    }

    /// The face the measures of a line are taken from.
    pub(crate) fn primary(&self, east: bool) -> Option<&'static Face> {
        let lists: [&Vec<Font>; 5] = if east {
            [&self.simplified, &self.traditional, &self.japanese, &self.korean, &self.latin]
        } else {
            [&self.latin, &self.simplified, &self.traditional, &self.japanese, &self.korean]
        };
        lists.iter().find_map(|list| list.first()).and_then(|font| fonts().face(font.face))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chosen_fonts_are_kept() {
        for face in [0, 1, 70_000] {
            for (embolden, slant) in [(false, false), (true, false), (false, true), (true, true)] {
                let font = Font { face, embolden, slant };
                assert_eq!(Chosen::unpack(Chosen::pack(font)), Some(font));
            }
        }
        assert_eq!(Chosen::unpack(Chosen::pack(Font::MISSING)), Some(Font::MISSING));
        assert_eq!(Chosen::unpack(0), None);

        // What is remembered is what was found, for every way of asking.
        let stack = fonts().stack(Family::Serif, false, true, true);
        for region in [Region::Simplified, Region::Traditional, Region::Japanese, Region::Korean] {
            for square in [false, true] {
                for c in ['a', '“', '中', 'の', '한', 'Ж', 'अ', '\u{E000}', '\u{1F600}', '\u{20000}', '\u{10FFFF}'] {
                    let first = stack.pick(c, region, square);
                    assert_eq!(stack.pick(c, region, square), first, "{c:?}");
                    assert_eq!(stack.look_for(c, region, square), first, "{c:?}");
                }
            }
        }
    }
}
