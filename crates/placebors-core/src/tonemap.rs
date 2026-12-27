//! HDR tone-mapping operators, LUT generation, and full frame pipeline.

use crate::colorimetry::{gamut_conversion_matrix, gamut_map_rgb, luminance, GamutMapMethod, Primaries};
use crate::transfer::{eotf_nits, oetf, Transfer, PQ_MAX_NITS, SDR_REFERENCE_NITS};

/// Supported HDR-to-SDR (and HDR-to-HDR) tone-mapping operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ToneMapMethod {
    Clip,
    Reinhard,
    Hable,
    Mobius,
    #[default]
    Bt2390,
    Spline,
}

impl ToneMapMethod {
    pub const ALL: [Self; 6] = [
        Self::Clip,
        Self::Reinhard,
        Self::Hable,
        Self::Mobius,
        Self::Bt2390,
        Self::Spline,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Clip => "clip",
            Self::Reinhard => "reinhard",
            Self::Hable => "hable",
            Self::Mobius => "mobius",
            Self::Bt2390 => "bt2390",
            Self::Spline => "spline",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "clip" => Some(Self::Clip),
            "reinhard" => Some(Self::Reinhard),
            "hable" => Some(Self::Hable),
            "mobius" => Some(Self::Mobius),
            "bt2390" => Some(Self::Bt2390),
            "spline" => Some(Self::Spline),
            _ => None,
        }
    }
}

/// Parameters controlling tone-mapping behavior.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToneMapParams {
    pub method: ToneMapMethod,
    pub src_peak_nits: f32,
    pub dst_peak_nits: f32,
    pub src_min_nits: f32,
    pub dst_min_nits: f32,
    pub exposure: f32,
    pub contrast: f32,
    pub knee_adaptation: f32,
    pub knee_min: f32,
    pub knee_max: f32,
    pub knee_default: f32,
    pub desaturation: f32,
    pub gamut_map: GamutMapMethod,
}

impl Default for ToneMapParams {
    fn default() -> Self {
        Self {
            method: ToneMapMethod::Bt2390,
            src_peak_nits: 1000.0,
            dst_peak_nits: SDR_REFERENCE_NITS,
            src_min_nits: 0.0,
            dst_min_nits: 0.0,
            exposure: 1.0,
            contrast: 0.5,
            knee_adaptation: 0.4,
            knee_min: 0.1,
            knee_max: 0.8,
            knee_default: 0.4,
            desaturation: 0.5,
            gamut_map: GamutMapMethod::Perceptual,
        }
    }
}

/// Uncharted 2 (Hable) filmic curve helper.
#[inline]
fn hable_partial(x: f32) -> f32 {
    const A: f32 = 0.15;
    const B: f32 = 0.50;
    const C: f32 = 0.10;
    const D: f32 = 0.20;
    const E: f32 = 0.02;
    const F: f32 = 0.30;
    ((x * (A * x + C * B) + D * E) / (x * (A * x + B) + D * F)) - E / F
}

