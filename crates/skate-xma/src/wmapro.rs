//! FFmpeg's WMA Pro decoder (libavcodec/wmaprodec.c, LGPL-2.1-or-later) in
//! its XMA2 configuration, one 1- or 2-channel XMA stream: `decode_init`,
//! `decode_packet`, `decode_frame`, `decode_subframe` and their helpers,
//! ported statement for statement. Multichannel groups of more than two
//! channels (which XMA streams never have) are left out.
use crate::bits::{BitReader, BitWriter};
use crate::mdct::Imdct;
use crate::tables::*;
use crate::vlc::Vlc;
use std::sync::OnceLock;

const MAX_SUBFRAMES: usize = 32;
const MAX_BANDS: usize = 29;
const MAX_FRAMESIZE: usize = 32768;
const BLOCK_MIN_BITS: u32 = 6;
const BLOCK_MAX_BITS: u32 = 13;
const BLOCK_SIZES: usize = (BLOCK_MAX_BITS - BLOCK_MIN_BITS + 1) as usize;
/// XMA: 512 samples per frame, so subframes of 512, 256 and 128.
pub const SAMPLES_PER_FRAME: usize = 512;
const BLOCK_ALIGN: usize = 2048;
const OUT_LEN: usize = (1 << BLOCK_MAX_BITS) + (1 << BLOCK_MAX_BITS) / 2;

struct Vlcs {
    sf: Vlc,
    sf_rl: Vlc,
    coef: [Vlc; 2],
    vec4: Vlc,
    vec2: Vlc,
    vec1: Vlc,
    windows: Vec<Vec<f32>>,
}

fn pairs(t: &[[u8; 2]]) -> (Vec<i8>, Vec<u32>) {
    (
        t.iter().map(|p| p[1] as i8).collect(),
        t.iter().map(|p| u32::from(p[0])).collect(),
    )
}

fn vlcs() -> &'static Vlcs {
    static V: OnceLock<Vlcs> = OnceLock::new();
    V.get_or_init(|| {
        let (l, s) = pairs(&SCALE_TABLE);
        let sf = Vlc::from_lengths(&l, Some(&s), -60);
        let (l, s) = pairs(&SCALE_RL_TABLE);
        let sf_rl = Vlc::from_lengths(&l, Some(&s), 0);
        let l: Vec<i8> = COEF0_LENS.iter().map(|&x| x as i8).collect();
        let s: Vec<u32> = COEF0_SYMS.iter().map(|&x| u32::from(x)).collect();
        let coef0 = Vlc::from_lengths(&l, Some(&s), 0);
        let (l, s) = pairs(&COEF1_TABLE);
        let coef1 = Vlc::from_lengths(&l, Some(&s), 0);
        let l: Vec<i8> = VEC4_LENS.iter().map(|&x| x as i8).collect();
        let s: Vec<u32> = VEC4_SYMS.iter().map(|&x| u32::from(x)).collect();
        let vec4 = Vlc::from_lengths(&l, Some(&s), -1);
        let (l, s) = pairs(&VEC2_TABLE);
        let vec2 = Vlc::from_lengths(&l, Some(&s), -1);
        let (l, s) = pairs(&VEC1_TABLE);
        let vec1 = Vlc::from_lengths(&l, Some(&s), 0);
        // windows[k]: FFmpeg's ff_sine_windows[k + 6], 2^(k+6) values.
        let windows = (0..BLOCK_SIZES)
            .map(|k| {
                let n = 1usize << (k as u32 + BLOCK_MIN_BITS);
                (0..n)
                    .map(|i| ((i as f64 + 0.5) * (std::f64::consts::PI / (2.0 * n as f64))) as f32)
                    .map(f32::sin)
                    .collect()
            })
            .collect();
        Vlcs {
            sf,
            sf_rl,
            coef: [coef0, coef1],
            vec4,
            vec2,
            vec1,
            windows,
        }
    })
}

#[inline]
fn av_log2(v: u32) -> u32 {
    31 - (v | 1).leading_zeros()
}

/// `ff_wma_get_large_val`.
fn get_large_val(gb: &mut BitReader) -> u32 {
    let mut n_bits = 8;
    if gb.get1() != 0 {
        n_bits += 8;
        if gb.get1() != 0 {
            n_bits += 8;
            if gb.get1() != 0 {
                n_bits += 7;
            }
        }
    }
    gb.get(n_bits)
}

#[derive(Clone)]
struct Channel {
    prev_block_len: usize,
    transmit_coefs: bool,
    num_subframes: usize,
    subframe_len: [u16; MAX_SUBFRAMES],
    subframe_offset: [u16; MAX_SUBFRAMES],
    cur_subframe: usize,
    decoded_samples: usize,
    grouped: bool,
    quant_step: i32,
    reuse_sf: bool,
    scale_factor_step: i32,
    max_scale_factor: i32,
    saved_scale_factors: [[i32; MAX_BANDS]; 2],
    scale_factor_idx: usize,
    /// Which saved buffer `scale_factors` points at.
    scale_factors: usize,
    table_idx: usize,
    /// `coeffs` = `out[coeffs..]`.
    coeffs: usize,
    num_vec_coeffs: usize,
    out: Vec<f32>,
}

