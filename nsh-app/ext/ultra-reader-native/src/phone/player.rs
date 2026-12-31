//! What the lock screen and the headphones know of the reading aloud, and what they ask for.

use std::cell::{Cell, RefCell};
use std::ptr::{self, NonNull};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send};
use objc2_foundation::{NSData, NSMutableDictionary, NSNotification, NSNumber, NSSize, NSString};
use serde_json::Value;

use super::Mail;

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVAudioSessionCategoryPlayback: &'static NSString;
    static AVAudioSessionModeSpokenAudio: &'static NSString;
    static AVAudioSessionInterruptionNotification: &'static NSString;
    static AVAudioSessionInterruptionTypeKey: &'static NSString;
    static AVAudioSessionInterruptionOptionKey: &'static NSString;
    static AVAudioSessionRouteChangeNotification: &'static NSString;
    static AVAudioSessionRouteChangeReasonKey: &'static NSString;
}

#[link(name = "MediaPlayer", kind = "framework")]
unsafe extern "C" {
    static MPMediaItemPropertyTitle: &'static NSString;
    static MPMediaItemPropertyArtist: &'static NSString;
    static MPMediaItemPropertyAlbumTitle: &'static NSString;
    static MPMediaItemPropertyArtwork: &'static NSString;
    static MPNowPlayingInfoPropertyPlaybackRate: &'static NSString;
}

/// `play`, `pause`, `toggle`, `next`, `previous`, `interrupted` and `resume`.
pub static COMMANDS: Mail<&'static str> = Mail::new();

thread_local! {
    static READY: Cell<bool> = const { Cell::new(false) };
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    /// The cover shown last and the picture made of it.
    static COVER: RefCell<(String, Option<Retained<AnyObject>>)> = const { RefCell::new((String::new(), None)) };
}

/// Shows what is read aloud: `{title, author, chapter, cover, playing}` as JSON, or nothing for an empty text.
pub fn show(what: String) {
    DispatchQueue::main().exec_async(move || {
        let Ok(what) = serde_json::from_str::<Value>(&what) else { return hide() };
        listen();
        activate();
        tell(&what);
    });
}

fn session() -> Retained<AnyObject> {
    // SAFETY: AVAudioSession's documented API.
    unsafe { msg_send![class!(AVAudioSession), sharedInstance] }
}

/// Sound that goes on while the screen is locked and that others make room for.
fn activate() {
    if ACTIVE.get() {
        return;
    }
    // SAFETY: AVAudioSession's documented API.
    unsafe {
        let session = session();
        let nothing: *mut *mut AnyObject = ptr::null_mut();
        let _: Bool = msg_send![&session, setCategory: AVAudioSessionCategoryPlayback, mode: AVAudioSessionModeSpokenAudio, options: 0usize, error: nothing];
        let done: Bool = msg_send![&session, setActive: true, error: nothing];
        ACTIVE.set(done.as_bool());
    }
}

fn center() -> Retained<AnyObject> {
    // SAFETY: MPNowPlayingInfoCenter's documented API.
    unsafe { msg_send![class!(MPNowPlayingInfoCenter), defaultCenter] }
}

fn hide() {
    if !READY.get() {
        return;
    }
    // SAFETY: documented API; 1 is AVAudioSessionSetActiveOptionNotifyOthersOnDeactivation.
    unsafe {
        let _: () = msg_send![&center(), setNowPlayingInfo: None::<&AnyObject>];
        if ACTIVE.replace(false) {
            let _: Bool = msg_send![&session(), setActive: false, withOptions: 1usize, error: ptr::null_mut::<*mut AnyObject>()];
        }
    }
}

/// A cover as the lock screen takes it.
fn artwork(cover: &str) -> Option<Retained<AnyObject>> {
    let data = STANDARD.decode(cover.split_once(";base64,")?.1).ok()?;
    // SAFETY: documented API of UIImage and MPMediaItemArtwork; the block is copied by the latter.
    unsafe {
        let image: Option<Retained<AnyObject>> = msg_send![class!(UIImage), imageWithData: &*NSData::with_bytes(&data)];
        let image = image?;
        let size: NSSize = msg_send![&image, size];
        let give = RcBlock::new(move |_wanted: NSSize| Retained::as_ptr(&image).cast_mut());
        let new: objc2::rc::Allocated<AnyObject> = msg_send![class!(MPMediaItemArtwork), alloc];
        msg_send![new, initWithBoundsSize: size, requestHandler: &*give]
    }
}

