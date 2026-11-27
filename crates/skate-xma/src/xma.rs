//! One XMA2 stream (1 or 2 channels) decoded the way vgmstream decodes an
//! EA-XMA layer through FFmpeg: `xma_decode_packet` with one stream, driven
//! by libavcodec's decode loop (each input packet handed over until used up,
//! the 64-sample `skip_samples` the XMA decoder asks for, the draining calls
//! at the end of the stream).
use crate::wmapro::{Decoder, Invalid, SAMPLES_PER_FRAME};

/// XMA packets are 2048 bytes.
pub const PACKET: usize = 2048;

pub struct Stream {
    dec: Decoder,
    frame: [Vec<f32>; 2],
    frame_allocated: bool,
    fifo: [Vec<f32>; 2],
    trim_start: u32,
    trim_end: u32,
    flushed: bool,
    /// libavcodec's `internal->skip_samples`.
    skip_samples: usize,
    /// Planar output so far.
    pub out: [Vec<f32>; 2],
}

impl Stream {
    pub fn new(channels: usize, sample_rate: u32) -> Result<Stream, Invalid> {
        Ok(Stream {
            dec: Decoder::new(channels, sample_rate)?,
            frame: [vec![0.0; SAMPLES_PER_FRAME], vec![0.0; SAMPLES_PER_FRAME]],
            frame_allocated: false,
            fifo: [Vec::new(), Vec::new()],
            trim_start: 0,
            trim_end: 0,
            flushed: false,
            skip_samples: 0,
            out: [Vec::new(), Vec::new()],
        })
    }

    pub fn channels(&self) -> usize {
        self.dec.channels()
    }

    /// A frame leaving the decoder: libavcodec drops `skip_samples` first.
    fn emit(&mut self, nb: usize) {
        let channels = self.channels();
        let take: Vec<Vec<f32>> = (0..channels)
            .map(|c| self.fifo[c].drain(..nb).collect())
            .collect();
        let skip = self.skip_samples.min(nb);
        self.skip_samples -= skip;
        for (c, samples) in take.into_iter().enumerate() {
            self.out[c].extend_from_slice(&samples[skip..]);
        }
    }

    /// `xma_decode_packet` on `buf` (empty: drain). Returns (bytes used or
    /// error, whether a frame came out).
    fn decode(&mut self, buf: &[u8]) -> (Result<usize, Invalid>, bool) {
        if !self.frame_allocated {
            self.skip_samples = 64;
            self.frame_allocated = true;
        }
        let mut ret = Ok(0);
        let mut got_stream_frame = false;
        if !self.dec.eof_done {
            let (r, o) = self.dec.decode_packet(buf, &mut self.frame);
            ret = r;
            got_stream_frame = o.got_frame;
            if o.unref {
                self.frame_allocated = false;
            }
        }
        let mut eof = false;
        if buf.is_empty() {
            eof = true;
            if !self.dec.eof_done && self.frame_allocated {
                let (r, o) = self.dec.decode_packet(buf, &mut self.frame);
                ret = r;
                got_stream_frame = o.got_frame;
            }
            eof &= self.dec.eof_done;
        }
        if self.dec.trim_start != 0 {
            self.trim_start = self.dec.trim_start;
        }
        if self.dec.trim_end != 0 {
            self.trim_end = self.dec.trim_end;
        }
        if got_stream_frame {
            for c in 0..self.channels() {
                self.fifo[c].extend_from_slice(&self.frame[c][..SAMPLES_PER_FRAME]);
            }
        } else if ret.is_err() {
            return (ret, false);
        }
        let mut got_frame = false;
        if self.dec.packet_done || self.dec.packet_loss {
            self.dec.skip_packets = self.dec.skip_packets.saturating_sub(1);
            let mut nb = self.fifo[0].len();
            if !eof && !buf.is_empty() {
                nb -= nb.min(4096);
            }
            if (nb > 0 || eof || buf.is_empty()) && !self.flushed {
                if eof {
                    let trim = (self.trim_end as i64 + self.trim_start as i64 - 128 - 64)
                        .clamp(0, nb as i64);
                    nb -= trim as usize;
                    self.flushed = true;
                }
                self.emit(nb);
                got_frame = nb > 0;
            }
        }
        (ret, got_frame)
    }

    /// One 2048-byte XMA packet, as libavcodec hands it to the decoder:
    /// called again on what is left until it is used up.
    pub fn packet(&mut self, packet: &[u8]) {
        let mut at = 0;
        let mut idle = 0;
        while at < packet.len() {
            match self.decode(&packet[at..]).0 {
                Ok(0) => {
                    idle += 1;
                    if idle > 8 {
                        break;
                    }
                }
                Ok(n) => {
                    idle = 0;
                    at += n;
                }
                Err(_) => break,
            }
        }
    }

    /// The end of the stream: drain until nothing more comes.
    pub fn finish(&mut self) {
        for _ in 0..16 {
            let (_, got) = self.decode(&[]);
            if !got {
                break;
            }
        }
    }
}
