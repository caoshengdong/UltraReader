//! The voices of the system, through AVSpeechSynthesizer.

use std::cell::RefCell;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject};
use objc2::{ClassType, class, define_class, msg_send, sel};
use objc2_foundation::{NSArray, NSObjectProtocol, NSString};
use serde_json::{Value, json};

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {}

/// What is being said: the number it has, and once it is over whether it was said to its end.
struct Saying {
    turn: u64,
    over: Option<bool>,
}

static SAYING: Mutex<Saying> = Mutex::new(Saying { turn: 0, over: None });
static CHANGED: Condvar = Condvar::new();

struct Synthesizer {
    synthesizer: Retained<AnyObject>,
    /// The synthesizer does not keep it.
    _listener: Retained<Listener>,
    /// The utterance that is said now, and its number.
    current: Option<(Retained<AnyObject>, u64)>,
}

thread_local! {
    static SYNTHESIZER: RefCell<Option<Synthesizer>> = const { RefCell::new(None) };
}

define_class!(
    #[unsafe(super(NSObject))]
    struct Listener;

    unsafe impl NSObjectProtocol for Listener {}

    impl Listener {
        #[unsafe(method(speechSynthesizer:didFinishSpeechUtterance:))]
        fn did_finish(&self, _synthesizer: &AnyObject, utterance: &AnyObject) {
            ended(utterance, true);
        }

        #[unsafe(method(speechSynthesizer:didCancelSpeechUtterance:))]
        fn did_cancel(&self, _synthesizer: &AnyObject, utterance: &AnyObject) {
            ended(utterance, false);
        }
    }
);

fn ended(utterance: &AnyObject, whole: bool) {
    let utterance: *const AnyObject = utterance;
    let turn = SYNTHESIZER.with_borrow(|known| {
        known.as_ref()?.current.as_ref().filter(|(current, _)| std::ptr::eq(&raw const **current, utterance)).map(|(_, turn)| *turn)
    });
    if let (Some(turn), Ok(mut saying)) = (turn, SAYING.lock()) && saying.turn == turn {
        saying.over = Some(whole);
        CHANGED.notify_all();
    }
}

/// Where the synthesizer's own scale, on which 0.5 is the usual pace, has the paces of the reader. Measured.
const PACES: [(f64, f32); 7] = [(0.5, 0.0), (0.75, 0.24), (1.0, 0.5), (1.25, 0.545), (1.5, 0.59), (1.75, 0.63), (2.0, 0.672)];

fn pace(rate: f64) -> f32 {
    let rate = if rate.is_finite() { rate.clamp(PACES[0].0, PACES[PACES.len() - 1].0) } else { 1.0 };
    let after = PACES.iter().position(|(known, _)| *known >= rate).unwrap_or(PACES.len() - 1).max(1);
    let ((from, low), (to, high)) = (PACES[after - 1], PACES[after]);
    low + (high - low) * ((rate - from) / (to - from)) as f32
}

/// The name, the language and the quality of every voice, the best first. Those that are a joke are left out.
fn all() -> Vec<(Retained<AnyObject>, String, String)> {
    // SAFETY: documented properties of AVSpeechSynthesisVoice; `voiceTraits` is there from iOS 17 on.
    unsafe {
        let voices: Retained<NSArray<AnyObject>> = msg_send![class!(AVSpeechSynthesisVoice), speechVoices];
        let mut found: Vec<(isize, _)> = voices.iter().filter_map(|voice| {
            let known: Bool = msg_send![&voice, respondsToSelector: sel!(voiceTraits)];
            if known.as_bool() {
                let traits: usize = msg_send![&voice, voiceTraits];
                if traits & 1 != 0 {
                    return None;
                }
            }
            let name: Retained<NSString> = msg_send![&voice, name];
            let language: Retained<NSString> = msg_send![&voice, language];
            let quality: isize = msg_send![&voice, quality];
            Some((quality, (voice, name.to_string(), language.to_string())))
        }).collect();
        found.sort_by_key(|(quality, _)| -quality);
        found.into_iter().map(|(_, voice)| voice).collect()
    }
}

