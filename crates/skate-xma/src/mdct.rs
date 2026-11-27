//! The half inverse MDCT FFmpeg's WMA Pro decoder uses (`av_tx` float MDCT,
//! inverse, not full): `len` coefficients in, the middle `len` samples of the
//! `2 * len` IMDCT out, times `scale`:
//!
//! `out[m] = scale * sum_k in[k] * cos(pi / len * (m + len + 1/2) * (k + 1/2))`
//!
//! computed as a DCT-IV through a complex FFT of `len / 2` points.
use std::f64::consts::PI;

#[derive(Clone, Copy, Default)]
struct Complex {
    re: f32,
    im: f32,
}

impl Complex {
    #[inline]
    fn mul(self, o: Complex) -> Complex {
        Complex {
            re: self.re * o.re - self.im * o.im,
            im: self.re * o.im + self.im * o.re,
        }
    }
}

pub struct Imdct {
    len: usize,
    scale: f32,
    pre: Vec<Complex>,
    post: Vec<Complex>,
    fft: Vec<Complex>,
    bitrev: Vec<u32>,
    work: Vec<Complex>,
}

impl Imdct {
    pub fn new(len: usize, scale: f32) -> Imdct {
        assert!(len.is_power_of_two() && len >= 8);
        let half = len / 2;
        let l = len as f64;
        let pre = (0..half)
            .map(|n| {
                let a = -PI * (4.0 * n as f64 + 1.0) / (4.0 * l);
                Complex {
                    re: a.cos() as f32,
                    im: a.sin() as f32,
                }
            })
            .collect();
        let post = (0..half)
            .map(|k| {
                let a = -PI * k as f64 / l;
                Complex {
                    re: a.cos() as f32,
                    im: a.sin() as f32,
                }
            })
            .collect();
        let fft = (0..half / 2)
            .map(|k| {
                let a = -2.0 * PI * k as f64 / half as f64;
                Complex {
                    re: a.cos() as f32,
                    im: a.sin() as f32,
                }
            })
            .collect();
        let bits = half.trailing_zeros();
        let bitrev = (0..half as u32)
            .map(|i| {
                if bits == 0 {
                    0
                } else {
                    i.reverse_bits() >> (32 - bits)
                }
            })
            .collect();
        Imdct {
            len,
            scale,
            pre,
            post,
            fft,
            bitrev,
            work: vec![Complex::default(); half],
        }
    }

    /// `out` and `input` hold `len` values each.
    pub fn run(&mut self, out: &mut [f32], input: &[f32]) {
        let len = self.len;
        let half = len / 2;
        // z[k] = (-1)^k * in[len - 1 - k]; out[m] = (-1)^m * DCT-IV(z)[m].
        let z = |k: usize| {
            let v = input[len - 1 - k];
            if k & 1 == 1 { -v } else { v }
        };
        for n in 0..half {
            let v = Complex {
                re: z(2 * n),
                im: z(len - 1 - 2 * n),
            };
            self.work[self.bitrev[n] as usize] = v.mul(self.pre[n]);
        }
        // In-place radix-2 FFT (forward).
        let mut size = 2;
        while size <= half {
            let step = half / size;
            for start in (0..half).step_by(size) {
                for j in 0..size / 2 {
                    let w = self.fft[j * step];
                    let a = self.work[start + j];
                    let b = self.work[start + j + size / 2].mul(w);
                    self.work[start + j] = Complex {
                        re: a.re + b.re,
                        im: a.im + b.im,
                    };
                    self.work[start + j + size / 2] = Complex {
                        re: a.re - b.re,
                        im: a.im - b.im,
                    };
                }
            }
            size *= 2;
        }
        for k in 0..half {
            let w = self.work[k].mul(self.post[k]);
            // DCT-IV: c[2k] = re, c[len-1-2k] = -im; then the (-1)^m sign.
            let even = 2 * k;
            let odd = len - 1 - 2 * k;
            out[even] = w.re * self.scale; // even index: (-1)^m = +1
            out[odd] = w.im * self.scale; // odd index: -(-im)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn naive(input: &[f32], scale: f64) -> Vec<f64> {
        let l = input.len();
        (0..l)
            .map(|m| {
                let mut s = 0.0;
                for (k, &x) in input.iter().enumerate() {
                    s += f64::from(x)
                        * (PI / l as f64 * (m as f64 + l as f64 + 0.5) * (k as f64 + 0.5)).cos();
                }
                s * scale
            })
            .collect()
    }

    #[test]
    fn matches_definition() {
        for len in [64usize, 128, 256, 512, 1024] {
            let input: Vec<f32> = (0..len)
                .map(|i| {
                    ((i * 7919 % 1000) as f32 / 500.0 - 1.0) * if i % 3 == 0 { 3.0 } else { 1.0 }
                })
                .collect();
            let mut t = Imdct::new(len, 0.5);
            let mut out = vec![0f32; len];
            t.run(&mut out, &input);
            let want = naive(&input, 0.5);
            for (a, b) in out.iter().zip(&want) {
                assert!(
                    (f64::from(*a) - b).abs() < 1e-3 * (1.0 + b.abs()),
                    "len {len}: {a} vs {b}"
                );
            }
        }
    }
}
