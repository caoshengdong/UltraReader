//! Reading and following the Omarchy system theme.
//!
//! Omarchy's current theme is a directory (often a symlink), not an OS flag:
//! `$HOME/.local/state/omarchy/current/theme/colors.toml` holds the palette and
//! `$HOME/.local/state/omarchy/current/theme.name` its name. Older
//! installations keep it in `$HOME/.config/omarchy/current`, which is read only
//! when the state directory is absent: an existing but broken current theme
//! falls back to Tokyo Night, never to a stale legacy theme.

mod parse;
#[cfg(not(target_arch = "wasm32"))]
mod watch;

use std::cell::RefCell;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use nsh_core::prelude::*;

use crate::theme::Theme;

/// Why the system theme could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeLoadError(pub(crate) String);

impl fmt::Display for ThemeLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ThemeLoadError {}

/// The name of a theme without a non-empty `theme.name`.
const DEFAULT_NAME: &str = "Omarchy";

/// The `current` directory to read under `home`: the state directory, or the
/// legacy one when the state directory does not exist at all.
pub(crate) fn current_dir(home: &Path) -> PathBuf {
    let current = home.join(".local/state/omarchy/current");
    match fs::symlink_metadata(&current) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            home.join(".config/omarchy/current")
        }
        _ => current,
    }
}

/// Reads the system theme of `home` (see the module's docs for where).
pub(crate) fn load_from_home(home: &Path) -> Result<Theme, ThemeLoadError> {
    Theme::from_current_dir(current_dir(home))
}

/// Reads the system theme of `$HOME`. An error when `HOME` is unset or empty,
/// or the theme is missing or invalid.
pub(crate) fn load_system_theme() -> Result<Theme, ThemeLoadError> {
    let home = home().ok_or_else(|| ThemeLoadError("HOME is not set".into()))?;
    load_from_home(&home)
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
}

impl Theme {
    /// Reads the Omarchy system theme (`~/.local/state/omarchy/current`). Fails
    /// where there is none: another OS, the web, a missing or broken
    /// `colors.toml`.
    pub fn load_system() -> Result<Theme, ThemeLoadError> {
        load_system_theme()
    }

    /// Reads an Omarchy `current` directory: `theme/colors.toml` and the
    /// optional `theme.name` ("Omarchy" when missing or empty).
    pub(crate) fn from_current_dir(path: impl AsRef<Path>) -> Result<Theme, ThemeLoadError> {
        let path = path.as_ref();
        let file = path.join("theme/colors.toml");
        let text = fs::read_to_string(&file)
            .map_err(|error| ThemeLoadError(format!("{}: {error}", file.display())))?;
        let name = fs::read_to_string(path.join("theme.name")).unwrap_or_default();
        let name = match name.trim() {
            "" => DEFAULT_NAME,
            name => name,
        };
        Theme::from_colors_toml(&text, name)
    }
}

/// The task following the system theme, while there is one.
#[derive(Clone, Default)]
struct Following(Rc<RefCell<Option<Spawned<()>>>>);

/// Stops following the system theme (an explicit theme was applied). Does
/// nothing when not following, or outside an engine.
pub fn stop_following() {
    if let Some(following) = try_global::<Following>()
        && let Some(task) = following.with_untracked(|f| f.0.borrow_mut().take())
    {
        task.cancel();
    }
}

/// Applies the system theme now and follows its changes until an explicit
/// theme is applied ([`Theme::apply`]) or [`stop_following`] is called.
/// Calling it again restarts the one watch. Call it from a component body, a
/// listener or a task. On the web, where there is no Omarchy filesystem, it
/// applies Tokyo Night.
pub fn follow_system() {
    #[cfg(not(target_arch = "wasm32"))]
    follow_home(home());
    #[cfg(target_arch = "wasm32")]
    {
        stop_following();
        Theme::tokyo_night().apply_palette();
    }
}

/// [`follow_system`] for the Omarchy files of `home` (none: Tokyo Night, and
/// nothing to follow).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn follow_home(home: Option<PathBuf>) {
    stop_following();
    let Some(home) = home else {
        Theme::tokyo_night().apply_palette();
        return;
    };
    // The fingerprint is taken before reading, so a change in between is
    // seen by the first poll.
    let fingerprint = watch::Fingerprint::of(&home);
    let theme = load_from_home(&home).unwrap_or_else(|_| Theme::tokyo_night());
    theme.clone().apply_palette();
    let task = watch::follow(home, fingerprint, theme);
    global::<Following>().with_untracked(|f| f.0.borrow_mut().replace(task));
}
