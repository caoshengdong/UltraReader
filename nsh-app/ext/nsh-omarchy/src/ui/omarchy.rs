//! `Omarchy`, the theme module TSX calls: follow the Omarchy system theme,
//! apply a built-in palette, read the active one and hear its changes.
//!
//! Rust owns the theme: TSX asks for changes through the functions and
//! mirrors the active theme in a signal it sets from [`Omarchy::on_change`].
//! The palettes reach TSX as tokens, so `bg-primary`, `text-foreground` and
//! `token("surface")` follow every change with no mirror at all.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nsh_core::prelude::*;

use crate::theme::{Theme, ThemeMode};

/// A palette built into nsh-omarchy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum BuiltInTheme {
    /// Tokyo Night, Omarchy's default dark palette.
    #[prop(rename = "tokyo-night")]
    TokyoNight,
    /// Flexoki Light, a warm light palette.
    #[prop(rename = "flexoki-light")]
    FlexokiLight,
}

impl BuiltInTheme {
    /// The palette.
    pub fn theme(self) -> Theme {
        match self {
            Self::TokyoNight => Theme::tokyo_night(),
            Self::FlexokiLight => Theme::flexoki_light(),
        }
    }
}

/// The theme the app is drawn with.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ThemeInfo {
    /// Its display name: the system theme's `theme.name`, or the built-in
    /// palette's ("Tokyo Night").
    pub name: String,
    /// Whether it is dark or light.
    pub mode: ThemeMode,
}

impl From<&Theme> for ThemeInfo {
    fn from(theme: &Theme) -> Self {
        Self {
            name: theme.name().to_string(),
            mode: theme.mode(),
        }
    }
}

thread_local! {
    /// The theme last applied on this (the engine's) thread.
    static CURRENT: RefCell<Option<ThemeInfo>> = const { RefCell::new(None) };
    /// The listeners of [`Omarchy::on_change`], by id.
    static LISTENERS: RefCell<Vec<(u64, Callback<ThemeInfo>)>> = const { RefCell::new(Vec::new()) };
    static NEXT_ID: Cell<u64> = const { Cell::new(0) };
    /// The listeners of [`on_theme_change`], by id.
    static RUST_LISTENERS: RefCell<Vec<(u64, Rc<dyn Fn(&Theme)>)>> = const { RefCell::new(Vec::new()) };
}

fn next_id() -> u64 {
    NEXT_ID.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    })
}

/// Calls `listener` with the theme after each change of it: an applied
/// palette, or the system theme changing while followed. Returns what stops
/// listening, when called or dropped: a component keeps it until it goes
/// with `cleanup(move || drop(stop))`.
pub fn on_theme_change(listener: impl Fn(&Theme) + 'static) -> Stop {
    let id = next_id();
    RUST_LISTENERS.with_borrow_mut(|l| l.push((id, Rc::new(listener))));
    Stop::new(move || {
        let _ = RUST_LISTENERS.try_with(|l| l.borrow_mut().retain(|(i, _)| *i != id));
    })
}

/// Records `theme` as the one drawn and tells the listeners, when it is
/// another one. Called by [`Theme::apply_palette`], on the engine's thread.
pub(crate) fn theme_applied(theme: &Theme) {
    let info = ThemeInfo::from(theme);
    let changed = CURRENT.with_borrow_mut(|current| {
        let changed = current.as_ref() != Some(&info);
        *current = Some(info.clone());
        changed
    });
    if changed {
        let listeners: Vec<_> =
            LISTENERS.with_borrow(|l| l.iter().map(|(_, c)| c.clone()).collect());
        for listener in listeners {
            listener.post(info.clone());
        }
        let rust: Vec<_> = RUST_LISTENERS.with_borrow(|l| l.iter().map(|(_, f)| f.clone()).collect());
        for listener in rust {
            listener(theme);
        }
    }
}

/// The Omarchy theme: follow the system's, apply a built-in palette, read
/// the active one and hear its changes. Every color of the app's tokens
/// (`bg-primary`, `text-foreground`, `token("surface")`) follows it.
#[module]
pub struct Omarchy;

#[module]
impl Omarchy {
    /// Applies the Omarchy system theme now and follows its changes until
    /// `applyTheme` or `stopFollowing` is called. Where there is no Omarchy
    /// theme (another OS, the web) it applies Tokyo Night. Call it once,
    /// when the app starts.
    pub fn follow_system(_cx: &mut ModuleCx) {
        crate::system_theme::follow_system();
    }

    /// Stops following the system theme, keeping the palette drawn now.
    pub fn stop_following(_cx: &mut ModuleCx) {
        crate::system_theme::stop_following();
    }

    /// Draws the app with the built-in palette `name`, and stops following
    /// the system theme.
    pub fn apply_theme(name: BuiltInTheme, _cx: &mut ModuleCx) {
        name.theme().apply();
    }

    /// The theme drawn now; `null` until `followSystem` or `applyTheme`
    /// applied one (the app then draws with its `nsh.json` theme).
    pub fn current() -> Option<ThemeInfo> {
        CURRENT.with_borrow(Clone::clone)
    }

    /// A keyboard shortcut as this platform writes it, in Omarchy's form:
    /// lowercase keys joined by `-`. `mod` is the command key (`cmd` on
    /// macOS and iOS, `ctrl` elsewhere); any spelling is accepted:
    /// `shortcutLabel("Ctrl+C")` is `"ctrl-c"`.
    pub fn shortcut_label(keys: String) -> String {
        crate::components::shortcut_label(&keys).to_string()
    }

    /// Calls `listener` with the theme after each change of it: an applied
    /// palette, or the system theme changing while followed. Returns the
    /// function that stops listening; a listener added in a component stops
    /// with it.
    pub fn on_change(#[args(theme)] listener: Callback<ThemeInfo>) -> Stop {
        let id = next_id();
        LISTENERS.with_borrow_mut(|l| l.push((id, listener)));
        Stop::new(move || {
            // The thread may be ending (the engine stopping): then there
            // is nothing left to remove.
            let _ = LISTENERS.try_with(|l| l.borrow_mut().retain(|(i, _)| *i != id));
        })
    }
}
