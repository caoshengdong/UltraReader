//! The fields of a form: what they are, and filling them in. PDFium draws the fields and writes
//! what is filled in into the document it has open, never into its file.

use std::ffi::{c_int, c_ulong};
use std::sync::PoisonError;
use std::sync::atomic::Ordering;

use crate::document::{Document, Page, Pdfium, pdfium};
use crate::sys;
use crate::PageRect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    Check,
    /// One of several, of which one is chosen.
    Radio,
    /// A list that drops down. With `editable` it takes other text too.
    Choice,
    List,
}

/// A field where it lies on its page. One that is on several pages is several of these.
#[derive(Clone, Debug)]
pub struct Field {
    /// Names it on its page, for as long as the file stays the same.
    pub index: i32,
    pub kind: FieldKind,
    /// In 0..1 of the page as it is shown.
    pub rect: PageRect,
    /// What the form says that it is for, else its name.
    pub label: String,
    pub value: String,
    pub options: Vec<String>,
    /// The places of the chosen ones in `options`.
    pub chosen: Vec<usize>,
    pub checked: bool,
    pub multiline: bool,
    pub secret: bool,
    pub editable: bool,
    /// Several of `options` may be chosen.
    pub several: bool,
    /// The most letters it takes, or 0.
    pub most: u32,
}

/// What is filled into a field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Text(String),
    Checked(bool),
    Chosen(Vec<usize>),
}

/// Closes the annotation, which stays on its page.
struct Annotation<'a>(*mut sys::Annotation, &'a Page<'a>);

impl Drop for Annotation<'_> {
    fn drop(&mut self) {
        // SAFETY: the page is loaded, for which the lock is held, and the handle is closed once.
        unsafe { sys::FPDFPage_CloseAnnot(self.0) };
    }
}

impl<'a> Annotation<'a> {
    fn load(page: &'a Page<'a>, index: i32) -> Option<Self> {
        // SAFETY: the page is loaded.
        let handle = unsafe { sys::FPDFPage_GetAnnot(page.get(), index) };
        (!handle.is_null()).then_some(Self(handle, page))
    }
}

/// A page whose fields the form knows.
struct FormPage<'a> {
    page: Page<'a>,
    forms: *mut sys::FormHandle,
}

impl<'a> FormPage<'a> {
    fn load(pdfium: &'a Pdfium, document: &'a Document, index: i32) -> Option<Self> {
        let forms = document.forms_handle()?;
        let page = Page::load(pdfium, document, index)?;
        // SAFETY: the lock is held; the page and the form belong to one document.
        unsafe { sys::FORM_OnAfterLoadPage(page.get(), forms) };
        Some(Self { page, forms })
    }
}

impl Drop for FormPage<'_> {
    fn drop(&mut self) {
        // SAFETY: as in `load`; the page is closed after this.
        unsafe { sys::FORM_OnBeforeClosePage(self.page.get(), self.forms) };
    }
}

/// Reads a text that PDFium gives as UTF-16 with a zero at its end.
fn text(read: impl Fn(*mut u16, c_ulong) -> c_ulong) -> String {
    let bytes = read(std::ptr::null_mut(), 0);
    if bytes <= 2 {
        return String::new();
    }
    let mut units = vec![0u16; bytes as usize / 2 + 1];
    read(units.as_mut_ptr(), bytes);
    let end = units.iter().position(|unit| *unit == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end]).replace("\r\n", "\n").replace('\r', "\n")
}

/// None for what is no field, is hidden, or is not to be changed.
fn read(form: &FormPage<'_>, index: i32) -> Option<Field> {
    const HIDDEN: c_int = 2 | 32;
    const READ_ONLY_MARK: c_int = 64;
    let annotation = Annotation::load(&form.page, index)?;
    let (forms, handle) = (form.forms, annotation.0);
    // SAFETY: the lock is held, the page and the annotation are open, and what the calls write to
    // is alive during them.
    unsafe {
        if sys::FPDFAnnot_GetSubtype(handle) != sys::FPDF_ANNOT_WIDGET
            || sys::FPDFAnnot_GetFlags(handle) & (HIDDEN | READ_ONLY_MARK) != 0 {
            return None;
        }
        let flags = sys::FPDFAnnot_GetFormFieldFlags(forms, handle);
        if flags & 1 != 0 {
            return None;
        }
        let kind = match sys::FPDFAnnot_GetFormFieldType(forms, handle) {
            2 => FieldKind::Check,
            3 => FieldKind::Radio,
            4 => FieldKind::Choice,
            5 => FieldKind::List,
            6 => FieldKind::Text,
            _ => return None,
        };
        let mut area = sys::RectF::default();
        if sys::FPDFAnnot_GetRect(handle, &mut area) == 0 {
            return None;
        }
        let rect = annotation.1.rect(area.left.into(), area.top.into(), area.right.into(), area.bottom.into());
        if rect.width <= 0.0 || rect.height <= 0.0 {
            return None;
        }
        let told = text(|buffer, size| sys::FPDFAnnot_GetFormFieldAlternateName(forms, handle, buffer, size));
        let label = if told.is_empty() {
            text(|buffer, size| sys::FPDFAnnot_GetFormFieldName(forms, handle, buffer, size))
        } else {
            told
        };
        let count = if matches!(kind, FieldKind::Choice | FieldKind::List) { sys::FPDFAnnot_GetOptionCount(forms, handle).max(0) } else { 0 };
        let mut most = 0.0f32;
        sys::FPDFAnnot_GetNumberValue(handle, c"MaxLen".as_ptr(), &mut most);
        Some(Field {
            index, kind, rect, label,
            value: text(|buffer, size| sys::FPDFAnnot_GetFormFieldValue(forms, handle, buffer, size)),
            options: (0..count)
                .map(|option| text(|buffer, size| sys::FPDFAnnot_GetOptionLabel(forms, handle, option, buffer, size))).collect(),
            chosen: (0..count).filter(|option| sys::FPDFAnnot_IsOptionSelected(forms, handle, *option) != 0).map(|option| option as usize).collect(),
            checked: matches!(kind, FieldKind::Check | FieldKind::Radio) && sys::FPDFAnnot_IsChecked(forms, handle) != 0,
            multiline: kind == FieldKind::Text && flags & (1 << 12) != 0,
            secret: kind == FieldKind::Text && flags & (1 << 13) != 0,
            editable: kind == FieldKind::Choice && flags & (1 << 18) != 0,
            several: kind == FieldKind::List && flags & (1 << 21) != 0,
            most: most.clamp(0.0, 1e6) as u32,
        })
    }
}

