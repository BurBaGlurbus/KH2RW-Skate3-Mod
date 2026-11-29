//! IW4's `.iwd` archives: plain zip files (stored or deflated entries).

use crate::{Error, format};
use std::io::{Read, Seek, SeekFrom};

/// One file in the archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    method: u16,
    packed: u64,
    size: u64,
    local: u64,
}

/// An archive's list of files, read from its central directory.
pub struct Iwd<R> {
    file: R,
    pub entries: Vec<Entry>,
}

fn u16_at(b: &[u8], k: usize) -> u16 {
    u16::from_le_bytes([b[k], b[k + 1]])
}
fn u32_at(b: &[u8], k: usize) -> u32 {
    u32::from_le_bytes([b[k], b[k + 1], b[k + 2], b[k + 3]])
}

impl<R: Read + Seek> Iwd<R> {
    pub fn open(mut file: R) -> Result<Iwd<R>, Error> {
        let len = file.seek(SeekFrom::End(0))?;
        // The end record is in the last 22 bytes plus up to 64 KiB of comment.
        let tail = len.min(22 + 0xffff);
        file.seek(SeekFrom::Start(len - tail))?;
        let mut t = vec![0u8; tail as usize];
        file.read_exact(&mut t)?;
        let Some(e) = (0..t.len().saturating_sub(21))
            .rev()
            .find(|&i| u32_at(&t, i) == 0x0605_4b50)
        else {
            return format("not a zip archive (no end record)");
        };
        let count = u16_at(&t, e + 10) as usize;
        let dir_len = u32_at(&t, e + 12) as usize;
        let dir_at = u32_at(&t, e + 16) as u64;
        if dir_at + dir_len as u64 > len {
            return format("the zip directory runs past the end");
        }
        file.seek(SeekFrom::Start(dir_at))?;
        let mut d = vec![0u8; dir_len];
        file.read_exact(&mut d)?;
        let mut entries = Vec::with_capacity(count);
        let mut p = 0;
        for _ in 0..count {
            if p + 46 > d.len() || u32_at(&d, p) != 0x0201_4b50 {
                return format("a bad zip directory entry");
            }
            let name_len = u16_at(&d, p + 28) as usize;
            let extra = u16_at(&d, p + 30) as usize;
            let comment = u16_at(&d, p + 32) as usize;
            let Some(name) = d.get(p + 46..p + 46 + name_len) else {
                return format("a zip name runs past the directory");
            };
            entries.push(Entry {
                name: String::from_utf8_lossy(name).into_owned(),
                method: u16_at(&d, p + 10),
                packed: u32_at(&d, p + 20) as u64,
                size: u32_at(&d, p + 24) as u64,
                local: u32_at(&d, p + 42) as u64,
            });
            p += 46 + name_len + extra + comment;
        }
        Ok(Iwd { file, entries })
    }

    /// The entry of this path, ignoring case and slash direction.
    pub fn find(&self, path: &str) -> Option<&Entry> {
        let want = path.replace('\\', "/");
        self.entries
            .iter()
            .find(|e| e.name.replace('\\', "/").eq_ignore_ascii_case(&want))
    }

    /// The whole file.
    pub fn read(&mut self, entry: &Entry) -> Result<Vec<u8>, Error> {
        let mut h = [0u8; 30];
        self.file.seek(SeekFrom::Start(entry.local))?;
        self.file.read_exact(&mut h)?;
        if u32_at(&h, 0) != 0x0403_4b50 {
            return format(format!("{}: a bad local header", entry.name));
        }
        let skip = u16_at(&h, 26) as i64 + u16_at(&h, 28) as i64;
        self.file.seek(SeekFrom::Current(skip))?;
        let mut packed = vec![0u8; entry.packed as usize];
        self.file.read_exact(&mut packed)?;
        match entry.method {
            0 => Ok(packed),
            8 => {
                let mut out = Vec::with_capacity(entry.size as usize);
                flate2::read::DeflateDecoder::new(&packed[..]).read_to_end(&mut out)?;
                if out.len() as u64 != entry.size {
                    return format(format!("{}: unpacked to the wrong size", entry.name));
                }
                Ok(out)
            }
            m => format(format!("{}: zip method {m} is not read", entry.name)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    /// A two-file zip: one stored, one deflated.
    fn zip() -> Vec<u8> {
        let files: [(&str, &[u8], u16); 2] = [
            ("images/a.iwi", b"stored bytes", 0),
            ("Sound/B.wav", b"deflated deflated deflated", 8),
        ];
        let mut z = Vec::new();
        let mut dir = Vec::new();
        for (name, data, method) in files {
            let packed = if method == 8 {
                let mut e =
                    flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                e.write_all(data).unwrap();
                e.finish().unwrap()
            } else {
                data.to_vec()
            };
            let local = z.len() as u32;
            z.extend(0x0403_4b50u32.to_le_bytes());
            z.extend([20, 0, 0, 0]);
            z.extend(method.to_le_bytes());
            z.extend([0u8; 8]);
            z.extend((packed.len() as u32).to_le_bytes());
            z.extend((data.len() as u32).to_le_bytes());
            z.extend((name.len() as u16).to_le_bytes());
            z.extend(3u16.to_le_bytes());
            z.extend(name.as_bytes());
            z.extend([9, 9, 9]);
            z.extend(&packed);
            dir.extend(0x0201_4b50u32.to_le_bytes());
            dir.extend([20, 0, 20, 0, 0, 0]);
            dir.extend(method.to_le_bytes());
            dir.extend([0u8; 8]);
            dir.extend((packed.len() as u32).to_le_bytes());
            dir.extend((data.len() as u32).to_le_bytes());
            dir.extend((name.len() as u16).to_le_bytes());
            dir.extend([0u8; 12]);
            dir.extend(local.to_le_bytes());
            dir.extend(name.as_bytes());
        }
        let at = z.len() as u32;
        z.extend(&dir);
        z.extend(0x0605_4b50u32.to_le_bytes());
        z.extend([0u8; 4]);
        z.extend(2u16.to_le_bytes());
        z.extend(2u16.to_le_bytes());
        z.extend((dir.len() as u32).to_le_bytes());
        z.extend(at.to_le_bytes());
        z.extend([0u8; 2]);
        z
    }

    #[test]
    fn reads_stored_and_deflated() {
        let mut a = Iwd::open(Cursor::new(zip())).unwrap();
        assert_eq!(a.entries.len(), 2);
        let e = a.find("images\\A.IWI").unwrap().clone();
        assert_eq!(a.read(&e).unwrap(), b"stored bytes");
        let e = a.find("sound/b.wav").unwrap().clone();
        assert_eq!(a.read(&e).unwrap(), b"deflated deflated deflated");
        assert!(a.find("nope").is_none());
    }
}