/// Maps normalized linear luminance `x = luma_nits / dst_peak_nits` (with `src_peak = src_peak_nits / dst_peak_nits`)
/// into target display normalized linear luminance `[0, 1]`.
#[inline]
pub fn tone_map_scalar(luma_nits: f32, params: &ToneMapParams) -> f32 {
    if !luma_nits.is_finite() {
        return if luma_nits.is_infinite() && luma_nits.is_sign_positive() {
            1.0
        } else {
            0.0
        };
    }
    let dst_peak = if params.dst_peak_nits.is_finite() {
        params.dst_peak_nits.max(1.0)
    } else {
        SDR_REFERENCE_NITS
    };
    let src_peak = if params.src_peak_nits.is_finite() {
        params.src_peak_nits.max(dst_peak)
    } else {
        PQ_MAX_NITS.max(dst_peak)
    };
    let exposure = if params.exposure.is_finite() {
        params.exposure.max(0.0)
    } else {
        1.0
    };
    let x_nits = (luma_nits * exposure).max(0.0);
    if !x_nits.is_finite() {
        return 1.0;
    }
    if x_nits <= 0.0 {
        return 0.0;
    }

    match params.method {
        ToneMapMethod::Clip => (x_nits / dst_peak).clamp(0.0, 1.0),
        ToneMapMethod::Reinhard => {
            // Extended Reinhard with white point matching src_peak.
            let c = params.contrast.clamp(0.05, 0.95);
            let offset = (1.0 - c) / c;
            let x = (x_nits / dst_peak).min(src_peak / dst_peak);
            let p = (src_peak / dst_peak).max(1.0);
            let num = x * (1.0 + x / (p * p));
            let den = x + offset * 0.25 + 1.0 - offset * 0.25;
            (num / den.max(1e-6)).clamp(0.0, 1.0)
        }
        ToneMapMethod::Hable => {
            let w = (src_peak / dst_peak).max(1.0);
            let x = (x_nits / dst_peak).min(w * 2.0);
            let mapped = hable_partial(x) / hable_partial(w).max(1e-6);
            mapped.clamp(0.0, 1.0)
        }
        ToneMapMethod::Mobius => {
            // Mobius linear-below-j, hyperbolic-above-j transition.
            let p = (src_peak / dst_peak).max(1.001);
            let x = (x_nits / dst_peak).min(p * 2.0);
            let j = params.knee_default.clamp(0.01, 0.95);
            if x <= j {
                return x.clamp(0.0, 1.0);
            }
            let a = -j * j * (p - 1.0) / (j * j - 2.0 * j + p).max(1e-6);
            let b = (j * j - 2.0 * j * p + p) / (p - 1.0).max(1e-6);
            let m = (b * b + 2.0 * b * j + j * j) / (b - a).max(1e-6);
            let out = m * (x + a) / (x + b).max(1e-6);
            if !out.is_finite() {
                0.0
            } else {
                out.clamp(0.0, 1.0)
            }
        }
        ToneMapMethod::Bt2390 => {
            // ITU-R BT.2390-9 EETF in PQ domain.
            let pq_in = oetf(Transfer::Pq, (x_nits / PQ_MAX_NITS).clamp(0.0, 1.0));
            let pq_src_max = oetf(Transfer::Pq, (src_peak / PQ_MAX_NITS).clamp(0.0, 1.0));
            let pq_dst_max = oetf(Transfer::Pq, (dst_peak / PQ_MAX_NITS).clamp(0.0, 1.0));
            let pq_src_min = oetf(Transfer::Pq, (params.src_min_nits / PQ_MAX_NITS).clamp(0.0, 1.0));
            let pq_dst_min = oetf(Transfer::Pq, (params.dst_min_nits / PQ_MAX_NITS).clamp(0.0, 1.0));

            let denom = (pq_src_max - pq_src_min).max(1e-6);
            let e1 = ((pq_in - pq_src_min) / denom).clamp(0.0, 1.0);
            let max_lum = ((pq_dst_max - pq_src_min) / denom).clamp(0.0, 1.0);
            let ks = (1.5 * max_lum - 0.5).clamp(0.0, 1.0);

            let e2 = if e1 < ks || ks >= 0.9999 {
                e1
            } else {
                let t = (e1 - ks) / (1.0 - ks);
                let t2 = t * t;
                let t3 = t2 * t;
                let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
                let h10 = t3 - 2.0 * t2 + t;
                let h01 = -2.0 * t3 + 3.0 * t2;
                let h11 = t3 - t2;
                h00 * ks + h10 * (1.0 - ks) + h01 * max_lum + h11 * 0.0
            };

            let min_lum = ((pq_dst_min - pq_src_min) / denom).clamp(0.0, 1.0);
            let e3 = e2 + min_lum * (1.0 - e2).powi(4);
            let pq_out = (e3 * denom + pq_src_min).clamp(0.0, 1.0);
            let out_nits = eotf_nits(Transfer::Pq, pq_out, PQ_MAX_NITS);
            (out_nits / dst_peak).clamp(0.0, 1.0)
        }
        ToneMapMethod::Spline => {
            // Smooth single-pivot cubic Hermite spline in PQ space.
            let pq_in = oetf(Transfer::Pq, (x_nits / PQ_MAX_NITS).clamp(0.0, 1.0));
            let pq_src = oetf(Transfer::Pq, (src_peak / PQ_MAX_NITS).clamp(0.0, 1.0)).max(1e-5);
            let pq_dst = oetf(Transfer::Pq, (dst_peak / PQ_MAX_NITS).clamp(0.0, 1.0)).max(1e-5);
            let x = (pq_in / pq_src).clamp(0.0, 1.0);
            let dst_norm = (pq_dst / pq_src).clamp(0.0, 1.0);
            let knee = params.knee_default.clamp(params.knee_min, params.knee_max).min(dst_norm);
            let out_norm = if x <= knee || knee >= dst_norm {
                x.min(dst_norm)
            } else {
                let t = (x - knee) / (1.0 - knee);
                let t2 = t * t;
                let t3 = t2 * t;
                let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
                let h10 = t3 - 2.0 * t2 + t;
                let h01 = -2.0 * t3 + 3.0 * t2;
                (h00 * knee + h10 * (1.0 - knee) * (1.0 - params.knee_adaptation * 0.5) + h01 * dst_norm)
                    .clamp(0.0, dst_norm)
            };
            let out_nits = eotf_nits(Transfer::Pq, (out_norm * pq_src).clamp(0.0, 1.0), PQ_MAX_NITS);
            (out_nits / dst_peak).clamp(0.0, 1.0)
        }
    }
}