impl Channel {
    fn new() -> Self {
        Channel {
            prev_block_len: 0,
            transmit_coefs: false,
            num_subframes: 0,
            subframe_len: [0; MAX_SUBFRAMES],
            subframe_offset: [0; MAX_SUBFRAMES],
            cur_subframe: 0,
            decoded_samples: 0,
            grouped: false,
            quant_step: 0,
            reuse_sf: false,
            scale_factor_step: 0,
            max_scale_factor: 0,
            saved_scale_factors: [[0; MAX_BANDS]; 2],
            scale_factor_idx: 0,
            scale_factors: 0,
            table_idx: 0,
            coeffs: 0,
            num_vec_coeffs: 0,
            out: vec![0.0; OUT_LEN],
        }
    }
}

#[derive(Clone, Default)]
struct ChannelGroup {
    num_channels: usize,
    transform: bool,
    transform_band: [bool; MAX_BANDS],
    decorrelation_matrix: [f32; 4],
    /// Channel indexes (`channel_data`).
    channels: [usize; 2],
}

/// One XMA stream's decoder (`WMAProDecodeCtx`).
pub struct Decoder {
    nb_channels: usize,
    sample_rate: u32,
    log2_frame_size: u32,
    len_prefix: bool,
    dynamic_range_compression: bool,
    max_num_subframes: usize,
    subframe_len_bits: u32,
    max_subframe_len_bit: bool,
    min_samples_per_subframe: usize,
    num_sfb: [usize; BLOCK_SIZES],
    sfb_offsets: [[usize; MAX_BANDS]; BLOCK_SIZES],
    sf_offsets: [[[usize; MAX_BANDS]; BLOCK_SIZES]; BLOCK_SIZES],
    imdct: Vec<Imdct>,
    tmp: Vec<f32>,

    pb: BitWriter,
    pgb: BitReader,
    next_packet_start: usize,
    packet_offset: usize,
    num_saved_bits: usize,
    frame_offset: usize,
    subframe_offset: usize,
    pub packet_loss: bool,
    pub packet_done: bool,
    pub eof_done: bool,

    frame_num: u32,
    gb: BitReader,
    buf_bit_size: usize,
    drc_gain: u32,
    skip_frame: bool,
    parsed_all_subframes: bool,
    pub skip_packets: u32,

    subframe_len: usize,
    channels_for_cur_subframe: usize,
    channel_indexes_for_cur_subframe: [usize; 2],
    num_bands: usize,
    transmit_num_vec_coeffs: bool,
    table_idx: usize,
    esc_len: u32,
    num_chgroups: usize,
    chgroup: [ChannelGroup; 2],
    channel: [Channel; 2],

    pub trim_start: u32,
    pub trim_end: u32,
}

#[derive(Debug)]
pub struct Invalid;

/// What one `decode_packet` call produced.
pub struct Output {
    /// A frame of `SAMPLES_PER_FRAME` samples per channel is in the frame buffer.
    pub got_frame: bool,
    /// The frame buffer was released (FFmpeg's `av_frame_unref` on a skipped frame).
    pub unref: bool,
}

