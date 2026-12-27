//! Transfer functions (EOTF / OETF) for HDR and SDR video standards.

/// Supported electro-optical and opto-electrical transfer functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Transfer {
    #[default]
    Bt709,
    Srgb,
    Pq,
    Hlg,
    Linear,
    Gamma22,
    Gamma24,
    Gamma28,
}

/// Reference SDR diffuse white luminance in cd/m^2 (nits), per ITU-R BT.2408.
pub const SDR_REFERENCE_NITS: f32 = 203.0;

/// Legacy SDR display nominal peak luminance in nits.
pub const SDR_LEGACY_NITS: f32 = 100.0;

/// ST 2084 (PQ) absolute peak luminance in nits.
pub const PQ_MAX_NITS: f32 = 10_000.0;

/// ARIB STD-B67 (HLG) nominal peak luminance in nits.
pub const HLG_NOMINAL_NITS: f32 = 1_000.0;

// SMPTE ST 2084 (PQ) constants.
const PQ_M1: f64 = 2610.0 / 16384.0;
const PQ_M2: f64 = (2523.0 / 4096.0) * 128.0;
const PQ_C1: f64 = 3424.0 / 4096.0;
const PQ_C2: f64 = (2413.0 / 4096.0) * 32.0;
const PQ_C3: f64 = (2392.0 / 4096.0) * 32.0;

// ARIB STD-B67 (HLG) constants.
const HLG_A: f64 = 0.17883277;
const HLG_B: f64 = 0.28466892; // 1 - 4 * a
const HLG_C: f64 = 0.55991073; // 0.5 - a * ln(4 * a)

impl Transfer {
    /// Returns true if this transfer function represents HDR luminance.
    #[inline]
    pub const fn is_hdr(self) -> bool {
        matches!(self, Self::Pq | Self::Hlg)
    }

    /// Returns the nominal peak luminance in nits for this transfer function.
    #[inline]
    pub const fn nominal_peak_nits(self) -> f32 {
        match self {
            Self::Pq => PQ_MAX_NITS,
            Self::Hlg => HLG_NOMINAL_NITS,
            _ => SDR_REFERENCE_NITS,
        }
    }

    /// Returns a human-readable name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Bt709 => "bt709",
            Self::Srgb => "srgb",
            Self::Pq => "pq",
            Self::Hlg => "hlg",
            Self::Linear => "linear",
            Self::Gamma22 => "gamma22",
            Self::Gamma24 => "gamma24",
            Self::Gamma28 => "gamma28",
        }
    }
}

/// Evaluates the normalized EOTF (encoded signal -> linear light in `[0, 1]`).
/// For PQ, `1.0` corresponds to 10,000 nits. For HLG, this returns scene-linear `[0, 1]`.
#[inline]
pub fn eotf(transfer: Transfer, v: f32) -> f32 {
    if !v.is_finite() {
        return if v.is_sign_positive() && v.is_infinite() {
            1.0
        } else {
            0.0
        };
    }
    if v <= 0.0 {
        return 0.0;
    }
    let vf = v as f64;
    let out = match transfer {
        Transfer::Linear => vf,
        Transfer::Bt709 => {
            if vf < 0.081_242_86 {
                vf / 4.5
            } else {
                ((vf + 0.099_296_83) / 1.099_296_83).powf(1.0 / 0.45)
            }
        }
        Transfer::Srgb => {
            if vf <= 0.04045 {
                vf / 12.92
            } else {
                ((vf + 0.055) / 1.055).powf(2.4)
            }
        }
        Transfer::Gamma22 => vf.powf(2.2),
        Transfer::Gamma24 => vf.powf(2.4),
        Transfer::Gamma28 => vf.powf(2.8),
        Transfer::Pq => {
            let p = vf.clamp(0.0, 1.0).powf(1.0 / PQ_M2);
            let num = (p - PQ_C1).max(0.0);
            let den = PQ_C2 - PQ_C3 * p;
            if den <= 0.0 {
                1.0
            } else {
                (num / den).powf(1.0 / PQ_M1)
            }
        }
        Transfer::Hlg => {
            let e = vf.clamp(0.0, 1.0);
            if e <= 0.5 {
                (e * e) / 3.0
            } else {
                (((e - HLG_C) / HLG_A).exp() + HLG_B) / 12.0
            }
        }
    };
    out as f32
}

/// Evaluates the normalized OETF (linear light -> encoded signal in `[0, 1]`).
#[inline]
pub fn oetf(transfer: Transfer, linear: f32) -> f32 {
    if !linear.is_finite() {
        return if linear.is_sign_positive() && linear.is_infinite() {
            1.0
        } else {
            0.0
        };
    }
    if linear <= 0.0 {
        return 0.0;
    }
    let lf = linear as f64;
    let out = match transfer {
        Transfer::Linear => lf,
        Transfer::Bt709 => {
            if lf < 0.018_053_97 {
                4.5 * lf
            } else {
                1.099_296_83 * lf.powf(0.45) - 0.099_296_83
            }
        }
        Transfer::Srgb => {
            if lf <= 0.0031308 {
                12.92 * lf
            } else {
                1.055 * lf.powf(1.0 / 2.4) - 0.055
            }
        }
        Transfer::Gamma22 => lf.powf(1.0 / 2.2),
        Transfer::Gamma24 => lf.powf(1.0 / 2.4),
        Transfer::Gamma28 => lf.powf(1.0 / 2.8),
        Transfer::Pq => {
            let y = lf.clamp(0.0, 1.0).powf(PQ_M1);
            let num = PQ_C1 + PQ_C2 * y;
            let den = 1.0 + PQ_C3 * y;
            (num / den).powf(PQ_M2)
        }
        Transfer::Hlg => {
            let e = lf.clamp(0.0, 1.0);
            if e <= 1.0 / 12.0 {
                (3.0 * e).sqrt()
            } else {
                HLG_A * (12.0 * e - HLG_B).ln() + HLG_C
            }
        }
    };
    out as f32
}

