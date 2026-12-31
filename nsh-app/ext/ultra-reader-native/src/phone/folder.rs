//! A folder of another app, such as one of iCloud Drive, that the reader chose. What is kept of it is a
//! bookmark: the system gives the folder back for it after a restart too.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::ptr;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use nsh_core::prelude::run_on_main_thread;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, Bool, NSObject};
use objc2::{AnyThread, MainThreadMarker, class, define_class, msg_send};
use objc2_foundation::{NSArray, NSData, NSError, NSObjectProtocol, NSString, NSURL};

use super::Mail;

#[link(name = "UniformTypeIdentifiers", kind = "framework")]
unsafe extern "C" {
    static UTTypeFolder: &'static AnyObject;
}

/// What the text of a chosen folder begins with: `bookmark:<base64>:<name>`.
const MARK: &str = "bookmark:";

static PICKED: Mail<Result<String, String>> = Mail::new();

thread_local! {
    /// The picker holds its delegate weakly.
    static DELEGATE: RefCell<Option<Retained<Delegate>>> = const { RefCell::new(None) };
}

define_class!(
    #[unsafe(super(NSObject))]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    impl Delegate {
        #[unsafe(method(documentPicker:didPickDocumentsAtURLs:))]
        fn did_pick(&self, _picker: &AnyObject, urls: &NSArray<NSURL>) {
            PICKED.send(urls.firstObject().map_or(Ok(String::new()), |url| describe(&url)));
        }

        #[unsafe(method(documentPickerWasCancelled:))]
        fn was_cancelled(&self, _picker: &AnyObject) {
            PICKED.send(Ok(String::new()));
        }

        #[unsafe(method(presentationControllerDidDismiss:))]
        fn did_dismiss(&self, _controller: &AnyObject) {
            PICKED.send(Ok(String::new()));
        }
    }
);

fn failure(error: Option<&NSError>) -> String {
    error.map_or_else(|| "无法读取文件夹".to_owned(), |error| error.localizedDescription().to_string())
}

/// The right to look into a folder, for as long as this is kept.
struct Access(Retained<NSURL>);

impl Access {
    fn to(url: Retained<NSURL>) -> Self {
        // SAFETY: documented; answered by the call below. One that needs no right answers false.
        let given: Bool = unsafe { msg_send![&url, startAccessingSecurityScopedResource] };
        let _ = given;
        Self(url)
    }
}

impl Drop for Access {
    fn drop(&mut self) {
        // SAFETY: documented; without a right it does nothing.
        let _: () = unsafe { msg_send![&self.0, stopAccessingSecurityScopedResource] };
    }
}

fn describe(url: &Retained<NSURL>) -> Result<String, String> {
    let access = Access::to(url.clone());
    let mut error: *mut NSError = ptr::null_mut();
    // SAFETY: documented API of NSURL.
    let bookmark: Option<Retained<NSData>> = unsafe {
        msg_send![&access.0, bookmarkDataWithOptions: 0usize, includingResourceValuesForKeys: None::<&AnyObject>, relativeToURL: None::<&NSURL>, error: &mut error]
    };
    // SAFETY: the error is set when there is no answer.
    let bookmark = bookmark.ok_or_else(|| failure(unsafe { error.as_ref() }))?;
    let name = url.lastPathComponent().map(|name| name.to_string()).unwrap_or_default();
    Ok(format!("{MARK}{}:{name}", STANDARD.encode(bookmark.to_vec())))
}

