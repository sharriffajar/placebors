//! Colorimetry, chromaticity matrices, chromatic adaptation, and gamut mapping.

use crate::math::{Mat3, Mat3d};

/// CIE 1931 xy chromaticity coordinate.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[repr(C)]
pub struct CieXy {
    pub x: f32,
    pub y: f32,
}

impl CieXy {
    #[inline]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    /// Converts xy chromaticity (assuming Y = 1.0) to XYZ tristimulus.
    #[inline]
    pub fn to_xyz(self) -> [f64; 3] {
        let x = self.x as f64;
        let y = self.y as f64;
        if y.abs() < 1e-12 {
            [0.0, 0.0, 0.0]
        } else {
            [x / y, 1.0, (1.0 - x - y) / y]
        }
    }
}

/// Raw RGB + white point chromaticities.
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct RawPrimaries {
    pub red: CieXy,
    pub green: CieXy,
    pub blue: CieXy,
    pub white: CieXy,
}

/// Standard color primaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Primaries {
    #[default]
    Bt709,
    Bt2020,
    DciP3,
    DisplayP3,
    Bt601_525,
    Bt601_625,
}

/// D65 white point.
pub const WHITE_D65: CieXy = CieXy::new(0.3127, 0.3290);
/// DCI theatrical white point (~6300K).
pub const WHITE_DCI: CieXy = CieXy::new(0.3140, 0.3510);

impl Primaries {
    pub const fn raw(self) -> RawPrimaries {
        match self {
            Self::Bt709 => RawPrimaries {
                red: CieXy::new(0.640, 0.330),
                green: CieXy::new(0.300, 0.600),
                blue: CieXy::new(0.150, 0.060),
                white: WHITE_D65,
            },
            Self::Bt2020 => RawPrimaries {
                red: CieXy::new(0.708, 0.292),
                green: CieXy::new(0.170, 0.797),
                blue: CieXy::new(0.131, 0.046),
                white: WHITE_D65,
            },
            Self::DciP3 => RawPrimaries {
                red: CieXy::new(0.680, 0.320),
                green: CieXy::new(0.265, 0.690),
                blue: CieXy::new(0.150, 0.060),
                white: WHITE_DCI,
            },
            Self::DisplayP3 => RawPrimaries {
                red: CieXy::new(0.680, 0.320),
                green: CieXy::new(0.265, 0.690),
                blue: CieXy::new(0.150, 0.060),
                white: WHITE_D65,
            },
            Self::Bt601_525 => RawPrimaries {
                red: CieXy::new(0.630, 0.340),
                green: CieXy::new(0.310, 0.595),
                blue: CieXy::new(0.155, 0.070),
                white: WHITE_D65,
            },
            Self::Bt601_625 => RawPrimaries {
                red: CieXy::new(0.640, 0.330),
                green: CieXy::new(0.290, 0.600),
                blue: CieXy::new(0.150, 0.060),
                white: WHITE_D65,
            },
        }
    }

    pub const fn is_wide_gamut(self) -> bool {
        matches!(self, Self::Bt2020 | Self::DciP3 | Self::DisplayP3)
    }

    /// Standard luma coefficients (Kr, Kg, Kb) for this primary set.
    pub const fn luma_weights(self) -> [f32; 3] {
        match self {
            Self::Bt709 => [0.2126, 0.7152, 0.0722],
            Self::Bt2020 => [0.2627, 0.6780, 0.0593],
            Self::DciP3 | Self::DisplayP3 => [0.2289746, 0.6917385, 0.0792869],
            Self::Bt601_525 | Self::Bt601_625 => [0.299, 0.587, 0.114],
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Bt709 => "bt709",
            Self::Bt2020 => "bt2020",
            Self::DciP3 => "dci_p3",
            Self::DisplayP3 => "display_p3",
            Self::Bt601_525 => "bt601_525",
            Self::Bt601_625 => "bt601_625",
        }
    }
}