impl Decoder {
    /// `decode_init` for XMA2 with a 34-byte XMA2WAVEFORMATEX: `channels` 1 or 2.
    pub fn new(channels: usize, sample_rate: u32) -> Result<Decoder, Invalid> {
        if !(1..=2).contains(&channels) {
            return Err(Invalid);
        }
        let decode_flags: u32 = 0x10d6;
        let bits_per_sample = 16u32;
        let log2_frame_size = av_log2(BLOCK_ALIGN as u32) + 4;
        let len_prefix = decode_flags & 0x40 != 0;
        let samples_per_frame = SAMPLES_PER_FRAME;
        let log2_max_num_subframes = (decode_flags & 0x38) >> 3;
        let max_num_subframes = 1usize << log2_max_num_subframes;
        let max_subframe_len_bit = max_num_subframes == 16 || max_num_subframes == 4;
        let subframe_len_bits = av_log2(log2_max_num_subframes) + 1;
        let num_possible_block_sizes = log2_max_num_subframes as usize + 1;
        let min_samples_per_subframe = samples_per_frame / max_num_subframes;
        let dynamic_range_compression = decode_flags & 0x80 != 0;

        // get_rate (XMA)
        let rate = if sample_rate > 44100 {
            48000
        } else if sample_rate > 32000 {
            44100
        } else if sample_rate > 24000 {
            32000
        } else {
            24000
        };
        let mut num_sfb = [0usize; BLOCK_SIZES];
        let mut sfb_offsets = [[0usize; MAX_BANDS]; BLOCK_SIZES];
        for i in 0..num_possible_block_sizes {
            let subframe_len = (samples_per_frame >> i) as i64;
            let mut band = 1usize;
            sfb_offsets[i][0] = 0;
            let mut x = 0;
            while x < MAX_BANDS - 1 && (sfb_offsets[i][band - 1] as i64) < subframe_len {
                let mut offset = (subframe_len * 2 * i64::from(CRITICAL_FREQ[x])) / rate + 2;
                offset &= !3;
                if offset > sfb_offsets[i][band - 1] as i64 {
                    sfb_offsets[i][band] = offset as usize;
                    band += 1;
                }
                if offset >= subframe_len {
                    break;
                }
                x += 1;
            }
            sfb_offsets[i][band - 1] = subframe_len as usize;
            num_sfb[i] = band - 1;
            if num_sfb[i] == 0 {
                return Err(Invalid);
            }
        }
        let mut sf_offsets = [[[0usize; MAX_BANDS]; BLOCK_SIZES]; BLOCK_SIZES];
        for i in 0..num_possible_block_sizes {
            for b in 0..num_sfb[i] {
                let offset = ((sfb_offsets[i][b] + sfb_offsets[i][b + 1] - 1) << i) >> 1;
                for x in 0..num_possible_block_sizes {
                    let mut v = 0;
                    while sfb_offsets[x][v + 1] << x < offset {
                        v += 1;
                        assert!(v < MAX_BANDS);
                    }
                    sf_offsets[i][x][b] = v;
                }
            }
        }
        // MDCTs for 64..512 (the sizes XMA can use).
        let imdct = (0..4)
            .map(|i| {
                let scale = 1.0
                    / f64::from(1u32 << (BLOCK_MIN_BITS + i - 1))
                    / f64::from(1u32 << (bits_per_sample - 1));
                // FFmpeg's half IMDCT is the negated cosine sum (checked against
                // its output on retail data).
                Imdct::new(1 << (BLOCK_MIN_BITS + i), -scale as f32)
            })
            .collect();
        let mut channel = [Channel::new(), Channel::new()];
        for c in channel.iter_mut().take(channels) {
            c.prev_block_len = samples_per_frame;
        }
        vlcs();
        Ok(Decoder {
            nb_channels: channels,
            sample_rate,
            log2_frame_size,
            len_prefix,
            dynamic_range_compression,
            max_num_subframes,
            subframe_len_bits,
            max_subframe_len_bit,
            min_samples_per_subframe,
            num_sfb,
            sfb_offsets,
            sf_offsets,
            imdct,
            tmp: vec![0.0; 1 << BLOCK_MAX_BITS],
            pb: BitWriter::new(MAX_FRAMESIZE + 64),
            pgb: BitReader::empty(),
            next_packet_start: 0,
            packet_offset: 0,
            num_saved_bits: 0,
            frame_offset: 0,
            subframe_offset: 0,
            packet_loss: true,
            packet_done: false,
            eof_done: false,
            frame_num: 0,
            gb: BitReader::empty(),
            buf_bit_size: 0,
            drc_gain: 0,
            skip_frame: true,
            parsed_all_subframes: false,
            skip_packets: 0,
            subframe_len: 0,
            channels_for_cur_subframe: 0,
            channel_indexes_for_cur_subframe: [0; 2],
            num_bands: 0,
            transmit_num_vec_coeffs: false,
            table_idx: 0,
            esc_len: 0,
            num_chgroups: 0,
            chgroup: Default::default(),
            channel,
            trim_start: 0,
            trim_end: 0,
        })
    }

    pub fn channels(&self) -> usize {
        self.nb_channels
    }

    fn bits_left(&self) -> i64 {
        self.gb.size() as i64 - self.gb.count() as i64
    }

    fn decode_subframe_length(&mut self, offset: usize) -> Result<usize, Invalid> {
        if offset == SAMPLES_PER_FRAME - self.min_samples_per_subframe {
            return Ok(self.min_samples_per_subframe);
        }
        if self.bits_left() < 1 {
            return Err(Invalid);
        }
        let mut frame_len_shift = 0;
        if self.max_subframe_len_bit {
            if self.gb.get1() != 0 {
                frame_len_shift = 1 + self.gb.get(self.subframe_len_bits - 1);
            }
        } else {
            frame_len_shift = self.gb.get(self.subframe_len_bits);
        }
        let subframe_len = SAMPLES_PER_FRAME >> frame_len_shift;
        if subframe_len < self.min_samples_per_subframe || subframe_len > SAMPLES_PER_FRAME {
            return Err(Invalid);
        }
        Ok(subframe_len)
    }

    fn decode_tilehdr(&mut self) -> Result<(), Invalid> {
        let mut num_samples = [0usize; 2];
        let mut contains_subframe = [false; 2];
        let mut channels_for_cur_subframe = self.nb_channels;
        let mut fixed_channel_layout = false;
        let mut min_channel_len = 0usize;
        for c in 0..self.nb_channels {
            self.channel[c].num_subframes = 0;
        }
        if self.max_num_subframes == 1 || self.gb.get1() != 0 {
            fixed_channel_layout = true;
        }
        loop {
            for c in 0..self.nb_channels {
                if num_samples[c] == min_channel_len {
                    contains_subframe[c] = if fixed_channel_layout
                        || channels_for_cur_subframe == 1
                        || min_channel_len == SAMPLES_PER_FRAME - self.min_samples_per_subframe
                    {
                        true
                    } else {
                        self.gb.get1() != 0
                    };
                } else {
                    contains_subframe[c] = false;
                }
            }
            let subframe_len = self.decode_subframe_length(min_channel_len)?;
            if subframe_len == 0 {
                return Err(Invalid);
            }
            min_channel_len += subframe_len;
            for c in 0..self.nb_channels {
                let chan = &mut self.channel[c];
                if contains_subframe[c] {
                    if chan.num_subframes >= MAX_SUBFRAMES {
                        return Err(Invalid);
                    }
                    chan.subframe_len[chan.num_subframes] = subframe_len as u16;
                    num_samples[c] += subframe_len;
                    chan.num_subframes += 1;
                    if num_samples[c] > SAMPLES_PER_FRAME {
                        return Err(Invalid);
                    }
                } else if num_samples[c] <= min_channel_len {
                    if num_samples[c] < min_channel_len {
                        channels_for_cur_subframe = 0;
                        min_channel_len = num_samples[c];
                    }
                    channels_for_cur_subframe += 1;
                }
            }
            if min_channel_len >= SAMPLES_PER_FRAME {
                break;
            }
        }
        for c in 0..self.nb_channels {
            let mut offset = 0u16;
            for i in 0..self.channel[c].num_subframes {
                self.channel[c].subframe_offset[i] = offset;
                offset = offset.wrapping_add(self.channel[c].subframe_len[i]);
            }
        }
        Ok(())
    }

