//! The Skate 3 engine reads its prepared files through here. Inside the
//! game a code mod has no file system, so the mod installs a reader over its
//! cache folder (`set`); without one (a native build) `std::fs` is used.
use std::io;
use std::path::Path;
use std::sync::OnceLock;

/// Reads, writes, sizes and removes files by path.
pub struct Files {
    pub read: fn(&Path) -> io::Result<Vec<u8>>,
    pub write: fn(&Path, &[u8]) -> io::Result<()>,
    pub size: fn(&Path) -> Option<u64>,
    pub remove: fn(&Path) -> io::Result<()>,
}

static FILES: OnceLock<Files> = OnceLock::new();

/// Installs the reader, once.
pub fn set(files: Files) {
    let _ = FILES.set(files);
}

pub fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    match FILES.get() {
        Some(f) => (f.read)(path.as_ref()),
        None => std::fs::read(path),
    }
}

pub fn read_to_string(path: impl AsRef<Path>) -> io::Result<String> {
    String::from_utf8(read(path)?).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub fn write(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    match FILES.get() {
        Some(f) => (f.write)(path.as_ref(), bytes.as_ref()),
        None => {
            if let Some(parent) = path.as_ref().parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(path, bytes)
        }
    }
}

pub fn is_file(path: impl AsRef<Path>) -> bool {
    match FILES.get() {
        Some(f) => (f.size)(path.as_ref()).is_some(),
        None => path.as_ref().is_file(),
    }
}

/// A file or a folder and everything in it; nothing there is not an error.
pub fn remove(path: impl AsRef<Path>) -> io::Result<()> {
    match FILES.get() {
        Some(f) => (f.remove)(path.as_ref()),
        None => {
            let p = path.as_ref();
            if p.is_dir() {
                std::fs::remove_dir_all(p)
            } else if p.exists() {
                std::fs::remove_file(p)
            } else {
                Ok(())
            }
        }
    }
}