/// Computes the 3x3 linear RGB -> CIE XYZ matrix from raw primaries.
pub fn rgb_to_xyz_raw(prim: RawPrimaries) -> Mat3 {
    let r = prim.red.to_xyz();
    let g = prim.green.to_xyz();
    let b = prim.blue.to_xyz();
    let w = prim.white.to_xyz();
    let m = Mat3d {
        m: [[r[0], g[0], b[0]], [r[1], g[1], b[1]], [r[2], g[2], b[2]]],
    };
    let Some(inv) = m.invert() else {
        return Mat3::IDENTITY;
    };
    let s = inv.apply(w);
    Mat3d {
        m: [
            [r[0] * s[0], g[0] * s[1], b[0] * s[2]],
            [r[1] * s[0], g[1] * s[1], b[1] * s[2]],
            [r[2] * s[0], g[2] * s[1], b[2] * s[2]],
        ],
    }
    .to_f32()
}

/// Computes the 3x3 CIE XYZ -> linear RGB matrix from raw primaries.
pub fn xyz_to_rgb_raw(prim: RawPrimaries) -> Mat3 {
    rgb_to_xyz_raw(prim).invert().unwrap_or(Mat3::IDENTITY)
}

/// Computes the 3x3 linear RGB -> CIE XYZ matrix for standard primaries.
pub fn rgb_to_xyz(prim: Primaries) -> Mat3 {
    rgb_to_xyz_raw(prim.raw())
}

/// Computes the 3x3 CIE XYZ -> linear RGB matrix for standard primaries.
pub fn xyz_to_rgb(prim: Primaries) -> Mat3 {
    xyz_to_rgb_raw(prim.raw())
}

/// Bradford chromatic adaptation matrix from `src_white` to `dst_white` in XYZ space.
pub fn adaptation_matrix(src_white: CieXy, dst_white: CieXy) -> Mat3 {
    if (src_white.x - dst_white.x).abs() < 1e-6 && (src_white.y - dst_white.y).abs() < 1e-6 {
        return Mat3::IDENTITY;
    }
    let bradford = Mat3d {
        m: [
            [0.8951, 0.2664, -0.1614],
            [-0.7502, 1.7135, 0.0367],
            [0.0389, -0.0685, 1.0296],
        ],
    };
    let Some(bradford_inv) = bradford.invert() else {
        return Mat3::IDENTITY;
    };
    let src_lms = bradford.apply(src_white.to_xyz());
    let dst_lms = bradford.apply(dst_white.to_xyz());
    let scale = Mat3d {
        m: [
            [
                if src_lms[0].abs() > 1e-9 {
                    dst_lms[0] / src_lms[0]
                } else {
                    1.0
                },
                0.0,
                0.0,
            ],
            [
                0.0,
                if src_lms[1].abs() > 1e-9 {
                    dst_lms[1] / src_lms[1]
                } else {
                    1.0
                },
                0.0,
            ],
            [
                0.0,
                0.0,
                if src_lms[2].abs() > 1e-9 {
                    dst_lms[2] / src_lms[2]
                } else {
                    1.0
                },
            ],
        ],
    };
    bradford_inv.mul(scale).mul(bradford).to_f32()
}

/// Computes the 3x3 conversion matrix from `src` linear RGB to `dst` linear RGB,
/// applying Bradford chromatic adaptation if white points differ.
pub fn gamut_conversion_matrix_raw(src: RawPrimaries, dst: RawPrimaries) -> Mat3 {
    let s2x = rgb_to_xyz_raw(src);
    let adapt = adaptation_matrix(src.white, dst.white);
    let x2d = xyz_to_rgb_raw(dst);
    x2d.mul(adapt).mul(s2x)
}

/// Computes the 3x3 conversion matrix between standard color primaries.
pub fn gamut_conversion_matrix(src: Primaries, dst: Primaries) -> Mat3 {
    if src == dst {
        return Mat3::IDENTITY;
    }
    gamut_conversion_matrix_raw(src.raw(), dst.raw())
}