    fn decode_channel_transform(&mut self) -> Result<(), Invalid> {
        self.num_chgroups = 0;
        if self.nb_channels > 1 {
            let mut remaining_channels = self.channels_for_cur_subframe;
            if self.gb.get1() != 0 {
                return Err(Invalid); // "Channel transform bit"
            }
            while remaining_channels > 0 && self.num_chgroups < self.channels_for_cur_subframe {
                let g = self.num_chgroups;
                self.chgroup[g].num_channels = 0;
                self.chgroup[g].transform = false;
                let mut n = 0;
                if remaining_channels > 2 {
                    return Err(Invalid); // more than two channels: not XMA
                } else {
                    self.chgroup[g].num_channels = remaining_channels;
                    for i in 0..self.channels_for_cur_subframe {
                        let idx = self.channel_indexes_for_cur_subframe[i];
                        if !self.channel[idx].grouped {
                            self.chgroup[g].channels[n] = idx;
                            n += 1;
                        }
                        self.channel[idx].grouped = true;
                    }
                }
                if self.chgroup[g].num_channels == 2 {
                    if self.gb.get1() != 0 {
                        if self.gb.get1() != 0 {
                            return Err(Invalid); // "Unknown channel transform type"
                        }
                    } else {
                        self.chgroup[g].transform = true;
                        self.chgroup[g].decorrelation_matrix = if self.nb_channels == 2 {
                            [1.0, -1.0, 1.0, 1.0]
                        } else {
                            [0.70703125, -0.70703125, 0.70703125, 0.70703125]
                        };
                    }
                }
                if self.chgroup[g].transform {
                    if self.gb.get1() == 0 {
                        for i in 0..self.num_bands {
                            self.chgroup[g].transform_band[i] = self.gb.get1() != 0;
                        }
                    } else {
                        for i in 0..self.num_bands {
                            self.chgroup[g].transform_band[i] = true;
                        }
                    }
                }
                remaining_channels -= self.chgroup[g].num_channels;
                self.num_chgroups += 1;
            }
        }
        Ok(())
    }

    fn decode_coeffs(&mut self, c: usize) -> Result<(), Invalid> {
        const FVAL: [f32; 16] = [
            0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0,
        ];
        let v = vlcs();
        let vlctable = self.gb.get1() as usize;
        let vlc = &v.coef[vlctable];
        let (run, level): (&[u16], &[f32]) = if vlctable == 1 {
            (&COEF1_RUN, &COEF1_LEVEL)
        } else {
            (&COEF0_RUN, &COEF0_LEVEL)
        };
        let mut rl_mode = false;
        let mut cur_coeff = 0usize;
        let mut num_zeros = 0usize;
        let base = self.channel[c].coeffs;
        let num_vec_coeffs = self.channel[c].num_vec_coeffs;
        while (self.transmit_num_vec_coeffs || !rl_mode) && cur_coeff + 3 < num_vec_coeffs {
            let mut vals = [0f32; 4];
            let idx = v.vec4.read(&mut self.gb);
            if idx < 0 {
                let mut i = 0;
                while i < 4 {
                    let idx = v.vec2.read(&mut self.gb);
                    if idx < 0 {
                        let mut v0 = v.vec1.read(&mut self.gb) as u32;
                        if v0 == HUFF_VEC1_SIZE as u32 - 1 {
                            v0 = v0.wrapping_add(get_large_val(&mut self.gb));
                        }
                        let mut v1 = v.vec1.read(&mut self.gb) as u32;
                        if v1 == HUFF_VEC1_SIZE as u32 - 1 {
                            v1 = v1.wrapping_add(get_large_val(&mut self.gb));
                        }
                        vals[i] = v0 as f32;
                        vals[i + 1] = v1 as f32;
                    } else {
                        vals[i] = FVAL[(idx >> 4) as usize & 0xF];
                        vals[i + 1] = FVAL[(idx & 0xF) as usize];
                    }
                    i += 2;
                }
            } else {
                vals[0] = FVAL[(idx >> 12) as usize & 0xF];
                vals[1] = FVAL[((idx >> 8) & 0xF) as usize];
                vals[2] = FVAL[((idx >> 4) & 0xF) as usize];
                vals[3] = FVAL[(idx & 0xF) as usize];
            }
            for val in vals {
                // FFmpeg tests the float's bits: any non-zero pattern.
                if val.to_bits() != 0 {
                    let positive = self.gb.get1() != 0;
                    self.channel[c].out[base + cur_coeff] = if positive { val } else { -val };
                    num_zeros = 0;
                } else {
                    self.channel[c].out[base + cur_coeff] = 0.0;
                    num_zeros += 1;
                    rl_mode |= num_zeros > self.subframe_len >> 8;
                }
                cur_coeff += 1;
            }
        }
        if cur_coeff < self.subframe_len {
            for x in &mut self.channel[c].out[base + cur_coeff..base + self.subframe_len] {
                *x = 0.0;
            }
            // ff_wma_run_level_decode(version 1, block_len = num_coefs = subframe_len,
            // frame_len_bits = esc_len)
            let coef_mask = self.subframe_len - 1;
            let num_coefs = self.subframe_len;
            let mut offset = cur_coeff;
            while offset < num_coefs {
                let code = vlc.read(&mut self.gb);
                if code > 1 {
                    let code = code as usize;
                    offset += usize::from(run[code]);
                    let positive = self.gb.get1() != 0;
                    let l = level[code];
                    self.channel[c].out[base + (offset & coef_mask)] =
                        if positive { l } else { -l };
                } else if code == 1 {
                    break;
                } else {
                    let level = get_large_val(&mut self.gb) as i32;
                    if self.gb.get1() != 0 {
                        if self.gb.get1() != 0 {
                            if self.gb.get1() != 0 {
                                return Err(Invalid); // broken escape sequence
                            } else {
                                offset += self.gb.get(self.esc_len) as usize + 4;
                            }
                        } else {
                            offset += self.gb.get(2) as usize + 1;
                        }
                    }
                    let sign = self.gb.get1() as i32 - 1;
                    self.channel[c].out[base + (offset & coef_mask)] =
                        ((level ^ sign).wrapping_sub(sign)) as f32;
                }
                offset += 1;
            }
            if offset > num_coefs {
                return Err(Invalid);
            }
        }
        Ok(())
    }