/// Decodes a signal value directly into absolute linear luminance in nits.
#[inline]
pub fn eotf_nits(transfer: Transfer, v: f32, peak_nits: f32) -> f32 {
    if !v.is_finite() || v <= 0.0 {
        return if v.is_infinite() && v.is_sign_positive() {
            transfer.nominal_peak_nits()
        } else {
            0.0
        };
    }
    let lin = eotf(transfer, v);
    match transfer {
        Transfer::Pq => lin * PQ_MAX_NITS,
        Transfer::Hlg => {
            // Simplified HLG display mapping scaled to nominal peak.
            let peak = if peak_nits > 0.0 {
                peak_nits
            } else {
                HLG_NOMINAL_NITS
            };
            lin * peak
        }
        _ => {
            let peak = if peak_nits > 0.0 {
                peak_nits
            } else {
                SDR_REFERENCE_NITS
            };
            lin * peak
        }
    }
}

/// Encodes absolute linear luminance in nits into the target transfer signal.
#[inline]
pub fn oetf_nits(transfer: Transfer, nits: f32, peak_nits: f32) -> f32 {
    if !nits.is_finite() || nits <= 0.0 {
        return if nits.is_infinite() && nits.is_sign_positive() {
            1.0
        } else {
            0.0
        };
    }
    let scale = match transfer {
        Transfer::Pq => PQ_MAX_NITS,
        Transfer::Hlg => {
            if peak_nits > 0.0 {
                peak_nits
            } else {
                HLG_NOMINAL_NITS
            }
        }
        _ => {
            if peak_nits > 0.0 {
                peak_nits
            } else {
                SDR_REFERENCE_NITS
            }
        }
    };
    oetf(transfer, (nits / scale).clamp(0.0, 1.0))
}

/// Decodes an RGB triplet using the given transfer function.
#[inline]
pub fn eotf_rgb(transfer: Transfer, rgb: [f32; 3]) -> [f32; 3] {
    [
        eotf(transfer, rgb[0]),
        eotf(transfer, rgb[1]),
        eotf(transfer, rgb[2]),
    ]
}

/// Encodes an RGB triplet using the given transfer function.
#[inline]
pub fn oetf_rgb(transfer: Transfer, rgb: [f32; 3]) -> [f32; 3] {
    [
        oetf(transfer, rgb[0]),
        oetf(transfer, rgb[1]),
        oetf(transfer, rgb[2]),
    ]
}

/// Applies the inverse/forward transfer function over a contiguous f32 slice.
pub fn apply_eotf_slice(transfer: Transfer, data: &mut [f32]) {
    for x in data.iter_mut() {
        *x = eotf(transfer, *x);
    }
}

/// Applies the OETF over a contiguous f32 slice.
pub fn apply_oetf_slice(transfer: Transfer, data: &mut [f32]) {
    for x in data.iter_mut() {
        *x = oetf(transfer, *x);
    }
}

/// Computes the maximum absolute round-trip error `|oetf(eotf(x)) - x|` across `samples` points.
pub fn round_trip_max_error(transfer: Transfer, samples: usize) -> f32 {
    let n = samples.max(2);
    let mut max_err = 0.0f32;
    for i in 0..=n {
        let x = i as f32 / n as f32;
        let rt = oetf(transfer, eotf(transfer, x));
        let err = (rt - x).abs();
        if err > max_err {
            max_err = err;
        }
    }
    max_err
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_all_transfers() {
        let all = [
            Transfer::Bt709,
            Transfer::Srgb,
            Transfer::Pq,
            Transfer::Hlg,
            Transfer::Linear,
            Transfer::Gamma22,
            Transfer::Gamma24,
            Transfer::Gamma28,
        ];
        for t in all {
            let err = round_trip_max_error(t, 4096);
            assert!(err < 1e-4, "transfer {:?} round-trip err too high: {}", t, err);
        }
    }

    #[test]
    fn pq_known_points() {
        assert!((eotf_nits(Transfer::Pq, 0.0, PQ_MAX_NITS)).abs() < 1e-4);
        assert!((eotf_nits(Transfer::Pq, 1.0, PQ_MAX_NITS) - 10_000.0).abs() < 1.0);
        // 100 nits is ~0.5081 in PQ.
        let pq100 = oetf_nits(Transfer::Pq, 100.0, PQ_MAX_NITS);
        assert!((pq100 - 0.5080784).abs() < 1e-3, "pq100={}", pq100);
    }
}
