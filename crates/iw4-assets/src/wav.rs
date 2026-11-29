//! RIFF wav files with 16-bit PCM (MW2's streamed sounds in the iwds).

use crate::{Error, Wave, format};

pub fn decode(bytes: &[u8]) -> Result<Wave, Error> {
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return format("not a wav file");
    }
    let mut p = 12;
    let mut fmt: Option<(u16, u16, u32, u16)> = None;
    while p + 8 <= bytes.len() {
        let id = &bytes[p..p + 4];
        let len =
            u32::from_le_bytes([bytes[p + 4], bytes[p + 5], bytes[p + 6], bytes[p + 7]]) as usize;
        let body = &bytes[p + 8..(p + 8 + len).min(bytes.len())];
        match id {
            b"fmt " if body.len() >= 16 => {
                fmt = Some((
                    u16::from_le_bytes([body[0], body[1]]),
                    u16::from_le_bytes([body[2], body[3]]),
                    u32::from_le_bytes([body[4], body[5], body[6], body[7]]),
                    u16::from_le_bytes([body[14], body[15]]),
                ));
            }
            b"data" => {
                let Some((tag, channels, rate, bits)) = fmt else {
                    return format("wav data before its format");
                };
                if tag != 1 || bits != 16 || !(1..=2).contains(&channels) {
                    return format(format!(
                        "wav format {tag}, {bits} bits, {channels} channels is not read"
                    ));
                }
                return Ok(Wave::from_pcm16(channels, rate, body));
            }
            _ => {}
        }
        p += 8 + len + (len & 1);
    }
    format("a wav with no data")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_pcm16() {
        let mut b = b"RIFF\0\0\0\0WAVE".to_vec();
        b.extend(b"fmt ");
        b.extend(16u32.to_le_bytes());
        b.extend([1, 0, 1, 0]);
        b.extend(22050u32.to_le_bytes());
        b.extend(44100u32.to_le_bytes());
        b.extend([2, 0, 16, 0]);
        b.extend(b"LIST");
        b.extend(3u32.to_le_bytes());
        b.extend([1, 2, 3, 0]); // odd chunk and its pad byte
        b.extend(b"data");
        b.extend(4u32.to_le_bytes());
        b.extend([1, 0, 0xff, 0xff]);
        let w = decode(&b).unwrap();
        assert_eq!(
            w,
            Wave {
                channels: 1,
                rate: 22050,
                samples: vec![1, -1]
            }
        );
    }
}
