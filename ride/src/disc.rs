//! The player's Skate 3 disc image (the mod's `skate3` need, read-only) and
//! the riding data prepared from it into the mod's cache.

use kh2mod::{cache, log, needs};
use skate_disc::{DiscFiles, ReadAt};
use skate_source::xdvdfs::{Entry, Image};
use std::io;
use std::path::Path;

const NEED: &str = "skate3";

/// The cache name of an engine path under the virtual root `c`.
fn cache_name(path: &Path) -> Option<String> {
    let text = path.to_string_lossy().replace('\\', "/");
    let rest = text.strip_prefix("c/")?;
    let parts: Vec<&str> = rest.split('/').filter(|p| !p.is_empty() && *p != ".").collect();
    (!parts.is_empty()).then(|| format!("skate/{}", parts.join("/")))
}

fn missing(path: &Path) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, format!("{} is not prepared", path.display()))
}

/// The engine's file reads and writes go to the mod's cache.
pub fn install_cache_files() {
    skate_vfs::set(skate_vfs::Files {
        read: |p| {
            let name = cache_name(p).ok_or_else(|| missing(p))?;
            cache::read(&name).map_err(|_| missing(p))
        },
        write: |p, bytes| {
            let name = cache_name(p).ok_or_else(|| missing(p))?;
            cache::write(&name, bytes).map_err(|e| io::Error::other(format!("{}: {e}", p.display())))
        },
        size: |p| cache_name(p).and_then(|n| cache::size(&n)),
        remove: |p| {
            if let Some(name) = cache_name(p) {
                let _ = cache::delete(&name);
            }
            Ok(())
        },
    });
}

/// The disc's files for skate-disc, over the need.
struct Disc(Image<needs::File>);

struct DiscFile<'a> {
    image: &'a mut Image<needs::File>,
    entry: Entry,
}

fn disc_error(e: skate_source::xdvdfs::Error) -> skate_disc::Error {
    skate_disc::Error::Io(io::Error::other(e.to_string()))
}

impl ReadAt for DiscFile<'_> {
    fn len(&self) -> u64 {
        self.entry.size as u64
    }
    fn read_at(&mut self, offset: u64, len: usize) -> Result<Vec<u8>, skate_disc::Error> {
        self.image.read(&self.entry, offset, len).map_err(disc_error)
    }
}

impl DiscFiles for Disc {
    fn open(&mut self, path: &str) -> Result<Option<Box<dyn ReadAt + '_>>, skate_disc::Error> {
        match self.0.find(path).map_err(disc_error)? {
            Some(entry) if !entry.directory => Ok(Some(Box::new(DiscFile {
                image: &mut self.0,
                entry,
            }))),
            _ => Ok(None),
        }
    }
    fn list(&mut self, dir: &str) -> Result<Vec<String>, skate_disc::Error> {
        match self.0.find(dir).map_err(disc_error)? {
            Some(entry) if entry.directory => Ok(self
                .0
                .list(&entry)
                .map_err(disc_error)?
                .into_iter()
                .filter(|e| !e.directory)
                .map(|e| e.name)
                .collect()),
            _ => Ok(Vec::new()),
        }
    }
}

/// Prepares the riding data from the disc into the cache, once per disc.
/// An error is the line to show the player.
pub fn prepare(root: &Path) -> Result<(), String> {
    let size = match needs::size(NEED) {
        Ok(n) => n,
        Err(kh2mod::Error::Missing) => {
            return Err("Common Vibeslop Rust Mod needs your Skate 3 disc image: the game asks for it as it starts (or choose it in the launcher's Settings: hold Shift as the game starts).".into());
        }
        Err(e) => return Err(format!("Your Skate 3 disc image could not be read ({e}).")),
    };
    let identity = format!("xbox360-iso size {size}");
    if skate_disc::is_prepared(root, &identity) {
        log::info("Skate 3 data already prepared from this disc.");
        return Ok(());
    }
    let file = needs::File::open(NEED).map_err(|e| format!("The disc image could not be opened ({e})."))?;
    let mut image = Image::open(file).map_err(|e| format!("This is not a readable Xbox 360 disc image ({e})."))?;
    match image.find("default.xex") {
        Ok(Some(_)) => {}
        _ => return Err("The chosen file is not a Skate 3 disc image (no default.xex).".into()),
    }
    let mut disc = Disc(image);
    log::info("Preparing Skate 3 riding data from your disc (once)...");
    skate_disc::prepare(&mut disc, root, &identity, |m| log::info(&format!("Skate 3: {m}")))
        .map_err(|e| format!("Preparing Skate 3 data failed: {e}"))?;
    log::info(&format!("Skate 3 data prepared ({} MB in the cache).", cache::used() >> 20));
    Ok(())
}
