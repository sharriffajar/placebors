#![forbid(unsafe_code)]
//! Pure-Rust HDR tone-mapping, gamut mapping, EOTF/OETF, dithering, and debanding engine.

pub mod colorimetry;
pub mod deband;
pub mod gpu;
pub mod math;
pub mod tonemap;
pub mod transfer;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MAP_ID: &str = "flt-placebo";

pub use colorimetry::{
    adaptation_matrix, gamut_conversion_matrix, gamut_conversion_matrix_raw, gamut_map_rgb,
    luminance, rgb_to_xyz, rgb_to_xyz_raw, white_from_temp, xyz_to_rgb, xyz_to_rgb_raw,
    ycbcr_to_rgb_matrix, CieXy, GamutMapMethod, Primaries, RawPrimaries, WHITE_D65, WHITE_DCI,
};
pub use deband::{
    deband_frame_rgb, dither_frame_f32_to_u8, dither_frame_f32_to_u8_with_tables,
    generate_bayer_matrix, generate_blue_noise, DebandParams, DitherMethod, DitherTables,
};
pub use gpu::{
    BindingDescriptor, BindingKind, ComputeDispatch, CpuBackend, ShaderBackend, ShaderStage,
    ToneMapUniforms, TONEMAP_BINDINGS,
};
pub use math::{Mat2, Mat3, Mat3d};
pub use tonemap::{
    generate_lut, tone_map_frame_nits, tone_map_rgb, tone_map_rgb_packed_fast,
    tone_map_rgb_packed_with_lut, tone_map_scalar, ToneMapLut, ToneMapMethod, ToneMapParams,
    ToneMapScaleLut,
};
pub use transfer::{
    apply_eotf_slice, apply_oetf_slice, eotf, eotf_nits, eotf_rgb, oetf, oetf_nits, oetf_rgb,
    round_trip_max_error, Transfer, HLG_NOMINAL_NITS, PQ_MAX_NITS, SDR_LEGACY_NITS,
    SDR_REFERENCE_NITS,
};
