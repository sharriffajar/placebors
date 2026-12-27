//! Dithering (Bayer, white noise, blue noise) and gradient-threshold debanding.

/// Dithering algorithm for bit-depth quantization (e.g. 10-bit / float -> 8-bit).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DitherMethod {
    None,
    #[default]
    Bayer,
    WhiteNoise,
    BlueNoise,
}

impl DitherMethod {
    pub const fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Bayer => "bayer",
            Self::WhiteNoise => "white_noise",
            Self::BlueNoise => "blue_noise",
        }
    }
}

/// Generates a normalized `[0, 1)` Bayer ordered-dither matrix of side length `size`
/// (must be a power of 2, clamped to 2..=64).
pub fn generate_bayer_matrix(size: usize) -> Vec<f32> {
    let mut n = size.clamp(2, 64);
    if !n.is_power_of_two() {
        n = n.next_power_of_two();
    }
    let mut mat = vec![0.0f32; n * n];
    let inv_area = 1.0 / (n * n) as f32;
    for y in 0..n {
        for x in 0..n {
            let mut v = 0usize;
            let mut xc = x ^ y;
            let mut yc = y;
            let mut bit = n >> 1;
            while bit > 0 {
                v = (v << 2) | (((xc & bit) != 0) as usize * 2) | (((yc & bit) != 0) as usize);
                bit >>= 1;
                let _ = &mut xc;
                let _ = &mut yc;
            }
            mat[y * n + x] = (v as f32 + 0.5) * inv_area;
        }
    }
    mat
}

/// Deterministic fast integer hash (splitmix64-style) returning `[0, 1)`.
#[inline]
pub fn hash_noise(x: u32, y: u32, seed: u32) -> f32 {
    let mut z = (x as u64)
        .wrapping_mul(0x9E3779B97F4A7C15)
        .wrapping_add((y as u64).wrapping_mul(0xBF58476D1CE4E5B9))
        .wrapping_add((seed as u64).wrapping_mul(0x94D049BB133111EB));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
    z ^= z >> 31;
    ((z >> 40) as f32) * (1.0 / 16_777_216.0)
}

/// Generates a deterministic high-frequency blue-noise-like tile of side length `size`
/// using interleaved gradient noise combined with a toroidal high-pass pass.
pub fn generate_blue_noise(size: usize) -> Vec<f32> {
    let n = size.clamp(8, 128);
    let mut raw = vec![0.0f32; n * n];
    for y in 0..n {
        for x in 0..n {
            // Interleaved gradient noise gives strong blue-noise spectral characteristics.
            let v = (52.982_918 * ((0.067_110_56 * x as f32 + 0.005_837_15 * y as f32).fract())).fract();
            raw[y * n + x] = v;
        }
    }
    // Rank-normalize into uniform [0, 1) distribution.
    let mut indices: Vec<usize> = (0..n * n).collect();
    indices.sort_by(|&a, &b| raw[a].total_cmp(&raw[b]));
    let mut out = vec![0.0f32; n * n];
    let inv = 1.0 / (n * n) as f32;
    for (rank, &idx) in indices.iter().enumerate() {
        out[idx] = (rank as f32 + 0.5) * inv;
    }
    out
}

/// Returns a dither offset in `[-0.5, 0.5)` for pixel `(x, y)`.
#[inline]
pub fn dither_offset(
    method: DitherMethod,
    x: usize,
    y: usize,
    seed: u32,
    bayer8: &[f32],
    blue32: &[f32],
) -> f32 {
    match method {
        DitherMethod::None => 0.0,
        DitherMethod::Bayer => bayer8[(y & 7) * 8 + (x & 7)] - 0.5,
        DitherMethod::WhiteNoise => hash_noise(x as u32, y as u32, seed) - 0.5,
        DitherMethod::BlueNoise => {
            let s = 32;
            let idx = (y % s) * s + ((x + (seed as usize & 31)) % s);
            blue32[idx] - 0.5
        }
    }
}