/// Approximates CIE 1931 xy white point from correlated color temperature (Kelvin).
/// Valid roughly from 1667 K to 25000 K (Kang et al. / McCamy).
pub fn white_from_temp(kelvin: f32) -> CieXy {
    let t = kelvin.clamp(1667.0, 25000.0) as f64;
    let x = if t <= 4000.0 {
        -0.2661239e9 / (t * t * t) - 0.2343589e6 / (t * t) + 0.8776956e3 / t + 0.179910
    } else {
        -3.0258469e9 / (t * t * t) + 2.1070379e6 / (t * t) + 0.2226347e3 / t + 0.240390
    };
    let y = if t <= 2222.0 {
        -1.1063814 * x * x * x - 1.34811020 * x * x + 2.18555832 * x - 0.20219683
    } else if t <= 4000.0 {
        -0.9549476 * x * x * x - 1.37418593 * x * x + 2.09137015 * x - 0.16748867
    } else {
        // CIE Daylight locus (matches D65 = 0.3127, 0.3290 at 6504 K).
        -3.000 * x * x + 2.870 * x - 0.275
    };
    CieXy::new(x as f32, y as f32)
}

/// Computes linear luminance Y for an RGB triplet under `primaries`.
#[inline]
pub fn luminance(rgb: [f32; 3], primaries: Primaries) -> f32 {
    let w = primaries.luma_weights();
    w[0] * rgb[0] + w[1] * rgb[1] + w[2] * rgb[2]
}

/// Gamut mapping methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum GamutMapMethod {
    Clip,
    #[default]
    Perceptual,
    Relative,
    Saturation,
    Softclip,
    Desaturate,
}

impl GamutMapMethod {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Clip => "clip",
            Self::Perceptual => "perceptual",
            Self::Relative => "relative",
            Self::Saturation => "saturation",
            Self::Softclip => "softclip",
            Self::Desaturate => "desaturate",
        }
    }
}

/// Maps an out-of-gamut linear RGB value into `[0, 1]` using the chosen method.
#[inline]
pub fn gamut_map_rgb(
    rgb: [f32; 3],
    primaries: Primaries,
    method: GamutMapMethod,
    threshold: f32,
) -> [f32; 3] {
    let sanitize = |c: f32| -> f32 {
        if c.is_finite() {
            c.clamp(-1e6, 1e6)
        } else if c.is_infinite() && c.is_sign_positive() {
            1.0
        } else {
            0.0
        }
    };
    let rgb = [sanitize(rgb[0]), sanitize(rgb[1]), sanitize(rgb[2])];
    match method {
        GamutMapMethod::Clip | GamutMapMethod::Relative => {
            [rgb[0].clamp(0.0, 1.0), rgb[1].clamp(0.0, 1.0), rgb[2].clamp(0.0, 1.0)]
        }
        GamutMapMethod::Softclip => {
            let t = threshold.clamp(0.0, 0.99);
            let soft = |c: f32| -> f32 {
                if c <= 0.0 {
                    0.0
                } else if c <= t {
                    c
                } else {
                    let over = (c - t) / (1.0 - t);
                    t + (1.0 - t) * (over / (1.0 + over))
                }
            };
            [soft(rgb[0]), soft(rgb[1]), soft(rgb[2])]
        }
        GamutMapMethod::Desaturate => {
            let luma = luminance(rgb, primaries).clamp(0.0, 1.0);
            let max_c = rgb[0].max(rgb[1]).max(rgb[2]);
            let min_c = rgb[0].min(rgb[1]).min(rgb[2]);
            if min_c >= 0.0 && max_c <= 1.0 {
                return rgb;
            }
            let mut factor = 1.0f32;
            if max_c > 1.0 && (max_c - luma) > 1e-6 {
                factor = factor.min((1.0 - luma) / (max_c - luma));
            }
            if min_c < 0.0 && (luma - min_c) > 1e-6 {
                factor = factor.min(luma / (luma - min_c));
            }
            factor = factor.clamp(0.0, 1.0);
            [
                (luma + (rgb[0] - luma) * factor).clamp(0.0, 1.0),
                (luma + (rgb[1] - luma) * factor).clamp(0.0, 1.0),
                (luma + (rgb[2] - luma) * factor).clamp(0.0, 1.0),
            ]
        }
        GamutMapMethod::Perceptual | GamutMapMethod::Saturation => {
            // Smooth perceptual roll-off for channels exceeding [0, 1] while preserving hue.
            let luma = luminance(rgb, primaries).clamp(0.0, 1.0);
            let max_c = rgb[0].max(rgb[1]).max(rgb[2]);
            let min_c = rgb[0].min(rgb[1]).min(rgb[2]);
            if min_c >= 0.0 && max_c <= 1.0 {
                return rgb;
            }
            let strength = if matches!(method, GamutMapMethod::Saturation) {
                0.35
            } else {
                0.65
            };
            let mut excess = 0.0f32;
            if max_c > 1.0 {
                excess = excess.max(max_c - 1.0);
            }
            if min_c < 0.0 {
                excess = excess.max(-min_c);
            }
            let compress = 1.0 / (1.0 + strength * excess);
            let mut out = [
                luma + (rgb[0] - luma) * compress,
                luma + (rgb[1] - luma) * compress,
                luma + (rgb[2] - luma) * compress,
            ];
            // Final exact desaturation guarantee into [0, 1].
            let omax = out[0].max(out[1]).max(out[2]);
            let omin = out[0].min(out[1]).min(out[2]);
            let mut f = 1.0f32;
            if omax > 1.0 && (omax - luma) > 1e-6 {
                f = f.min((1.0 - luma) / (omax - luma));
            }
            if omin < 0.0 && (luma - omin) > 1e-6 {
                f = f.min(luma / (luma - omin));
            }
            f = f.clamp(0.0, 1.0);
            out[0] = (luma + (out[0] - luma) * f).clamp(0.0, 1.0);
            out[1] = (luma + (out[1] - luma) * f).clamp(0.0, 1.0);
            out[2] = (luma + (out[2] - luma) * f).clamp(0.0, 1.0);
            for c in &mut out {
                if !c.is_finite() {
                    *c = 0.0;
                }
            }
            out
        }
    }
}

