//! Huffman codes built like FFmpeg's `ff_vlc_init_from_lengths`: codes are
//! handed out in table order, each the next free one of its length.
use crate::bits::BitReader;

pub struct Vlc {
    /// (left-aligned code, length, symbol), sorted by code.
    codes: Vec<(u32, u8, i32)>,
}

impl Vlc {
    /// `lens[i]`, `syms[i]` (None: the symbol is `i`); `offset` is added to
    /// every symbol. A negative length leaves a hole of that length.
    pub fn from_lengths(lens: &[i8], syms: Option<&[u32]>, offset: i32) -> Vlc {
        let mut codes = Vec::with_capacity(lens.len());
        let mut code: u64 = 0;
        for (i, &len) in lens.iter().enumerate() {
            let bits = len.unsigned_abs() as u32;
            if len > 0 {
                let sym = syms.map_or(i as u32, |s| s[i]);
                codes.push((code as u32, bits as u8, sym as i32 + offset));
            } else if len == 0 {
                continue;
            }
            assert!(
                bits <= 32 && code & ((1u64 << (32 - bits)) - 1) == 0,
                "invalid VLC"
            );
            code += 1u64 << (32 - bits);
            assert!(code <= 1u64 << 32, "overdetermined VLC");
        }
        Vlc { codes }
    }

    /// `get_vlc2`: the symbol, or -1 (nothing read) for a code not in the table.
    pub fn read(&self, r: &mut BitReader) -> i32 {
        let peek = r.peek32();
        let at = self.codes.partition_point(|c| c.0 <= peek);
        if at == 0 {
            return -1;
        }
        let (code, len, sym) = self.codes[at - 1];
        let shift = 32 - u32::from(len);
        if (u64::from(peek ^ code) >> shift) != 0 {
            return -1;
        }
        r.skip(usize::from(len));
        sym
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_order() {
        // lengths 1, 2, 2: codes 0, 10, 11
        let v = Vlc::from_lengths(&[1, 2, 2], Some(&[7, 8, 9]), 0);
        let mut r = BitReader::new(&[0b0101_1000], 8);
        assert_eq!(v.read(&mut r), 7);
        assert_eq!(v.read(&mut r), 8);
        assert_eq!(v.read(&mut r), 9);
        assert_eq!(r.count(), 5);
    }
}