/// Precomputed dither tables to avoid per-frame allocations.
#[derive(Debug, Clone)]
pub struct DitherTables {
    pub bayer8: Vec<f32>,
    pub blue32: Vec<f32>,
}

impl Default for DitherTables {
    fn default() -> Self {
        Self::new()
    }
}

impl DitherTables {
    pub fn new() -> Self {
        Self {
            bayer8: generate_bayer_matrix(8),
            blue32: generate_blue_noise(32),
        }
    }
}

/// Quantizes a float RGB frame `[0, 1]` to 8-bit RGB using precomputed [`DitherTables`]
/// with zero per-frame heap allocations.
pub fn dither_frame_f32_to_u8_with_tables(
    src_rgb: &[f32],
    dst_u8: &mut [u8],
    width: usize,
    height: usize,
    method: DitherMethod,
    seed: u32,
    tables: &DitherTables,
) {
    let total = width * height * 3;
    assert!(src_rgb.len() >= total);
    assert!(dst_u8.len() >= total);
    let bayer8 = tables.bayer8.as_slice();
    let blue32 = tables.blue32.as_slice();

    for y in 0..height {
        let row_start = y * width * 3;
        let src_row = &src_rgb[row_start..row_start + width * 3];
        let dst_row = &mut dst_u8[row_start..row_start + width * 3];
        let bayer_row = (y & 7) * 8;
        let blue_row = (y & 31) * 32;
        let x_shift = seed as usize & 31;

        for (x, (sp, dp)) in src_row
            .chunks_exact(3)
            .zip(dst_row.chunks_exact_mut(3))
            .enumerate()
        {
            let off = match method {
                DitherMethod::None => 0.0,
                DitherMethod::Bayer => bayer8[bayer_row + (x & 7)] - 0.5,
                DitherMethod::WhiteNoise => hash_noise(x as u32, y as u32, seed) - 0.5,
                DitherMethod::BlueNoise => blue32[blue_row + ((x + x_shift) & 31)] - 0.5,
            };
            dp[0] = (sp[0].clamp(0.0, 1.0) * 255.0 + off).clamp(0.0, 255.0).round() as u8;
            dp[1] = (sp[1].clamp(0.0, 1.0) * 255.0 + off).clamp(0.0, 255.0).round() as u8;
            dp[2] = (sp[2].clamp(0.0, 1.0) * 255.0 + off).clamp(0.0, 255.0).round() as u8;
        }
    }
}

/// Quantizes a float RGB frame `[0, 1]` to 8-bit RGB using the selected dither method.
pub fn dither_frame_f32_to_u8(
    src_rgb: &[f32],
    dst_u8: &mut [u8],
    width: usize,
    height: usize,
    method: DitherMethod,
    seed: u32,
) {
    let tables = DitherTables::new();
    dither_frame_f32_to_u8_with_tables(src_rgb, dst_u8, width, height, method, seed, &tables);
}

/// Parameters for neighborhood gradient-threshold debanding.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DebandParams {
    pub iterations: u32,
    pub threshold: f32,
    pub radius: f32,
    pub grain: f32,
}

impl Default for DebandParams {
    fn default() -> Self {
        Self {
            iterations: 1,
            threshold: 0.015,
            radius: 16.0,
            grain: 0.002,
        }
    }
}