/// Generates a 1D tone-mapping LUT over `[0, src_peak_nits]` -> `[0, 1]` linear target.
pub fn generate_lut(params: &ToneMapParams, out: &mut [f32]) {
    let n = out.len();
    if n == 0 {
        return;
    }
    if n == 1 {
        out[0] = tone_map_scalar(0.0, params);
        return;
    }
    let src_peak = params.src_peak_nits.max(params.dst_peak_nits).max(1.0);
    let inv = 1.0 / (n - 1) as f32;
    for (i, slot) in out.iter_mut().enumerate() {
        let luma_nits = (i as f32 * inv) * src_peak;
        *slot = tone_map_scalar(luma_nits, params);
    }
}

/// Fast precomputed 1D LUT for real-time 1080p/4K tone-mapping.
#[derive(Debug, Clone)]
pub struct ToneMapLut {
    table: Vec<f32>,
    inv_peak: f32,
    max_idx: f32,
}

impl ToneMapLut {
    pub fn new(params: &ToneMapParams, size: usize) -> Self {
        let len = size.max(64);
        let mut table = vec![0.0f32; len];
        let src_peak = params.src_peak_nits.max(params.dst_peak_nits).max(1.0);
        generate_lut(params, &mut table);
        Self {
            table,
            inv_peak: 1.0 / src_peak,
            max_idx: (len - 1) as f32,
        }
    }

    #[inline]
    pub fn sample(&self, luma_nits: f32) -> f32 {
        let u = (luma_nits * self.inv_peak).clamp(0.0, 1.0) * self.max_idx;
        let idx = u as usize;
        let next = (idx + 1).min(self.table.len() - 1);
        let frac = u - idx as f32;
        let a = self.table[idx];
        let b = self.table[next];
        a + (b - a) * frac
    }
}

/// Tone-maps a single linear RGB pixel (in nits) from `src_primaries` to `dst_primaries`
/// returning normalized linear RGB in `[0, 1]`.
#[inline]
pub fn tone_map_rgb(
    rgb_nits: [f32; 3],
    src_primaries: Primaries,
    dst_primaries: Primaries,
    params: &ToneMapParams,
) -> [f32; 3] {
    let clean = |c: f32| {
        if c.is_finite() {
            c.clamp(0.0, 1e9)
        } else if c.is_infinite() && c.is_sign_positive() {
            PQ_MAX_NITS
        } else {
            0.0
        }
    };
    let rgb_nits = [clean(rgb_nits[0]), clean(rgb_nits[1]), clean(rgb_nits[2])];
    let mat = gamut_conversion_matrix(src_primaries, dst_primaries);
    let mapped = mat.apply(rgb_nits);
    let mapped = [
        if mapped[0].is_finite() { mapped[0] } else { 0.0 },
        if mapped[1].is_finite() { mapped[1] } else { 0.0 },
        if mapped[2].is_finite() { mapped[2] } else { 0.0 },
    ];
    let luma = luminance(mapped, dst_primaries);
    if !luma.is_finite() || luma <= 1e-6 {
        return [0.0, 0.0, 0.0];
    }
    let target_luma = tone_map_scalar(luma, params);
    let scale = target_luma / luma;
    let scaled = [mapped[0] * scale, mapped[1] * scale, mapped[2] * scale];
    gamut_map_rgb(scaled, dst_primaries, params.gamut_map, 0.75)
}