/// Computes YCbCr -> RGB matrix (unscaled) for given luma weights.
pub fn ycbcr_to_rgb_matrix(primaries: Primaries) -> Mat3 {
    let [kr, kg, kb] = primaries.luma_weights();
    let cb_r = 0.0;
    let cb_g = -2.0 * kb * (1.0 - kb) / kg;
    let cb_b = 2.0 * (1.0 - kb);
    let cr_r = 2.0 * (1.0 - kr);
    let cr_g = -2.0 * kr * (1.0 - kr) / kg;
    let cr_b = 0.0;
    Mat3::from_rows([1.0, cb_r, cr_r], [1.0, cb_g, cr_g], [1.0, cb_b, cr_b])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_round_trip_bt2020_bt709() {
        let m2020_to_709 = gamut_conversion_matrix(Primaries::Bt2020, Primaries::Bt709);
        let m709_to_2020 = gamut_conversion_matrix(Primaries::Bt709, Primaries::Bt2020);
        let prod = m2020_to_709.mul(m709_to_2020);
        for (i, row) in prod.m.iter().enumerate() {
            for (j, &cell) in row.iter().enumerate() {
                let target = if i == j { 1.0 } else { 0.0 };
                assert!((cell - target).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn white_point_d65_preserved() {
        let m = gamut_conversion_matrix(Primaries::Bt2020, Primaries::Bt709);
        let out = m.apply([1.0, 1.0, 1.0]);
        for c in out {
            assert!((c - 1.0).abs() < 1e-3, "got {:?}", out);
        }
    }

    #[test]
    fn gamut_map_clamps_wide_gamut_red() {
        let m = gamut_conversion_matrix(Primaries::Bt2020, Primaries::Bt709);
        let out_709 = m.apply([1.0, 0.0, 0.0]);
        assert!(out_709[0] > 1.0);
        for method in [
            GamutMapMethod::Clip,
            GamutMapMethod::Perceptual,
            GamutMapMethod::Relative,
            GamutMapMethod::Saturation,
            GamutMapMethod::Softclip,
            GamutMapMethod::Desaturate,
        ] {
            let mapped = gamut_map_rgb(out_709, Primaries::Bt709, method, 0.75);
            for c in mapped {
                assert!((0.0..=1.0).contains(&c), "{:?}: {:?}", method, mapped);
            }
        }
    }

    #[test]
    fn white_from_temp_d65() {
        let w = white_from_temp(6504.0);
        assert!((w.x - 0.3127).abs() < 0.005);
        assert!((w.y - 0.3290).abs() < 0.005);
    }
}