    fn decode_scale_factors(&mut self) -> Result<(), Invalid> {
        let v = vlcs();
        for i in 0..self.channels_for_cur_subframe {
            let c = self.channel_indexes_for_cur_subframe[i];
            let num_bands = self.num_bands;
            let table_idx = self.table_idx;
            let ch = &mut self.channel[c];
            ch.scale_factors = 1 - ch.scale_factor_idx;
            let sfi = ch.scale_factors;
            if ch.reuse_sf {
                let sf_offsets = &self.sf_offsets[table_idx][ch.table_idx];
                for b in 0..num_bands {
                    ch.saved_scale_factors[sfi][b] =
                        ch.saved_scale_factors[ch.scale_factor_idx][sf_offsets[b]];
                }
            }
            if ch.cur_subframe == 0 || self.gb.get1() != 0 {
                if !ch.reuse_sf {
                    ch.scale_factor_step = self.gb.get(2) as i32 + 1;
                    let mut val = 45 / ch.scale_factor_step;
                    for b in 0..num_bands {
                        val += v.sf.read(&mut self.gb);
                        ch.saved_scale_factors[sfi][b] = val;
                    }
                } else {
                    let mut i = 0usize;
                    while i < num_bands {
                        let idx = v.sf_rl.read(&mut self.gb);
                        let (skip, val, sign);
                        if idx == 0 {
                            let code = self.gb.get(14) as i32;
                            val = code >> 6;
                            sign = (code & 1) - 1;
                            skip = ((code & 0x3f) >> 1) as usize;
                        } else if idx == 1 {
                            break;
                        } else {
                            let idx = idx as usize;
                            skip = usize::from(SCALE_RL_RUN[idx]);
                            val = i32::from(SCALE_RL_LEVEL[idx]);
                            sign = self.gb.get1() as i32 - 1;
                        }
                        i += skip;
                        if i >= num_bands {
                            return Err(Invalid);
                        }
                        ch.saved_scale_factors[sfi][i] += (val ^ sign) - sign;
                        i += 1;
                    }
                }
                ch.scale_factor_idx = 1 - ch.scale_factor_idx;
                ch.table_idx = table_idx;
                ch.reuse_sf = true;
            }
            let sf = &ch.saved_scale_factors[sfi][..num_bands];
            ch.max_scale_factor = sf.iter().copied().max().unwrap_or(0);
        }
        Ok(())
    }

    fn inverse_channel_transform(&mut self) {
        let offsets = self.sfb_offsets[self.table_idx];
        for i in 0..self.num_chgroups {
            let g = &self.chgroup[i];
            if !g.transform {
                continue;
            }
            let n = g.num_channels;
            for b in 0..self.num_bands {
                let start = offsets[b];
                let end = offsets[b + 1].min(self.subframe_len);
                if g.transform_band[b] {
                    for y in start..end {
                        let mut data = [0f32; 2];
                        for k in 0..n {
                            let ch = &self.channel[g.channels[k]];
                            data[k] = ch.out[ch.coeffs + y];
                        }
                        let mut m = 0;
                        for k in 0..n {
                            let mut sum = 0f32;
                            for d in data.iter().take(n) {
                                sum += *d * g.decorrelation_matrix[m];
                                m += 1;
                            }
                            let ch = &mut self.channel[g.channels[k]];
                            let at = ch.coeffs + y;
                            ch.out[at] = sum;
                        }
                    }
                } else if self.nb_channels == 2 {
                    let mul = (181.0f64 / 128.0) as f32;
                    for k in 0..2 {
                        let ch = &mut self.channel[g.channels[k]];
                        let base = ch.coeffs;
                        for x in &mut ch.out[base + start..base + end] {
                            *x *= mul;
                        }
                    }
                }
            }
        }
    }