/// Batch tone-maps an array of linear RGB pixels in nits using a precomputed LUT,
/// encoding the output with `dst_transfer`.
pub fn tone_map_frame_nits(
    src_rgb_nits: &[[f32; 3]],
    dst_rgb: &mut [[f32; 3]],
    src_primaries: Primaries,
    dst_primaries: Primaries,
    dst_transfer: Transfer,
    params: &ToneMapParams,
) {
    assert_eq!(src_rgb_nits.len(), dst_rgb.len());
    let mat = gamut_conversion_matrix(src_primaries, dst_primaries);
    let same_gamut = src_primaries == dst_primaries;
    let lut = ToneMapLut::new(params, 1024);
    let w = dst_primaries.luma_weights();
    let exp = params.exposure;
    let method = params.gamut_map;

    for (src, dst) in src_rgb_nits.iter().zip(dst_rgb.iter_mut()) {
        let c = if same_gamut { *src } else { mat.apply(*src) };
        let luma = (w[0] * c[0] + w[1] * c[1] + w[2] * c[2]).max(0.0) * exp;
        if luma <= 1e-6 {
            *dst = [0.0, 0.0, 0.0];
            continue;
        }
        let target = lut.sample(luma);
        let scale = (target * exp) / luma;
        let scaled = [c[0] * scale, c[1] * scale, c[2] * scale];
        let gamut = gamut_map_rgb(scaled, dst_primaries, method, 0.75);
        *dst = [
            oetf(dst_transfer, gamut[0]),
            oetf(dst_transfer, gamut[1]),
            oetf(dst_transfer, gamut[2]),
        ];
    }
}

/// Precomputed division-free scale LUT (`tone_map_scalar(luma) / luma`).
/// Fits in L1 data cache (4096 * 4 B = 16 KB) for high-throughput 1080p/4K processing.
#[derive(Debug, Clone)]
pub struct ToneMapScaleLut {
    scales: Vec<f32>,
    inv_peak_scaled: f32,
    max_i: usize,
    max_idx: f32,
    exposure: f32,
}

impl ToneMapScaleLut {
    pub fn new(params: &ToneMapParams, size: usize) -> Self {
        let len = size.clamp(256, 8192);
        let src_peak = if params.src_peak_nits.is_finite() {
            params.src_peak_nits.max(params.dst_peak_nits).max(1.0)
        } else {
            PQ_MAX_NITS
        };
        let exp = if params.exposure.is_finite() {
            params.exposure.max(0.0)
        } else {
            1.0
        };
        let mut scales = vec![0.0f32; len];
        let inv = 1.0 / (len - 1) as f32;
        for (i, slot) in scales.iter_mut().enumerate() {
            let luma = if i == 0 {
                (0.5 * inv) * src_peak
            } else {
                (i as f32 * inv) * src_peak
            };
            let mapped = tone_map_scalar(luma, params);
            let s = (mapped * exp) / luma.max(1e-6);
            *slot = if s.is_finite() { s } else { 0.0 };
        }
        Self {
            scales,
            inv_peak_scaled: (len - 1) as f32 / src_peak,
            max_i: len - 1,
            max_idx: (len - 1) as f32,
            exposure: exp,
        }
    }

    #[inline]
    pub fn sample_scale(&self, luma_nits: f32) -> f32 {
        if !luma_nits.is_finite() || luma_nits <= 0.0 {
            return 0.0;
        }
        let u = (luma_nits * self.inv_peak_scaled).clamp(0.0, self.max_idx);
        let idx = (u as usize).min(self.max_i);
        self.scales[idx]
    }
}

