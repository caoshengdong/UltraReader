//! Where the bytes of a book come from: a file that stays open, or memory.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::Error;

/// The most one decompressed entry, one text or one picture may take.
pub(crate) const MAX_ENTRY: u64 = 512 << 20;

pub(crate) enum Source {
    File { file: Mutex<File>, len: u64 },
    Memory(Arc<Vec<u8>>),
}

impl Source {
    pub fn open(path: &Path) -> Result<Self, Error> {
        let file = File::open(path).map_err(|error| Error::Io(format!("{}: {error}", path.display())))?;
        let meta = file.metadata().map_err(|error| Error::Io(format!("{}: {error}", path.display())))?;
        if meta.is_dir() {
            return Err(Error::Io(format!("{} is a folder", path.display())));
        }
        Ok(Self::File { file: Mutex::new(file), len: meta.len() })
    }

    pub fn memory(data: Vec<u8>) -> Self {
        Self::Memory(Arc::new(data))
    }

    pub fn len(&self) -> u64 {
        match self {
            Self::File { len, .. } => *len,
            Self::Memory(data) => data.len() as u64,
        }
    }

    /// Exactly `len` bytes from `offset`, or an error where the file ends before.
    pub fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>, Error> {
        let end = offset.checked_add(len as u64).filter(|end| *end <= self.len());
        if end.is_none() {
            return Err(Error::Damaged("the file ends before its contents do".into()));
        }
        match self {
            Self::Memory(data) => Ok(data[offset as usize..offset as usize + len].to_vec()),
            Self::File { file, .. } => {
                let mut file = file.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                let mut out = vec![0u8; len];
                file.seek(SeekFrom::Start(offset)).map_err(|error| Error::Io(error.to_string()))?;
                file.read_exact(&mut out).map_err(|error| Error::Io(error.to_string()))?;
                Ok(out)
            }
        }
    }

    /// Up to `len` bytes from the start.
    pub fn head(&self, len: usize) -> Vec<u8> {
        let len = (len as u64).min(self.len()) as usize;
        self.read_at(0, len).unwrap_or_default()
    }

    /// Up to `len` bytes from the end.
    pub fn tail(&self, len: usize) -> Vec<u8> {
        let len = (len as u64).min(self.len()) as usize;
        self.read_at(self.len() - len as u64, len).unwrap_or_default()
    }

    /// The whole of it, where it is not larger than a book may be.
    pub fn read_all(&self) -> Result<Vec<u8>, Error> {
        if self.len() > MAX_ENTRY {
            return Err(Error::Unsupported("the file is too large to open as a book".into()));
        }
        match self {
            Self::Memory(data) => Ok(data.as_ref().clone()),
            Self::File { .. } => self.read_at(0, self.len() as usize),
        }
    }
}

pub(crate) fn u16le(data: &[u8], at: usize) -> u16 {
    data.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

pub(crate) fn u32le(data: &[u8], at: usize) -> u32 {
    data.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

pub(crate) fn u64le(data: &[u8], at: usize) -> u64 {
    data.get(at..at + 8).map_or(0, |b| u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
}

pub(crate) fn u16be(data: &[u8], at: usize) -> u16 {
    data.get(at..at + 2).map_or(0, |b| u16::from_be_bytes([b[0], b[1]]))
}

pub(crate) fn u32be(data: &[u8], at: usize) -> u32 {
    data.get(at..at + 4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}
