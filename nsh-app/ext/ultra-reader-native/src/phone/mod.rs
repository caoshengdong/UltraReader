//! What an iPhone has of its own: its voices, the controls on its lock screen, and folders that
//! belong to another app, such as those of iCloud Drive.

use std::collections::VecDeque;
use std::future::poll_fn;
use std::sync::Mutex;
use std::task::{Poll, Waker};

pub mod folder;
pub mod player;
pub mod speech;

/// Hands what the system tells on the main thread to whoever waits for it on the engine's.
pub struct Mail<T>(Mutex<(VecDeque<T>, Option<Waker>)>);

impl<T> Mail<T> {
    pub const fn new() -> Self {
        Self(Mutex::new((VecDeque::new(), None)))
    }

    pub fn send(&self, what: T) {
        let waker = self.0.lock().ok().and_then(|mut mail| {
            mail.0.push_back(what);
            mail.1.take()
        });
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    pub fn clear(&self) {
        if let Ok(mut mail) = self.0.lock() {
            mail.0.clear();
        }
    }

    pub async fn next(&self) -> Result<T, String> {
        poll_fn(|cx| {
            let Ok(mut mail) = self.0.lock() else { return Poll::Ready(Err("mail".to_owned())) };
            match mail.0.pop_front() {
                Some(what) => Poll::Ready(Ok(what)),
                None => {
                    mail.1 = Some(cx.waker().clone());
                    Poll::Pending
                }
            }
        }).await
    }
}