/// Zero-allocation fast tone-map pass using a prebuilt [`ToneMapScaleLut`].
/// Eliminates per-pixel floating-point division and enables tight register-resident loops.
pub fn tone_map_rgb_packed_with_lut(
    src_nits: &[f32],
    dst_out: &mut [f32],
    src_primaries: Primaries,
    dst_primaries: Primaries,
    lut: &ToneMapScaleLut,
) {
    let table = lut.scales.as_slice();
    let max_i = lut.max_i;
    let inv_peak_scaled = lut.inv_peak_scaled;
    let w = dst_primaries.luma_weights();
    let exp = lut.exposure;
    let kr = w[0] * exp;
    let kg = w[1] * exp;
    let kb = w[2] * exp;
    let same = src_primaries == dst_primaries;

    if same {
        for (src, dst) in src_nits.chunks_exact(3).zip(dst_out.chunks_exact_mut(3)) {
            let r = src[0];
            let g = src[1];
            let b = src[2];
            let luma = (kr * r + kg * g + kb * b).max(0.0);
            let idx = ((luma * inv_peak_scaled) as usize).min(max_i);
            let scale = table[idx];
            dst[0] = (r * scale).clamp(0.0, 1.0);
            dst[1] = (g * scale).clamp(0.0, 1.0);
            dst[2] = (b * scale).clamp(0.0, 1.0);
        }
    } else {
        let m = gamut_conversion_matrix(src_primaries, dst_primaries).m;
        // Fold luma weights into rows to reduce arithmetic in the pixel loop.
        for (src, dst) in src_nits.chunks_exact(3).zip(dst_out.chunks_exact_mut(3)) {
            let r0 = src[0];
            let g0 = src[1];
            let b0 = src[2];
            let r = m[0][0] * r0 + m[0][1] * g0 + m[0][2] * b0;
            let g = m[1][0] * r0 + m[1][1] * g0 + m[1][2] * b0;
            let b = m[2][0] * r0 + m[2][1] * g0 + m[2][2] * b0;
            let luma = (kr * r + kg * g + kb * b).max(0.0);
            let idx = ((luma * inv_peak_scaled) as usize).min(max_i);
            let scale = table[idx];
            dst[0] = (r * scale).clamp(0.0, 1.0);
            dst[1] = (g * scale).clamp(0.0, 1.0);
            dst[2] = (b * scale).clamp(0.0, 1.0);
        }
    }
}

/// Fast linear-only LUT tone-map pass on packed RGB f32 slices (length = pixels * 3),
/// outputting encoded RGB f32 in `[0, 1]`. Zero allocations inside the pixel loop.
pub fn tone_map_rgb_packed_fast(
    src_nits: &[f32],
    dst_out: &mut [f32],
    src_primaries: Primaries,
    dst_primaries: Primaries,
    params: &ToneMapParams,
) {
    let lut = ToneMapScaleLut::new(params, 4096);
    tone_map_rgb_packed_with_lut(src_nits, dst_out, src_primaries, dst_primaries, &lut);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_tone_mappers_monotonic_and_bounded() {
        for method in ToneMapMethod::ALL {
            let params = ToneMapParams {
                method,
                src_peak_nits: 4000.0,
                dst_peak_nits: 203.0,
                ..Default::default()
            };
            let mut prev = -1.0f32;
            for i in 0..=200 {
                let nits = (i as f32 / 200.0) * 4000.0;
                let y = tone_map_scalar(nits, &params);
                assert!((0.0..=1.0001).contains(&y), "{:?} out of bounds: {}", method, y);
                assert!(
                    y + 1e-4 >= prev,
                    "{:?} non-monotonic at {} nits: {} < {}",
                    method,
                    nits,
                    y,
                    prev
                );
                prev = y;
            }
        }
    }

    #[test]
    fn lut_matches_scalar() {
        let params = ToneMapParams {
            method: ToneMapMethod::Bt2390,
            src_peak_nits: 1000.0,
            dst_peak_nits: 203.0,
            ..Default::default()
        };
        let lut = ToneMapLut::new(&params, 1024);
        for nits in [0.0, 10.0, 100.0, 203.0, 500.0, 950.0, 1000.0] {
            let a = lut.sample(nits);
            let b = tone_map_scalar(nits, &params);
            assert!((a - b).abs() < 5e-3, "nits={} lut={} scalar={}", nits, a, b);
        }
    }
}
