//! What the voices of a service need on this computer: the keys to the services, and what they said already.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The name the keys have in the system's key store.
const KEYS: &str = "dev.ultrareader.app.voices";
/// What was said is kept up to this size. What was not heard for the longest time goes first.
const MOST: u64 = 300 << 20;

/// Whether a name can be that of a file or a key and nothing else.
pub fn is_plain(name: &str) -> bool {
    !name.is_empty() && name.len() <= 80 && name.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'.')) && !name.starts_with('.')
}

/// The folder in the app's own cache, which is the one place its sound player may read from. To be asked for on the
/// thread of the interface.
pub fn folder() -> Result<PathBuf, String> {
    nsh_core::cache_dir().map(|cache| cache.join("voices")).ok_or_else(|| "no cache folder".to_owned())
}

/// Where a sentence that was said before is kept, or an empty text.
pub fn kept(folder: &Path, name: &str) -> Result<String, String> {
    if !is_plain(name) {
        return Err("name".to_owned());
    }
    let path = folder.join(name);
    match fs::File::options().append(true).open(&path) {
        Ok(file) if file.metadata().is_ok_and(|about| about.len() > 0) => {
            // It is heard now: the others go before it.
            let _ = file.set_modified(SystemTime::now());
            Ok(path.to_string_lossy().into_owned())
        }
        _ => Ok(String::new()),
    }
}

/// Keeps a sentence as it was said, and answers where.
pub fn keep(folder: &Path, name: &str, sound: &[u8]) -> Result<String, String> {
    let path = keep_in(folder, name, sound)?;
    tidy(folder, MOST);
    Ok(path)
}

fn keep_in(folder: &Path, name: &str, sound: &[u8]) -> Result<String, String> {
    if !is_plain(name) {
        return Err("name".to_owned());
    }
    fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    let (path, half) = (folder.join(name), folder.join(format!("{name}.part")));
    fs::write(&half, sound).and_then(|()| fs::rename(&half, &path)).map_err(|error| error.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}

fn files(folder: &Path) -> Vec<(SystemTime, u64, PathBuf)> {
    fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|entry| {
        let about = entry.metadata().ok()?;
        about.is_file().then(|| (about.modified().unwrap_or(SystemTime::UNIX_EPOCH), about.len(), entry.path()))
    }).collect()
}

fn tidy(folder: &Path, most: u64) {
    let mut files = files(folder);
    let mut size: u64 = files.iter().map(|(_, size, _)| size).sum();
    if size <= most {
        return;
    }
    files.sort();
    for (_, own, path) in files {
        if size <= most {
            break;
        }
        if fs::remove_file(path).is_ok() {
            size -= own;
        }
    }
}

/// How many bytes are kept.
pub fn kept_size(folder: &Path) -> u64 {
    files(folder).iter().map(|(_, size, _)| size).sum()
}

pub fn forget_kept(folder: &Path) -> Result<(), String> {
    for (_, _, path) in files(folder) {
        fs::remove_file(path).map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Keeps the key of a service in the key store of the system; an empty one is taken out of it.
pub fn set_key(service: &str, key: &str) -> Result<(), String> {
    if !is_plain(service) {
        return Err("name".to_owned());
    }
    store::set(service, key)
}

/// The key of a service, or an empty text.
pub fn key(service: &str) -> Result<String, String> {
    if !is_plain(service) {
        return Err("name".to_owned());
    }
    store::get(service)
}

#[cfg(target_vendor = "apple")]
mod store {
    use security_framework::passwords;

    /// The system's answer for a key that is not there.
    const NOT_FOUND: i32 = -25300;

    pub fn set(service: &str, key: &str) -> Result<(), String> {
        let done = if key.is_empty() {
            passwords::delete_generic_password(super::KEYS, service)
        } else {
            passwords::set_generic_password(super::KEYS, service, key.as_bytes())
        };
        done.or_else(|error| if error.code() == NOT_FOUND { Ok(()) } else { Err(error.to_string()) })
    }

    pub fn get(service: &str) -> Result<String, String> {
        match passwords::get_generic_password(super::KEYS, service) {
            Ok(key) => String::from_utf8(key).map_err(|error| error.to_string()),
            Err(error) if error.code() == NOT_FOUND => Ok(String::new()),
            Err(error) => Err(error.to_string()),
        }
    }
}

/// The Secret Service, through the program that comes with libsecret. The key goes through its input:
/// what stands in a command line can be read by other programs.
#[cfg(not(target_vendor = "apple"))]
mod store {
    use std::io::Write as _;
    use std::process::{Command, Stdio};

    fn tool() -> Command {
        let mut command = Command::new("secret-tool");
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        command
    }

    fn failed(error: &std::io::Error) -> String {
        if error.kind() == std::io::ErrorKind::NotFound { "missing: secret-tool".to_owned() } else { error.to_string() }
    }

    pub fn set(service: &str, key: &str) -> Result<(), String> {
        if key.is_empty() {
            return tool().args(["clear", "application", super::KEYS, "service", service]).status().map(|_| ()).map_err(|error| failed(&error));
        }
        let mut child = tool().args(["store", "--label", "UltraReader", "application", super::KEYS, "service", service])
            .stdin(Stdio::piped()).spawn().map_err(|error| failed(&error))?;
        if let Some(mut input) = child.stdin.take() {
            input.write_all(key.as_bytes()).map_err(|error| error.to_string())?;
        }
        let status = child.wait().map_err(|error| error.to_string())?;
        if status.success() { Ok(()) } else { Err(format!("secret-tool: {status}")) }
    }

    pub fn get(service: &str) -> Result<String, String> {
        match tool().args(["lookup", "application", super::KEYS, "service", service]).stdout(Stdio::piped()).output() {
            Ok(output) => String::from_utf8(output.stdout).map(|key| key.trim_end_matches('\n').to_owned()).map_err(|error| error.to_string()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(error) => Err(error.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_said_is_kept_and_the_oldest_goes_first() {
        let folder = std::env::temp_dir().join(format!("ultrareader-voices-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        assert_eq!(kept(&folder, "a.mp3").unwrap(), "");
        for (name, age) in [("a.mp3", 30), ("b.mp3", 20), ("c.mp3", 10)] {
            let path = keep_in(&folder, name, &[1; 100]).unwrap();
            let time = SystemTime::now() - std::time::Duration::from_secs(age);
            fs::File::options().append(true).open(path).unwrap().set_modified(time).unwrap();
        }
        // The oldest is heard again.
        assert!(kept(&folder, "a.mp3").unwrap().ends_with("a.mp3"));
        tidy(&folder, 250);
        assert_eq!(kept(&folder, "b.mp3").unwrap(), "");
        assert_ne!(kept(&folder, "a.mp3").unwrap(), "");
        assert_ne!(kept(&folder, "c.mp3").unwrap(), "");
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_name_leads_nowhere_else() {
        for name in ["", "../a", "a/b", ".a", "A", "a\0"] {
            assert!(!is_plain(name), "{name:?}");
        }
        assert!(is_plain("0a1b-2.mp3"));
    }
}