    fn window(&mut self) {
        let v = vlcs();
        for i in 0..self.channels_for_cur_subframe {
            let c = self.channel_indexes_for_cur_subframe[i];
            let ch = &mut self.channel[c];
            let mut winlen = ch.prev_block_len;
            let mut start = ch.coeffs - (winlen >> 1);
            if self.subframe_len < winlen {
                start += (winlen - self.subframe_len) >> 1;
                winlen = self.subframe_len;
            }
            let window = &v.windows[(av_log2(winlen as u32) - BLOCK_MIN_BITS) as usize];
            let len = winlen >> 1;
            // vector_fmul_window(start, start, start + len, window, len), in place.
            let buf = &mut ch.out[start..start + 2 * len];
            // FFmpeg walks i = -len..0 and j = len-1..0 around the middle:
            // s0 = src0[len + i], s1 = src1[j], wi = win[len + i], wj = win[len + j].
            for k in 0..len {
                let lo = k; // len + i
                let hi = 2 * len - 1 - k; // len + j
                let s0 = buf[lo];
                let s1 = buf[hi];
                let wi = window[lo];
                let wj = window[hi];
                buf[lo] = s0 * wj - s1 * wi;
                buf[hi] = s0 * wi + s1 * wj;
            }
            ch.prev_block_len = self.subframe_len;
        }
    }

    fn decode_subframe(&mut self) -> Result<(), Invalid> {
        let mut offset = SAMPLES_PER_FRAME;
        let mut subframe_len = SAMPLES_PER_FRAME;
        let mut total_samples = (SAMPLES_PER_FRAME * self.nb_channels) as i64;
        let mut transmit_coeffs = false;
        self.subframe_offset = self.gb.count();
        for i in 0..self.nb_channels {
            self.channel[i].grouped = false;
            if offset > self.channel[i].decoded_samples {
                offset = self.channel[i].decoded_samples;
                subframe_len = usize::from(
                    self.channel[i].subframe_len
                        [self.channel[i].cur_subframe.min(MAX_SUBFRAMES - 1)],
                );
            }
        }
        self.channels_for_cur_subframe = 0;
        for i in 0..self.nb_channels {
            let cur = self.channel[i].cur_subframe.min(MAX_SUBFRAMES - 1);
            total_samples -= self.channel[i].decoded_samples as i64;
            if offset == self.channel[i].decoded_samples
                && subframe_len == usize::from(self.channel[i].subframe_len[cur])
            {
                total_samples -= i64::from(self.channel[i].subframe_len[cur]);
                self.channel[i].decoded_samples += usize::from(self.channel[i].subframe_len[cur]);
                self.channel_indexes_for_cur_subframe[self.channels_for_cur_subframe] = i;
                self.channels_for_cur_subframe += 1;
            }
        }
        if total_samples == 0 {
            self.parsed_all_subframes = true;
        }
        if subframe_len == 0 {
            return Err(Invalid);
        }
        self.table_idx = av_log2((SAMPLES_PER_FRAME / subframe_len) as u32) as usize;
        self.num_bands = self.num_sfb[self.table_idx];
        offset += SAMPLES_PER_FRAME >> 1;
        for i in 0..self.channels_for_cur_subframe {
            let c = self.channel_indexes_for_cur_subframe[i];
            self.channel[c].coeffs = offset;
        }
        self.subframe_len = subframe_len;
        self.esc_len = av_log2(self.subframe_len as u32 - 1) + 1;

        // extended header
        if self.gb.get1() != 0 {
            let mut num_fill_bits = self.gb.get(2) as i64;
            if num_fill_bits == 0 {
                let len = self.gb.get(4);
                num_fill_bits = i64::from(self.gb.get(len)) + 1;
            }
            if num_fill_bits >= 0 {
                if self.gb.count() as i64 + num_fill_bits > self.num_saved_bits as i64 {
                    return Err(Invalid);
                }
                self.gb.skip(num_fill_bits as usize);
            }
        }
        if self.gb.get1() != 0 {
            return Err(Invalid); // reserved bit
        }
        self.decode_channel_transform()?;
        for i in 0..self.channels_for_cur_subframe {
            let c = self.channel_indexes_for_cur_subframe[i];
            self.channel[c].transmit_coefs = self.gb.get1() != 0;
            if self.channel[c].transmit_coefs {
                transmit_coeffs = true;
            }
        }
        if transmit_coeffs {
            let mut quant_step = (90 * 16) >> 4;
            self.transmit_num_vec_coeffs = self.gb.get1() != 0;
            if self.transmit_num_vec_coeffs {
                let num_bits = av_log2(self.subframe_len.div_ceil(4) as u32) + 1;
                for i in 0..self.channels_for_cur_subframe {
                    let c = self.channel_indexes_for_cur_subframe[i];
                    let num_vec_coeffs = (self.gb.get(num_bits) as usize) << 2;
                    if num_vec_coeffs > self.subframe_len {
                        return Err(Invalid);
                    }
                    self.channel[c].num_vec_coeffs = num_vec_coeffs;
                }
            } else {
                for i in 0..self.channels_for_cur_subframe {
                    let c = self.channel_indexes_for_cur_subframe[i];
                    self.channel[c].num_vec_coeffs = self.subframe_len;
                }
            }
            let mut step = self.gb.get_signed(6);
            quant_step += step;
            if step == -32 || step == 31 {
                let sign = i32::from(step == 31) - 1;
                let mut quant = 0;
                loop {
                    if !(self.gb.count() + 5 < self.num_saved_bits) {
                        break;
                    }
                    step = self.gb.get(5) as i32;
                    if step != 31 {
                        break;
                    }
                    quant += 31;
                }
                quant_step += ((quant + step) ^ sign) - sign;
            }
            if self.channels_for_cur_subframe == 1 {
                let c = self.channel_indexes_for_cur_subframe[0];
                self.channel[c].quant_step = quant_step;
            } else {
                let modifier_len = self.gb.get(3);
                for i in 0..self.channels_for_cur_subframe {
                    let c = self.channel_indexes_for_cur_subframe[i];
                    self.channel[c].quant_step = quant_step;
                    if self.gb.get1() != 0 {
                        if modifier_len != 0 {
                            self.channel[c].quant_step += self.gb.get(modifier_len) as i32 + 1;
                        } else {
                            self.channel[c].quant_step += 1;
                        }
                    }
                }
            }
            self.decode_scale_factors()?;
        }
        for i in 0..self.channels_for_cur_subframe {
            let c = self.channel_indexes_for_cur_subframe[i];
            if self.channel[c].transmit_coefs && self.gb.count() < self.num_saved_bits {
                let _ = self.decode_coeffs(c);
            } else {
                let base = self.channel[c].coeffs;
                for x in &mut self.channel[c].out[base..base + subframe_len] {
                    *x = 0.0;
                }
            }
        }
        if transmit_coeffs {
            let tx = (av_log2(subframe_len as u32) - BLOCK_MIN_BITS) as usize;
            self.inverse_channel_transform();
            for i in 0..self.channels_for_cur_subframe {
                let c = self.channel_indexes_for_cur_subframe[i];
                let ch = &self.channel[c];
                let sf = &ch.saved_scale_factors[ch.scale_factors];
                for b in 0..self.num_bands {
                    let start = self.sfb_offsets[self.table_idx][b];
                    let end = self.sfb_offsets[self.table_idx][b + 1].min(self.subframe_len);
                    let exp = ch.quant_step - (ch.max_scale_factor - sf[b]) * ch.scale_factor_step;
                    let quant = exp10(f64::from(exp) / 20.0) as f32;
                    for k in start..end {
                        self.tmp[k] = ch.out[ch.coeffs + k] * quant;
                    }
                }
                let base = ch.coeffs;
                let ch = &mut self.channel[c];
                self.imdct[tx].run(
                    &mut ch.out[base..base + subframe_len],
                    &self.tmp[..subframe_len],
                );
            }
        }
        self.window();
        for i in 0..self.channels_for_cur_subframe {
            let c = self.channel_indexes_for_cur_subframe[i];
            if self.channel[c].cur_subframe >= self.channel[c].num_subframes {
                return Err(Invalid);
            }
            self.channel[c].cur_subframe += 1;
        }
        Ok(())
    }

