//! Zero-dependency WASM entry points for the interactive HDR Tone-Mapping Lab.

use placebors_core::{
    oetf, tone_map_scalar, ToneMapMethod, ToneMapParams, Transfer, SDR_REFERENCE_NITS,
};

fn method_from_id(id: u32) -> ToneMapMethod {
    match id {
        0 => ToneMapMethod::Clip,
        1 => ToneMapMethod::Reinhard,
        2 => ToneMapMethod::Hable,
        3 => ToneMapMethod::Mobius,
        4 => ToneMapMethod::Bt2390,
        5 => ToneMapMethod::Spline,
        _ => ToneMapMethod::Bt2390,
    }
}

/// Evaluates the normalized EETF curve at `luma_nits` and returns sRGB-encoded `[0, 1]`.
#[no_mangle]
pub extern "C" fn eval_tonemap_curve(
    method_id: u32,
    luma_nits: f32,
    src_peak: f32,
    dst_peak: f32,
    exposure: f32,
) -> f32 {
    let params = ToneMapParams {
        method: method_from_id(method_id),
        src_peak_nits: src_peak.max(100.0),
        dst_peak_nits: dst_peak.max(50.0),
        exposure: exposure.clamp(0.1, 8.0),
        ..Default::default()
    };
    let lin = tone_map_scalar(luma_nits.max(0.0), &params);
    oetf(Transfer::Srgb, lin)
}

/// Evaluates a single linear tone-mapped RGB triplet packed into a 32-bit RGBA pixel.
#[no_mangle]
pub extern "C" fn tonemap_pixel_rgba(
    method_id: u32,
    r_nits: f32,
    g_nits: f32,
    b_nits: f32,
    src_peak: f32,
    dst_peak: f32,
    exposure: f32,
) -> u32 {
    let params = ToneMapParams {
        method: method_from_id(method_id),
        src_peak_nits: src_peak.max(100.0),
        dst_peak_nits: dst_peak.max(50.0),
        exposure: exposure.clamp(0.1, 8.0),
        ..Default::default()
    };
    let luma = (0.2126 * r_nits + 0.7152 * g_nits + 0.0722 * b_nits).max(0.0);
    let (ro, go, bo) = if luma <= 1e-5 {
        (0.0, 0.0, 0.0)
    } else {
        let target = tone_map_scalar(luma, &params);
        let scale = target / luma;
        (
            oetf(Transfer::Srgb, (r_nits * scale).clamp(0.0, 1.0)),
            oetf(Transfer::Srgb, (g_nits * scale).clamp(0.0, 1.0)),
            oetf(Transfer::Srgb, (b_nits * scale).clamp(0.0, 1.0)),
        )
    };
    let r = (ro * 255.0).round().clamp(0.0, 255.0) as u32;
    let g = (go * 255.0).round().clamp(0.0, 255.0) as u32;
    let b = (bo * 255.0).round().clamp(0.0, 255.0) as u32;
    0xFF00_0000 | (b << 16) | (g << 8) | r
}

/// Returns the default SDR reference luminance in nits.
#[no_mangle]
pub extern "C" fn sdr_reference_nits() -> f32 {
    SDR_REFERENCE_NITS
}