fn tell(what: &Value) {
    let text = |name: &str| what[name].as_str().unwrap_or_default();
    let info: Retained<NSMutableDictionary<NSString, AnyObject>> = NSMutableDictionary::new();
    let put = |key: &NSString, value: &AnyObject| {
        // SAFETY: a dictionary with the documented keys and the kinds of values they take.
        let _: () = unsafe { msg_send![&info, setObject: value, forKey: key] };
    };
    let picture = COVER.with_borrow_mut(|(known, picture)| {
        if known != text("cover") {
            text("cover").clone_into(known);
            *picture = artwork(known);
        }
        picture.clone()
    });
    let playing = what["playing"].as_bool().unwrap_or(false);
    // SAFETY: constants of the frameworks, and documented API; 1 is playing and 2 paused.
    unsafe {
        // The line in the middle is the chapter where there is one: the book stands below it.
        let (first, second) = if text("chapter").is_empty() { (text("title"), text("author")) } else { (text("chapter"), text("title")) };
        put(MPMediaItemPropertyTitle, &NSString::from_str(first));
        put(MPMediaItemPropertyArtist, &NSString::from_str(second));
        put(MPMediaItemPropertyAlbumTitle, &NSString::from_str(text("title")));
        put(MPNowPlayingInfoPropertyPlaybackRate, &NSNumber::new_f64(if playing { 1.0 } else { 0.0 }));
        if let Some(picture) = picture {
            put(MPMediaItemPropertyArtwork, &picture);
        }
        let _: () = msg_send![&center(), setNowPlayingInfo: &*info];
        let _: () = msg_send![&center(), setPlaybackState: if playing { 1usize } else { 2usize }];
    }
}

/// Takes the buttons of the lock screen and of headphones, and what the system says about the sound. Once.
fn listen() {
    if READY.replace(true) {
        return;
    }
    // SAFETY: documented API of MPRemoteCommandCenter and NSNotificationCenter, on the main thread. Both copy the
    // blocks; what they return is kept for as long as the app runs.
    unsafe {
        let commands: Retained<AnyObject> = msg_send![class!(MPRemoteCommandCenter), sharedCommandCenter];
        let take = |command: Retained<AnyObject>, name: &'static str| {
            // 0 is MPRemoteCommandHandlerStatusSuccess.
            let handler = RcBlock::new(move |_event: NonNull<AnyObject>| -> isize {
                COMMANDS.send(name);
                0
            });
            let _: Retained<AnyObject> = msg_send![&command, addTargetWithHandler: &*handler];
        };
        take(msg_send![&commands, playCommand], "play");
        take(msg_send![&commands, pauseCommand], "pause");
        take(msg_send![&commands, togglePlayPauseCommand], "toggle");
        take(msg_send![&commands, nextTrackCommand], "next");
        take(msg_send![&commands, previousTrackCommand], "previous");

        let notices: Retained<AnyObject> = msg_send![class!(NSNotificationCenter), defaultCenter];
        let number = |notice: &NSNotification, key: &NSString| -> usize {
            let info: Option<Retained<AnyObject>> = msg_send![notice, userInfo];
            let value: Option<Retained<NSNumber>> = info.and_then(|info| msg_send![&info, objectForKey: key]);
            value.map_or(0, |value| value.as_usize())
        };
        let interrupted = RcBlock::new(move |notice: NonNull<NSNotification>| {
            let notice = notice.as_ref();
            // 1: a call or another app took the sound. 0: it is over, and 1 in the option says to go on.
            if number(notice, AVAudioSessionInterruptionTypeKey) == 1 {
                ACTIVE.set(false);
                COMMANDS.send("interrupted");
            } else if number(notice, AVAudioSessionInterruptionOptionKey) & 1 == 1 {
                COMMANDS.send("resume");
            }
        });
        let moved = RcBlock::new(move |notice: NonNull<NSNotification>| {
            // 2: the headphones were taken off.
            if number(notice.as_ref(), AVAudioSessionRouteChangeReasonKey) == 2 {
                COMMANDS.send("pause");
            }
        });
        let queue: Retained<AnyObject> = msg_send![class!(NSOperationQueue), mainQueue];
        let nobody = None::<&AnyObject>;
        let first: Retained<AnyObject> = msg_send![&notices, addObserverForName: AVAudioSessionInterruptionNotification, object: nobody, queue: &*queue, usingBlock: &*interrupted];
        let second: Retained<AnyObject> = msg_send![&notices, addObserverForName: AVAudioSessionRouteChangeNotification, object: nobody, queue: &*queue, usingBlock: &*moved];
        std::mem::forget((first, second));
    }
}
