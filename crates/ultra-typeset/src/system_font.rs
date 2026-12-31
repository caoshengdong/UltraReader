//! Fonts of Apple's systems whose outlines only the system itself reads. The Chinese font of an
//! iPhone keeps them in a table of its own, `hvgl`, that no open reader of fonts knows.

use std::ffi::{CStr, c_char, c_void};
use std::path::PathBuf;

type Ref = *const c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
}

/// `CGPathElement`
#[repr(C)]
struct Element {
    kind: i32,
    points: *const Point,
}

const UTF8: u32 = 0x0800_0100;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(object: Ref);
    fn CFStringCreateWithBytes(allocator: Ref, bytes: *const u8, length: isize, encoding: u32, external: u8) -> Ref;
    fn CFStringGetCString(string: Ref, buffer: *mut c_char, size: isize, encoding: u32) -> u8;
    fn CFURLGetFileSystemRepresentation(url: Ref, absolute: u8, buffer: *mut u8, size: isize) -> u8;
}

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    static kCTFontURLAttribute: Ref;
    fn CTFontCreateWithName(name: Ref, size: f64, matrix: Ref) -> Ref;
    fn CTFontCopyPostScriptName(font: Ref) -> Ref;
    fn CTFontCopyAttribute(font: Ref, attribute: Ref) -> Ref;
    fn CTFontGetGlyphsForCharacters(font: Ref, characters: *const u16, glyphs: *mut u16, count: isize) -> bool;
    fn CTFontCreatePathForGlyph(font: Ref, glyph: u16, transform: Ref) -> Ref;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPathApply(path: Ref, info: *mut c_void, each: extern "C" fn(*mut c_void, *const Element));
}

/// An object that is released when it is dropped.
struct Held(Ref);

impl Held {
    fn new(object: Ref) -> Option<Self> {
        (!object.is_null()).then(|| Self(object))
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: the object was handed over with a count of its own, given back once.
        unsafe { CFRelease(self.0) };
    }
}

/// A font of the system at a size of its own.
pub(crate) struct SystemFont(Held);

// SAFETY: a CTFont never changes, and may be used from any thread.
unsafe impl Send for SystemFont {}
unsafe impl Sync for SystemFont {}

extern "C" fn add(builder: *mut c_void, element: *const Element) {
    // SAFETY: `outline` passes its builder, and the system an element with as many points as its
    // kind has.
    unsafe {
        let builder = &mut *builder.cast::<tiny_skia::PathBuilder>();
        let element = &*element;
        let at = |index: usize| {
            let point = *element.points.add(index);
            (point.x as f32, point.y as f32)
        };
        match element.kind {
            0 => builder.move_to(at(0).0, at(0).1),
            1 => builder.line_to(at(0).0, at(0).1),
            2 => builder.quad_to(at(0).0, at(0).1, at(1).0, at(1).1),
            3 => builder.cubic_to(at(0).0, at(0).1, at(1).0, at(1).1, at(2).0, at(2).1),
            _ => builder.close(),
        }
    }
}

impl SystemFont {
    /// The font of that PostScript name, and no other in its place. `size` is what an em measures.
    pub fn named(name: &str, size: f32) -> Option<Self> {
        // SAFETY: the bytes are read during the call; every object is released by its holder.
        unsafe {
            let wanted = Held::new(CFStringCreateWithBytes(std::ptr::null(), name.as_ptr(), name.len() as isize, UTF8, 0))?;
            let font = Self(Held::new(CTFontCreateWithName(wanted.0, f64::from(size), std::ptr::null()))?);
            let found = Held::new(CTFontCopyPostScriptName(font.0.0))?;
            let mut buffer = [0 as c_char; 128];
            let told = CFStringGetCString(found.0, buffer.as_mut_ptr(), buffer.len() as isize, UTF8) != 0;
            (told && CStr::from_ptr(buffer.as_ptr()).to_bytes() == name.as_bytes()).then_some(font)
        }
    }

    /// The file it is in.
    pub fn path(&self) -> Option<PathBuf> {
        let mut buffer = [0u8; 2048];
        // SAFETY: no more is written than there is room for.
        let known = unsafe {
            let url = Held::new(CTFontCopyAttribute(self.0.0, kCTFontURLAttribute))?;
            CFURLGetFileSystemRepresentation(url.0, 1, buffer.as_mut_ptr(), buffer.len() as isize) != 0
        };
        let path = CStr::from_bytes_until_nul(&buffer).ok()?.to_str().ok()?;
        known.then(|| PathBuf::from(path))
    }

    /// The glyph of a character of one unit.
    pub fn glyph(&self, c: char) -> Option<u16> {
        let (unit, mut glyph) = (u16::try_from(u32::from(c)).ok()?, 0);
        // SAFETY: one character is read and one glyph written.
        unsafe { CTFontGetGlyphsForCharacters(self.0.0, &unit, &mut glyph, 1) }.then_some(glyph)
    }

    pub fn outline(&self, glyph: u16) -> Option<tiny_skia::Path> {
        let mut builder = tiny_skia::PathBuilder::new();
        // SAFETY: `add` gets the builder, which outlives the call.
        unsafe {
            let path = Held::new(CTFontCreatePathForGlyph(self.0.0, glyph, std::ptr::null()))?;
            CGPathApply(path.0, (&raw mut builder).cast(), add);
        }
        builder.finish()
    }
}

/// Where the fonts of an iPhone are. In the simulator the whole system is in a folder of the Mac,
/// whose own fonts are not those of the phone.
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) fn phone_fonts() -> (Vec<PathBuf>, Vec<PathBuf>) {
    let system = SystemFont::named("Helvetica", 12.0).and_then(|font| font.path());
    let root = system.as_ref().and_then(|path| path.to_str()?.split_once("/System/Library/").map(|(root, _)| root.to_owned()));
    let folder = PathBuf::from(root.unwrap_or_default() + "/System/Library/Fonts");
    let chinese = SystemFont::named("PingFangSC-Regular", 12.0).and_then(|font| font.path());
    (vec![folder], chinese.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_draws_what_the_file_holds() {
        let font = SystemFont::named("Helvetica", 2048.0).unwrap();
        assert!(SystemFont::named("No Such Font", 12.0).is_none());
        assert!(font.path().unwrap().is_file());
        let glyph = font.glyph('H').unwrap();
        let bounds = font.outline(glyph).unwrap().bounds();
        assert!(bounds.height() > 1300.0 && bounds.height() < 1600.0 && bounds.top().abs() < 20.0, "{bounds:?}");
        assert!(font.outline(font.glyph(' ').unwrap()).is_none());
    }
}