/// `[{"name", "language"}]`: the voices of the system.
pub fn voices() -> String {
    Value::from(all().into_iter().map(|(_, name, language)| json!({"name": name, "language": language})).collect::<Vec<_>>()).to_string()
}

fn start(turn: u64, text: &str, voice: &str, language: &str, rate: f64) {
    if SAYING.lock().is_ok_and(|saying| saying.turn != turn) {
        return;
    }
    // SAFETY: the documented API of AVSpeechSynthesizer, on the main thread.
    unsafe {
        let utterance: Retained<AnyObject> = msg_send![class!(AVSpeechUtterance), speechUtteranceWithString: &*NSString::from_str(text)];
        let speaks = |known: &str| known == language || known.split('-').next() == Some(language);
        let chosen = all().into_iter().find(|(_, name, known)| name == voice && speaks(known)).map(|(voice, ..)| voice).or_else(|| {
            let language = if language == "zh" { "zh-CN" } else { language };
            msg_send![class!(AVSpeechSynthesisVoice), voiceWithLanguage: &*NSString::from_str(language)]
        });
        if let Some(chosen) = chosen {
            let _: () = msg_send![&utterance, setVoice: &*chosen];
        }
        let _: () = msg_send![&utterance, setRate: pace(rate)];
        let synthesizer = SYNTHESIZER.with_borrow_mut(|known| {
            let known = known.get_or_insert_with(|| {
                let synthesizer: Retained<AnyObject> = msg_send![class!(AVSpeechSynthesizer), new];
                let listener: Retained<Listener> = msg_send![Listener::class(), new];
                let _: () = msg_send![&synthesizer, setDelegate: &*listener];
                Synthesizer { synthesizer, _listener: listener, current: None }
            });
            known.current = Some((utterance.clone(), turn));
            known.synthesizer.clone()
        });
        // What the synthesizer tells may come while it is asked: nothing is borrowed here.
        let busy: Bool = msg_send![&synthesizer, isSpeaking];
        if busy.as_bool() {
            let _: Bool = msg_send![&synthesizer, stopSpeakingAtBoundary: 0isize];
        }
        let _: () = msg_send![&synthesizer, speakUtterance: &*utterance];
    }
}

/// Says a text and returns when it is said or stopped: whether it was said to its end.
pub fn speak(text: &str, voice: &str, language: &str, rate: f64) -> Result<bool, String> {
    let mine = {
        let mut saying = SAYING.lock().map_err(|error| error.to_string())?;
        saying.turn += 1;
        saying.over = None;
        CHANGED.notify_all();
        saying.turn
    };
    let latest = Instant::now() + Duration::from_secs(20 + text.chars().count() as u64);
    let (text, voice, language) = (text.to_owned(), voice.to_owned(), language.to_owned());
    DispatchQueue::main().exec_async(move || start(mine, &text, &voice, &language, rate));
    let mut saying = SAYING.lock().map_err(|error| error.to_string())?;
    loop {
        if saying.turn != mine {
            return Ok(false);
        }
        if let Some(whole) = saying.over {
            return Ok(whole);
        }
        if Instant::now() > latest {
            return Err("the voice of the system does not answer".to_owned());
        }
        saying = CHANGED.wait_timeout(saying, Duration::from_secs(1)).map_err(|error| error.to_string())?.0;
    }
}

pub fn stop() {
    if let Ok(mut saying) = SAYING.lock() {
        saying.turn += 1;
        CHANGED.notify_all();
        let turn = saying.turn;
        DispatchQueue::main().exec_async(move || {
            // Something may be said again already.
            if SAYING.lock().is_ok_and(|saying| saying.turn != turn) {
                return;
            }
            let synthesizer = SYNTHESIZER.with_borrow_mut(|known| known.as_mut().map(|known| {
                known.current = None;
                known.synthesizer.clone()
            }));
            if let Some(synthesizer) = synthesizer {
                // SAFETY: documented; 0 is AVSpeechBoundaryImmediate.
                let _: Bool = unsafe { msg_send![&synthesizer, stopSpeakingAtBoundary: 0isize] };
            }
        });
    }
}
