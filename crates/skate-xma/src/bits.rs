//! MSB-first bit reading and writing with FFmpeg's `get_bits.h` / `put_bits.h`
//! semantics: the reader's position may run up to 8 bits past the end (the
//! checked reader's limit) and reads past the end return zeros.

/// A bit reader over an owned copy of its bytes.
pub struct BitReader {
    buf: Vec<u8>,
    /// Position in bits.
    index: usize,
    /// Size in bits.
    size: usize,
}

impl BitReader {
    pub fn empty() -> Self {
        Self {
            buf: Vec::new(),
            index: 0,
            size: 0,
        }
    }

    /// `bits` bits of `bytes` (the slice may hold more, read past `bits` as
    /// FFmpeg reads its padding).
    pub fn new(bytes: &[u8], bits: usize) -> Self {
        let mut buf = Vec::with_capacity(bytes.len() + 8);
        buf.extend_from_slice(bytes);
        buf.extend_from_slice(&[0; 8]);
        Self {
            buf,
            index: 0,
            size: bits,
        }
    }

    #[inline]
    fn byte(&self, i: usize) -> u8 {
        self.buf.get(i).copied().unwrap_or(0)
    }

    /// The next 32 bits without moving (zeros past the end).
    #[inline]
    pub fn peek32(&self) -> u32 {
        let i = self.index >> 3;
        let word = u64::from(self.byte(i)) << 32
            | u64::from(self.byte(i + 1)) << 24
            | u64::from(self.byte(i + 2)) << 16
            | u64::from(self.byte(i + 3)) << 8
            | u64::from(self.byte(i + 4));
        ((word << (self.index & 7)) >> 8) as u32
    }

    /// `n` bits (0..=32) without moving.
    #[inline]
    pub fn show(&self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        self.peek32() >> (32 - n)
    }

    #[inline]
    pub fn skip(&mut self, n: usize) {
        self.index = (self.index + n).min(self.size + 8);
    }

    /// `n` bits (0..=32).
    #[inline]
    pub fn get(&mut self, n: u32) -> u32 {
        let v = self.show(n);
        self.skip(n as usize);
        v
    }

    #[inline]
    pub fn get1(&mut self) -> u32 {
        self.get(1)
    }

    /// `n` bits as a signed value (`get_sbits`).
    #[inline]
    pub fn get_signed(&mut self, n: u32) -> i32 {
        let v = self.get(n) as i32;
        (v << (32 - n)) >> (32 - n)
    }

    #[inline]
    pub fn count(&self) -> usize {
        self.index
    }

    pub fn size(&self) -> usize {
        self.size
    }

    /// The bytes from byte `at` on (as `gb->buffer + at`).
    pub fn bytes_from(&self, at: usize) -> &[u8] {
        &self.buf[at.min(self.buf.len())..]
    }
}

/// FFmpeg's `PutBitContext` over a persistent buffer: writing starts a byte
/// afresh, and bytes past the written ones keep what they held.
pub struct BitWriter {
    pub buf: Vec<u8>,
    bits: usize,
}

impl BitWriter {
    pub fn new(capacity_bytes: usize) -> Self {
        Self {
            buf: vec![0; capacity_bytes],
            bits: 0,
        }
    }

    /// `init_put_bits`: back to the start; the buffer keeps its bytes.
    pub fn reset(&mut self) {
        self.bits = 0;
    }

    pub fn count(&self) -> usize {
        self.bits
    }

    pub fn left(&self) -> usize {
        self.buf.len() * 8 - self.bits
    }

    /// `put_bits(n, value)`, n in 0..=32.
    pub fn put(&mut self, n: u32, value: u32) {
        for i in (0..n).rev() {
            let bit = (value >> i) & 1;
            let byte = self.bits >> 3;
            let shift = 7 - (self.bits & 7);
            if shift == 7 {
                self.buf[byte] = 0;
            }
            self.buf[byte] |= (bit as u8) << shift;
            self.bits += 1;
        }
    }

    /// `ff_copy_bits`: `length` bits from the start of the byte slice `src`.
    pub fn copy_bits(&mut self, src: &[u8], length: usize) {
        let words = length / 16;
        let rest = length % 16;
        let get = |i: usize| src.get(i).copied().unwrap_or(0);
        if length == 0 {
            return;
        }
        let at;
        if self.bits & 7 == 0 && words > 0 {
            // Byte aligned: whole bytes, as FFmpeg's fast path does.
            let bytes = words * 2;
            let start = self.bits >> 3;
            for i in 0..bytes {
                self.buf[start + i] = get(i);
            }
            self.bits += bytes * 8;
            at = bytes;
        } else {
            for i in 0..words {
                let w = u32::from(get(2 * i)) << 8 | u32::from(get(2 * i + 1));
                self.put(16, w);
            }
            at = words * 2;
        }
        let w = (u32::from(get(at)) << 8 | u32::from(get(at + 1))) >> (16 - rest);
        self.put(rest as u32, w);
    }

    /// A reader over the first `bits` bits (plus the stale bytes after them,
    /// which FFmpeg's reader would also see).
    pub fn reader(&self, bits: usize) -> BitReader {
        let end = ((bits + 7) >> 3) + 8;
        BitReader::new(&self.buf[..end.min(self.buf.len())], bits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_bits() {
        let mut r = BitReader::new(&[0b1010_1100, 0xFF, 0x01], 24);
        assert_eq!(r.get(3), 0b101);
        assert_eq!(r.get(5), 0b01100);
        assert_eq!(r.get(9), 0x1FE);
        assert_eq!(r.get_signed(7), 1);
        assert_eq!(r.count(), 24);
        assert_eq!(r.get(8), 0);
        assert_eq!(r.count(), 32);
        r.skip(100);
        assert_eq!(r.count(), 32);
    }

    #[test]
    fn write_and_copy() {
        let mut w = BitWriter::new(16);
        w.put(3, 0b101);
        w.copy_bits(&[0xAB, 0xCD, 0xEF], 20);
        let mut r = w.reader(w.count());
        assert_eq!(r.get(3), 0b101);
        assert_eq!(r.get(20), 0xABCDE);
        w.reset();
        w.copy_bits(&[0x12, 0x34, 0x56], 24);
        let mut r = w.reader(24);
        assert_eq!(r.get(24), 0x123456);
    }
}