/// Applies a pure-Rust neighborhood gradient-threshold debanding pass to an RGB f32 frame.
pub fn deband_frame_rgb(
    src: &[f32],
    dst: &mut [f32],
    width: usize,
    height: usize,
    params: &DebandParams,
) {
    let total = width * height * 3;
    assert!(src.len() >= total && dst.len() >= total);
    if width < 2 || height < 2 || params.iterations == 0 {
        dst[..total].copy_from_slice(&src[..total]);
        return;
    }

    let w_i = width as isize;
    let h_i = height as isize;
    let iters = params.iterations.min(8);

    for y in 0..height {
        for x in 0..width {
            let base = (y * width + x) * 3;
            let mut cur = [src[base], src[base + 1], src[base + 2]];

            for i in 1..=iters {
                let dist = params.radius * (i as f32 / iters as f32);
                let h1 = hash_noise(x as u32, y as u32, i * 17);
                let h2 = hash_noise(y as u32, x as u32, i * 31 + 7);
                let dx = ((h1 * 2.0 - 1.0) * dist).round() as isize;
                let dy = ((h2 * 2.0 - 1.0) * dist).round() as isize;

                let sx1 = (x as isize + dx).clamp(0, w_i - 1) as usize;
                let sy1 = (y as isize + dy).clamp(0, h_i - 1) as usize;
                let sx2 = (x as isize - dx).clamp(0, w_i - 1) as usize;
                let sy2 = (y as isize - dy).clamp(0, h_i - 1) as usize;
                let sx3 = (x as isize + dy).clamp(0, w_i - 1) as usize;
                let sy3 = (y as isize - dx).clamp(0, h_i - 1) as usize;
                let sx4 = (x as isize - dy).clamp(0, w_i - 1) as usize;
                let sy4 = (y as isize + dx).clamp(0, h_i - 1) as usize;

                let p1 = (sy1 * width + sx1) * 3;
                let p2 = (sy2 * width + sx2) * 3;
                let p3 = (sy3 * width + sx3) * 3;
                let p4 = (sy4 * width + sx4) * 3;

                let thresh = params.threshold * i as f32;
                for c in 0..3 {
                    let avg = 0.25 * (src[p1 + c] + src[p2 + c] + src[p3 + c] + src[p4 + c]);
                    if (cur[c] - avg).abs() < thresh {
                        cur[c] = avg;
                    }
                }
            }

            if params.grain > 0.0 {
                let g = (hash_noise(x as u32, y as u32, 991) - 0.5) * params.grain;
                cur[0] = (cur[0] + g).clamp(0.0, 1.0);
                cur[1] = (cur[1] + g).clamp(0.0, 1.0);
                cur[2] = (cur[2] + g).clamp(0.0, 1.0);
            }

            dst[base] = cur[0];
            dst[base + 1] = cur[1];
            dst[base + 2] = cur[2];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bayer_matrix_properties() {
        let m = generate_bayer_matrix(8);
        assert_eq!(m.len(), 64);
        assert!(m.iter().all(|&v| (0.0..1.0).contains(&v)));
        let mean: f32 = m.iter().sum::<f32>() / m.len() as f32;
        assert!((mean - 0.5).abs() < 0.01);
    }

    #[test]
    fn blue_noise_uniform() {
        let bn = generate_blue_noise(32);
        assert_eq!(bn.len(), 1024);
        let mean: f32 = bn.iter().sum::<f32>() / bn.len() as f32;
        assert!((mean - 0.5).abs() < 0.01);
    }

    #[test]
    fn deband_smooths_banding_ramp() {
        let w = 64;
        let h = 16;
        let mut src = vec![0.0f32; w * h * 3];
        for y in 0..h {
            for x in 0..w {
                let step = ((x / 8) as f32) * 0.01 + 0.2;
                let idx = (y * w + x) * 3;
                src[idx] = step;
                src[idx + 1] = step;
                src[idx + 2] = step;
            }
        }
        let mut dst = vec![0.0f32; src.len()];
        let params = DebandParams {
            iterations: 2,
            threshold: 0.02,
            radius: 10.0,
            grain: 0.0,
        };
        deband_frame_rgb(&src, &mut dst, w, h, &params);
        let diff: f32 = src.iter().zip(dst.iter()).map(|(a, b)| (a - b).abs()).sum();
        assert!(diff > 0.01);
    }
}