    /// `decode_frame`: whether more frames follow (the trailer bit).
    fn decode_frame(&mut self, frame: &mut [Vec<f32>; 2], out: &mut Output) -> bool {
        let mut len = 0usize;
        if self.len_prefix {
            len = self.gb.get(self.log2_frame_size) as usize;
        }
        if self.decode_tilehdr().is_err() {
            self.packet_loss = true;
            return false;
        }
        if self.nb_channels > 1 && self.gb.get1() != 0 && self.gb.get1() != 0 {
            for _ in 0..self.nb_channels * self.nb_channels {
                self.gb.skip(4);
            }
        }
        if self.dynamic_range_compression {
            self.drc_gain = self.gb.get(8);
        }
        if self.gb.get1() != 0 {
            if self.gb.get1() != 0 {
                self.trim_start = self.gb.get(av_log2(SAMPLES_PER_FRAME as u32 * 2));
            }
            if self.gb.get1() != 0 {
                self.trim_end = self.gb.get(av_log2(SAMPLES_PER_FRAME as u32 * 2));
            }
        } else {
            self.trim_start = 0;
            self.trim_end = 0;
        }
        self.parsed_all_subframes = false;
        for i in 0..self.nb_channels {
            self.channel[i].decoded_samples = 0;
            self.channel[i].cur_subframe = 0;
            self.channel[i].reuse_sf = false;
        }
        while !self.parsed_all_subframes {
            if self.decode_subframe().is_err() {
                self.packet_loss = true;
                return false;
            }
        }
        for i in 0..self.nb_channels {
            frame[i][..SAMPLES_PER_FRAME]
                .copy_from_slice(&self.channel[i].out[..SAMPLES_PER_FRAME]);
        }
        for i in 0..self.nb_channels {
            let (a, b) = self.channel[i].out.split_at_mut(SAMPLES_PER_FRAME);
            a[..SAMPLES_PER_FRAME / 2].copy_from_slice(&b[..SAMPLES_PER_FRAME / 2]);
        }
        if self.skip_frame {
            self.skip_frame = false;
            out.got_frame = false;
            out.unref = true;
        } else {
            out.got_frame = true;
        }
        if self.len_prefix {
            let used = self.gb.count() as i64 - self.frame_offset as i64;
            if len as i64 != used + 2 {
                self.packet_loss = true;
                return false;
            }
            let skip = len as i64 - used - 1;
            if skip > 0 {
                self.gb.skip(skip as usize);
            }
        } else {
            while self.gb.count() < self.num_saved_bits && self.gb.get1() == 0 {}
        }
        let more_frames = self.gb.get1() != 0;
        self.frame_num += 1;
        more_frames
    }

