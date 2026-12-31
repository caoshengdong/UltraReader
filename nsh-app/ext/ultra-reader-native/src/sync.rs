//! A folder in which every computer of the reader keeps one file with its records. The folder
//! travels by whatever the reader has for that: nothing here speaks to the network.

use std::fs;

#[cfg(target_os = "ios")]
use crate::phone::folder as place;

/// A folder of this computer is simply there. On a phone it may belong to another app.
#[cfg(not(target_os = "ios"))]
mod place {
    use std::path::Path;

    pub fn within<T>(folder: &str, work: impl FnOnce(&Path) -> Result<T, String>) -> Result<T, String> {
        work(Path::new(folder))
    }

    pub fn read(path: &Path) -> std::io::Result<String> {
        std::fs::read_to_string(path)
    }

    pub fn write(_path: &Path, work: impl FnOnce() -> std::io::Result<()>) -> std::io::Result<()> {
        work()
    }
}

/// What the names of the files begin with.
const PREFIX: &str = "UltraReader-";
const LARGEST: u64 = 64 << 20;

/// The texts of all such files but the one named `own`.
pub fn others(folder: &str, own: &str) -> Result<Vec<String>, String> {
    place::within(folder, |folder| {
        let entries = fs::read_dir(folder).map_err(|error| error.to_string())?;
        let mut found = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let name = real_name(&name);
            let fits = name.starts_with(PREFIX) && name.ends_with(".json") && name != own;
            if fits && entry.metadata().is_ok_and(|about| about.is_file() && about.len() <= LARGEST) {
                // A file that is just being written over by the folder's own program is read the next time.
                found.extend(place::read(&folder.join(name)));
            }
        }
        Ok(found)
    })
}

/// Writes the file of this computer as a whole: another one never sees half of it.
pub fn write(folder: &str, name: &str, text: &str) -> Result<(), String> {
    if !name.starts_with(PREFIX) || name.contains(['/', '\\']) {
        return Err("文件名不正确".to_owned());
    }
    place::within(folder, |folder| {
        let (started, path) = (folder.join(format!(".{name}.part")), folder.join(name));
        place::write(&path, || fs::write(&started, text).and_then(|()| fs::rename(&started, &path))).map_err(|error| {
            let _ = fs::remove_file(&started);
            error.to_string()
        })
    })
}

/// iCloud Drive has `.name.icloud` in the place of a file that it did not fetch yet.
fn real_name(name: &str) -> &str {
    name.strip_prefix('.').and_then(|rest| rest.strip_suffix(".icloud")).unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_is_not_fetched_yet_is_known_by_its_name() {
        assert_eq!(real_name(".UltraReader-a.json.icloud"), "UltraReader-a.json");
        assert_eq!(real_name("UltraReader-a.json"), "UltraReader-a.json");
        assert_eq!(real_name(".UltraReader-a.json.part"), ".UltraReader-a.json.part");
    }

    #[test]
    fn every_computer_writes_one_file_and_reads_the_others() {
        let folder = std::env::temp_dir().join(format!("ultrareader-sync-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let place = folder.to_str().unwrap();
        write(place, "UltraReader-a.json", "one").unwrap();
        write(place, "UltraReader-a.json", "two").unwrap();
        write(place, "UltraReader-b.json", "three").unwrap();
        fs::write(folder.join("notes.json"), "not ours").unwrap();
        assert_eq!(others(place, "UltraReader-b.json").unwrap(), ["two"]);
        assert_eq!(others(place, "").unwrap().len(), 2);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 3, "nothing half written stays");
        assert!(write(place, "../UltraReader-a.json", "").is_err() && others("/no/such/folder", "").is_err());
        fs::remove_dir_all(&folder).unwrap();
    }
}
