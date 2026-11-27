//! EA-XMA to PCM in safe Rust, for WebAssembly: the decoding the Python setup
//! got from `vgmstream-cli -i` on Skate 3's EA SNR (EAAudioCore v0, codec 3)
//! RAM streams, without running a program.
//!
//! - [`ea`]: vgmstream's EA-XMA handling (`ea_eaac.c`, `ea_eaac_streamfile.h`):
//!   the SNR header, one block per segment (two when the sound loops from a
//!   point other than its start), each 1/2-channel layer's XMA packets pulled
//!   out of the block and padded to 2048 bytes.
//! - [`xma`] and [`wmapro`]: FFmpeg's XMA2 decoder (`wmaprodec.c`) with the
//!   parts of libavcodec's decode loop that shape its output.
//!
//! The output matches vgmstream's PCM16 (`sample * 32767`, truncated) up to
//! the last bit of rounding: the MDCT is computed in a different order than
//! FFmpeg's, so an occasional sample can differ by 1.
//!
//! License: GPL-3.0-only (this crate), porting FFmpeg (LGPL-2.1-or-later)
//! and vgmstream (ISC).
// Loops and declarations kept in the shape of the C they port, to read
// side by side with it.
#![allow(clippy::needless_range_loop, clippy::needless_late_init)]

pub mod bits;
pub mod ea;
pub mod mdct;
pub mod tables;
pub mod vlc;
pub mod wmapro;
pub mod xma;

pub use ea::{Pcm, decode_snr};