    fn remaining_bits(&self) -> i64 {
        self.buf_bit_size as i64 - self.pgb.count() as i64
    }

    fn save_bits(&mut self, len: i64, append: bool) {
        let buflen;
        if !append {
            self.frame_offset = self.pgb.count() & 7;
            self.num_saved_bits = self.frame_offset;
            self.pb.reset();
            buflen = (self.num_saved_bits as i64 + len + 7) >> 3;
        } else {
            buflen = (self.pb.count() as i64 + len + 7) >> 3;
        }
        if len <= 0 || buflen > MAX_FRAMESIZE as i64 {
            self.packet_loss = true;
            return;
        }
        let mut len = len as usize;
        assert!(len <= self.pb.left());
        self.num_saved_bits += len;
        if !append {
            let at = self.pgb.count() >> 3;
            let src = self.pgb.bytes_from(at).to_vec();
            self.pb.copy_bits(&src, self.num_saved_bits);
        } else {
            let align = (8 - (self.pgb.count() & 7)).min(len);
            let bits = self.pgb.get(align as u32);
            self.pb.put(align as u32, bits);
            len -= align;
            let at = self.pgb.count() >> 3;
            let src = self.pgb.bytes_from(at).to_vec();
            self.pb.copy_bits(&src, len);
        }
        self.pgb.skip(len);
        self.gb = self.pb.reader(self.num_saved_bits);
        self.gb.skip(self.frame_offset);
    }

    /// `decode_packet` on the remaining bytes of the current input packet
    /// (empty = end of stream). Returns the bytes used.
    pub fn decode_packet(
        &mut self,
        buf: &[u8],
        frame: &mut [Vec<f32>; 2],
    ) -> (Result<usize, Invalid>, Output) {
        let mut out = Output {
            got_frame: false,
            unref: false,
        };
        if buf.is_empty() {
            self.packet_done = false;
            if self.eof_done {
                return (Ok(0), out);
            }
            for i in 0..self.nb_channels {
                for x in frame[i].iter_mut() {
                    *x = 0.0;
                }
                frame[i][..SAMPLES_PER_FRAME / 2]
                    .copy_from_slice(&self.channel[i].out[..SAMPLES_PER_FRAME / 2]);
            }
            self.eof_done = true;
            self.packet_done = true;
            out.got_frame = true;
            return (Ok(0), out);
        } else if self.packet_done || self.packet_loss {
            self.packet_done = false;
            let buf_size = buf.len().min(BLOCK_ALIGN);
            self.next_packet_start = buf.len() - buf_size;
            self.buf_bit_size = buf_size << 3;
            self.pgb = BitReader::new(&buf[..buf_size], buf_size * 8);
            let _num_frames = self.pgb.get(6);
            let mut num_bits_prev_frame = self.pgb.get(self.log2_frame_size) as i64;
            self.pgb.skip(3);
            self.skip_packets = self.pgb.get(8);
            if num_bits_prev_frame > 0 {
                let remaining_packet_bits = self.buf_bit_size as i64 - self.pgb.count() as i64;
                if num_bits_prev_frame >= remaining_packet_bits {
                    num_bits_prev_frame = remaining_packet_bits;
                    self.packet_done = true;
                }
                self.save_bits(num_bits_prev_frame, true);
                if !self.packet_loss {
                    self.decode_frame(frame, &mut out);
                }
            }
            if self.packet_loss {
                self.num_saved_bits = 0;
                self.packet_loss = false;
            }
        } else {
            if buf.len() < self.next_packet_start {
                self.packet_loss = true;
                return (Err(Invalid), out);
            }
            let size = buf.len() - self.next_packet_start;
            self.buf_bit_size = size << 3;
            self.pgb = BitReader::new(&buf[..size], size * 8);
            self.pgb.skip(self.packet_offset);
            let frame_size;
            if self.len_prefix
                && self.remaining_bits() > i64::from(self.log2_frame_size)
                && {
                    frame_size = self.pgb.show(self.log2_frame_size) as i64;
                    frame_size != 0
                }
                && frame_size <= self.remaining_bits()
            {
                self.save_bits(frame_size, false);
                if !self.packet_loss {
                    self.packet_done = !self.decode_frame(frame, &mut out);
                }
            } else if !self.len_prefix && self.num_saved_bits > self.gb.count() {
                self.packet_done = !self.decode_frame(frame, &mut out);
            } else {
                self.packet_done = true;
            }
        }
        if self.remaining_bits() < 0 {
            self.packet_loss = true;
        }
        if self.packet_done && !self.packet_loss && self.remaining_bits() > 0 {
            let r = self.remaining_bits();
            self.save_bits(r, false);
        }
        self.packet_offset = self.pgb.count() & 7;
        if self.packet_loss {
            return (Err(Invalid), out);
        }
        (Ok(self.pgb.count() >> 3), out)
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
}

/// FFmpeg's `ff_exp10`: `exp2(M_LOG2_10 * x)`.
fn exp10(x: f64) -> f64 {
    (std::f64::consts::LOG2_10 * x).exp2()
}