/// Lets the reader choose a folder. Answers with an empty text when none was chosen.
pub async fn pick() -> Result<String, String> {
    PICKED.clear();
    run_on_main_thread(|| {
        let shown = MainThreadMarker::new().and_then(nsh_platform_ios::presenting_controller).map(|over| {
            // SAFETY: documented API of UIKit, on the main thread.
            unsafe {
                let kinds = NSArray::from_slice(&[UTTypeFolder]);
                let new: Allocated<AnyObject> = msg_send![class!(UIDocumentPickerViewController), alloc];
                let picker: Retained<AnyObject> = msg_send![new, initForOpeningContentTypes: &*kinds, asCopy: false];
                let delegate: Retained<Delegate> = msg_send![Delegate::alloc(), init];
                let _: () = msg_send![&picker, setDelegate: &*delegate];
                let _: () = msg_send![&over, presentViewController: &*picker, animated: true, completion: None::<&block2::Block<dyn Fn()>>];
                let presentation: Option<Retained<AnyObject>> = msg_send![&picker, presentationController];
                if let Some(presentation) = presentation {
                    let _: () = msg_send![&presentation, setDelegate: &*delegate];
                }
                DELEGATE.set(Some(delegate));
            }
        });
        if shown.is_none() {
            PICKED.send(Err("无法读取文件夹".to_owned()));
        }
    }).await.map_err(|error| error.to_string())?;
    PICKED.next().await?
}

/// Does something with the folder that was chosen.
pub fn within<T>(folder: &str, work: impl FnOnce(&Path) -> Result<T, String>) -> Result<T, String> {
    let Some((bookmark, _)) = folder.strip_prefix(MARK).and_then(|rest| rest.split_once(':')) else { return work(Path::new(folder)) };
    let bookmark = STANDARD.decode(bookmark).map_err(|error| error.to_string())?;
    let mut stale = Bool::NO;
    let mut error: *mut NSError = ptr::null_mut();
    // SAFETY: documented API of NSURL; the error is set when there is no answer.
    let url: Option<Retained<NSURL>> = unsafe {
        msg_send![class!(NSURL), URLByResolvingBookmarkData: &*NSData::with_bytes(&bookmark), options: 0usize, relativeToURL: None::<&NSURL>,
            bookmarkDataIsStale: &mut stale, error: &mut error]
    };
    let access = Access::to(url.ok_or_else(|| failure(unsafe { error.as_ref() }))?);
    let path = access.0.path().ok_or_else(|| failure(None))?.to_string();
    work(Path::new(&path))
}

/// Lets the program that keeps the folder in step finish with a file first, and fetch it when it is not here yet.
fn coordinated<T>(path: &Path, writes: bool, work: impl FnOnce(PathBuf) -> std::io::Result<T>) -> std::io::Result<T> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    let work = RefCell::new(Some(work));
    let answer = RefCell::new(None);
    let mut error: *mut NSError = ptr::null_mut();
    let accessor = |place: ptr::NonNull<NSURL>| {
        // SAFETY: the coordinator hands over a URL.
        let place = unsafe { place.as_ref() }.path().map(|path| PathBuf::from(path.to_string())).unwrap_or_default();
        if let Some(work) = work.borrow_mut().take() {
            *answer.borrow_mut() = Some(work(place));
        }
    };
    let accessor = block2::StackBlock::new(accessor);
    // SAFETY: documented API of NSFileCoordinator, which runs the block before it returns; 8 is
    // NSFileCoordinatorWritingForReplacing.
    unsafe {
        let new: Allocated<AnyObject> = msg_send![class!(NSFileCoordinator), alloc];
        let coordinator: Retained<AnyObject> = msg_send![new, initWithFilePresenter: None::<&AnyObject>];
        if writes {
            let _: () = msg_send![&coordinator, coordinateWritingItemAtURL: &*url, options: 8usize, error: &mut error, byAccessor: &*accessor];
        } else {
            let _: () = msg_send![&coordinator, coordinateReadingItemAtURL: &*url, options: 0usize, error: &mut error, byAccessor: &*accessor];
        }
    }
    // SAFETY: the error is set when the block did not run.
    answer.take().unwrap_or_else(|| Err(std::io::Error::other(failure(unsafe { error.as_ref() }))))
}

pub fn read(path: &Path) -> std::io::Result<String> {
    coordinated(path, false, |place| std::fs::read_to_string(place))
}

pub fn write(path: &Path, work: impl FnOnce() -> std::io::Result<()>) -> std::io::Result<()> {
    coordinated(path, true, |_| work())
}
