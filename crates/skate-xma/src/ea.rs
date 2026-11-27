//! EA SNR (EAAudioCore) RAM streams with EA-XMA audio, laid out and decoded
//! as vgmstream does (`init_vgmstream_eaaudiocore_header`,
//! `build_segmented_eaaudiocore_looping`, `build_layered_eaaudiocore`,
//! `eaac_io_read` / `eaac_io_size`).
use crate::xma::{PACKET, Stream};
use std::fmt;

const CODEC_EAXMA: u32 = 3;
/// FFmpeg's WAV demuxer hands the decoder 4096 bytes (two XMA packets) at a time.
const DEMUX_PACKET: usize = 2 * PACKET;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

fn err<T>(why: impl Into<String>) -> Result<T, Error> {
    Err(Error(why.into()))
}

/// Decoded sound: interleaved PCM16.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pcm {
    pub channels: u16,
    pub sample_rate: u32,
    pub samples: Vec<i16>,
}

impl Pcm {
    pub fn frames(&self) -> usize {
        self.samples.len() / usize::from(self.channels.max(1))
    }
}

fn be32(d: &[u8], at: usize) -> Result<u32, Error> {
    d.get(at..at + 4)
        .map(|b| u32::from_be_bytes(b.try_into().unwrap()))
        .ok_or_else(|| Error(format!("SNR data ends at {at:#x}")))
}

/// The SNR header's fields (`eaac_header_t`, RAM type).
pub struct Header {
    pub channels: usize,
    pub sample_rate: u32,
    pub num_samples: u32,
    pub loop_start: Option<u32>,
    pub stream_offset: usize,
}

pub fn header(d: &[u8]) -> Result<Header, Error> {
    let h1 = be32(d, 0)?;
    let h2 = be32(d, 4)?;
    let version = h1 >> 28;
    let codec = (h1 >> 24) & 0xF;
    let channels = ((h1 >> 18) & 0x3F) as usize + 1;
    let sample_rate = h1 & 0x3FFFF;
    let kind = h2 >> 30;
    let looped = (h2 >> 29) & 1 == 1;
    let num_samples = h2 & 0x1FFF_FFFF;
    if version != 0 {
        return err(format!(
            "EAAudioCore version {version} (only v0 SNR is read)"
        ));
    }
    if codec != CODEC_EAXMA {
        return err(format!("codec {codec} is not EA-XMA"));
    }
    if kind != 0 {
        return err(format!("stream type {kind} is not a RAM stream"));
    }
    if sample_rate == 0 || sample_rate > 200_000 {
        return err(format!("sample rate {sample_rate}"));
    }
    let mut header_size = 8;
    let mut loop_start = None;
    if looped {
        loop_start = Some(be32(d, 8)?);
        header_size += 4;
    }
    Ok(Header {
        channels,
        sample_rate,
        num_samples,
        loop_start,
        stream_offset: header_size,
    })
}

/// One layer's logical XMA data from the single block at `block` (version
/// 0 RAM streams stop after their first block): its packets, then 0xFF up to
/// a whole 2048-byte packet.
pub fn layer_data(d: &[u8], block: usize, layer: usize) -> Result<Vec<u8>, Error> {
    let flag = *d.get(block).ok_or_else(|| Error("no SNR block".into()))?;
    if flag != 0x00 && flag != 0x80 {
        return Ok(Vec::new()); // unknown block: no data
    }
    let block_size = (be32(d, block)? & 0x00FF_FFFF) as usize;
    if block_size == 0 {
        return Ok(Vec::new());
    }
    let mut skip = 8usize;
    for _ in 0..layer {
        skip += (be32(d, block + skip)? / 4) as usize;
    }
    let size = (be32(d, block + skip)? / 4) as usize;
    skip += 4;
    let Some(size) = size.checked_sub(4) else {
        return err("EA-XMA layer chunk smaller than its header");
    };
    let start = block + skip;
    let data = d
        .get(start..start + size)
        .ok_or_else(|| Error(format!("EA-XMA layer {layer} runs past its block")))?;
    let mut out = data.to_vec();
    let padded = size.div_ceil(PACKET) * PACKET;
    out.resize(padded, 0xFF);
    Ok(out)
}

/// One layer of one segment: `samples` frames, planar, as vgmstream renders
/// them (the decoder's output cut to length, silence after it).
fn decode_layer(
    d: &[u8],
    block: usize,
    layer: usize,
    channels: usize,
    rate: u32,
    samples: usize,
) -> Result<[Vec<f32>; 2], Error> {
    let data = layer_data(d, block, layer)?;
    let mut stream = Stream::new(channels, rate).map_err(|_| Error("bad XMA stream".into()))?;
    for packet in data.chunks(DEMUX_PACKET) {
        stream.packet(packet);
    }
    stream.finish();
    let mut out = std::mem::take(&mut stream.out);
    for ch in out.iter_mut().take(channels) {
        ch.resize(samples, 0.0);
    }
    Ok(out)
}

/// vgmstream's float to PCM16 (`CONV_FLT_S16`: times 32767, truncated, clamped).
#[inline]
fn pcm16(x: f32) -> i16 {
    let v = (x * 32767.0) as i32; // `as` truncates toward zero (and saturates)
    v.clamp(-32768, 32767) as i16
}

/// The decoded segments: (block offset, samples). A loop from a later
/// point is two RAM blocks, intro and loop, decoded separately.
pub fn segments(d: &[u8], h: &Header) -> Result<Vec<(usize, usize)>, Error> {
    let total = h.num_samples as usize;
    let first = h.stream_offset;
    Ok(match h.loop_start {
        Some(start) if start > 0 => {
            let loop_offset = (be32(d, first)? & 0x00FF_FFFF) as usize;
            let start = (start as usize).min(total);
            vec![(first, start), (first + loop_offset, total - start)]
        }
        _ => vec![(first, total)],
    })
}

/// Decodes an SNR file (header followed by its block) to PCM16.
pub fn decode_snr(d: &[u8]) -> Result<Pcm, Error> {
    let h = header(d)?;
    let total = h.num_samples as usize;
    let segments = segments(d, &h)?;
    let layers = h.channels.div_ceil(2);
    let mut samples = vec![0i16; total * h.channels];
    let mut at = 0usize;
    for (block, length) in segments {
        for layer in 0..layers {
            let layer_channels = if layer + 1 == layers && h.channels % 2 == 1 {
                1
            } else {
                2
            };
            let planar = decode_layer(d, block, layer, layer_channels, h.sample_rate, length)?;
            for (c, ch) in planar.iter().take(layer_channels).enumerate() {
                let channel = layer * 2 + c;
                for (i, &x) in ch.iter().enumerate() {
                    samples[(at + i) * h.channels + channel] = pcm16(x);
                }
            }
        }
        at += length;
    }
    Ok(Pcm {
        channels: h.channels as u16,
        sample_rate: h.sample_rate,
        samples,
    })
}