impl Document {
    /// Whether it has a form that PDFium shows.
    pub fn has_form(&self) -> bool {
        self.forms_handle().is_some()
    }

    /// The fields of a page that can be filled in, in the order of the file.
    pub fn fields(&self, page: i32) -> Vec<Field> {
        let pdfium = pdfium();
        let Some(form) = FormPage::load(&pdfium, self, page) else { return Vec::new() };
        // SAFETY: the page is loaded.
        let count = unsafe { sys::FPDFPage_GetAnnotCount(form.page.get()) };
        (0..count).filter_map(|index| read(&form, index)).collect()
    }

    /// Fills a field in. The file stays as it is: see [`Document::save_with_marks`].
    pub fn fill(&self, page: i32, index: i32, answer: &Answer) -> Result<(), String> {
        let pdfium = pdfium();
        self.fill_locked(&pdfium, page, index, answer)?;
        let mut filled = self.filled.lock().unwrap_or_else(PoisonError::into_inner);
        filled.retain(|(on, which, _)| (*on, *which) != (page, index));
        filled.push((page, index, answer.clone()));
        self.changed.store(true, Ordering::Relaxed);
        Ok(())
    }

    /// What was filled in, in its order.
    pub(crate) fn answers(&self) -> Vec<(i32, i32, Answer)> {
        self.filled.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub(crate) fn fill_locked(&self, pdfium: &Pdfium, page: i32, index: i32, answer: &Answer) -> Result<(), String> {
        let failed = || "无法填写这一栏".to_owned();
        let form = FormPage::load(pdfium, self, page).ok_or_else(failed)?;
        let field = read(&form, index).ok_or_else(failed)?;
        let annotation = Annotation::load(&form.page, index).ok_or_else(failed)?;
        let (forms, page) = (form.forms, form.page.get());
        // SAFETY: the lock is held, the page and the annotation are open, and the text ends with a zero.
        unsafe {
            if sys::FORM_SetFocusedAnnot(forms, annotation.0) == 0 {
                return Err(failed());
            }
            let done = match answer {
                Answer::Text(text) if field.kind == FieldKind::Text || field.editable => {
                    let text = if field.multiline { text.replace('\n', "\r") } else { text.replace(['\r', '\n'], " ") };
                    let units: Vec<u16> = text.encode_utf16().filter(|unit| *unit != 0).chain([0]).map(u16::to_le).collect();
                    sys::FORM_SelectAllText(forms, page);
                    sys::FORM_ReplaceSelection(forms, page, units.as_ptr());
                    true
                }
                // A space is what the keyboard toggles such a field with.
                Answer::Checked(on) if matches!(field.kind, FieldKind::Check | FieldKind::Radio) =>
                    *on == field.checked || sys::FORM_OnChar(forms, page, 32, 0) != 0,
                Answer::Chosen(chosen) if !field.options.is_empty() && chosen.iter().all(|option| *option < field.options.len()) => {
                    if field.kind == FieldKind::List {
                        for option in (0..field.options.len()).filter(|option| !chosen.contains(option)) {
                            sys::FORM_SetIndexSelected(forms, page, option as c_int, 0);
                        }
                    }
                    chosen.iter().all(|option| sys::FORM_SetIndexSelected(forms, page, *option as c_int, 1) != 0)
                }
                _ => false,
            };
            // What was written is taken over when the field is left.
            sys::FORM_ForceToKillFocus(forms);
            if done { Ok(()) } else { Err(failed()) }
        }
    }
}

/// Forms of the older kind may carry a second one, XFA, that some readers show instead. It knows
/// nothing of what was filled in, so its name is made one that no reader looks for.
pub(crate) fn hide_xfa(bytes: &mut [u8]) {
    let find = |bytes: &[u8], what: &[u8], from: usize| bytes[from..].windows(what.len()).position(|part| part == what).map(|at| at + from);
    let mut from = 0;
    while let Some(at) = find(bytes, b"/XFA", from) {
        from = at + 4;
        let start = bytes[..at].windows(4).rposition(|part| part == b" obj");
        let Some((start, end)) = start.zip(find(bytes, b"endobj", at)) else { continue };
        let object = &bytes[start..end];
        let own = object.windows(7).any(|part| part == b"/Fields") && !object.windows(6).any(|part| part == b"stream");
        if own && bytes.get(at + 4).is_some_and(|next| !next.is_ascii_alphanumeric()) {
            bytes[at + 3] = b'_';
        }
    }
}
