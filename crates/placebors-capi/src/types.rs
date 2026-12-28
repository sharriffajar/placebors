//! C-compatible POD structs and enums matching libplacebo.so.338 ABI concepts.

use std::ffi::{c_char, c_int, c_void};

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct pl_matrix2x2 {
    pub m: [[f32; 2]; 2],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct pl_matrix3x3 {
    pub m: [[f32; 3]; 3],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct pl_transform2x2 {
    pub mat: pl_matrix2x2,
    pub c: [f32; 2],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct pl_transform3x3 {
    pub mat: pl_matrix3x3,
    pub c: [f32; 3],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct pl_rect2d {
    pub x0: c_int,
    pub y0: c_int,
    pub x1: c_int,
    pub y1: c_int,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct pl_rect2df {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct pl_rect3d {
    pub x0: c_int,
    pub y0: c_int,
    pub z0: c_int,
    pub x1: c_int,
    pub y1: c_int,
    pub z1: c_int,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct pl_rect3df {
    pub x0: f32,
    pub y0: f32,
    pub z0: f32,
    pub x1: f32,
    pub y1: f32,
    pub z1: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct pl_cie_xy {
    pub x: f32,
    pub y: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct pl_raw_primaries {
    pub red: pl_cie_xy,
    pub green: pl_cie_xy,
    pub blue: pl_cie_xy,
    pub white: pl_cie_xy,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct pl_hdr_metadata {
    pub prim: pl_raw_primaries,
    pub min_luma: f32,
    pub max_luma: f32,
    pub max_cll: f32,
    pub max_fall: f32,
    pub scene_max: [f32; 3],
    pub scene_avg: f32,
    pub max_pq_y: f32,
    pub avg_pq_y: f32,
    pub ootf_target_luma: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct pl_color_space {
    pub primaries: c_int,
    pub transfer: c_int,
    pub hdr: pl_hdr_metadata,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct pl_bit_encoding {
    pub sample_depth: c_int,
    pub color_depth: c_int,
    pub bit_shift: c_int,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct pl_color_repr {
    pub sys: c_int,
    pub levels: c_int,
    pub alpha: c_int,
    pub bits: pl_bit_encoding,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct pl_tone_map_function {
    pub name: *const c_char,
    pub description: *const c_char,
    pub scaling: c_int,
    pub map: Option<extern "C" fn(*const c_void, *mut f32)>,
    pub map_inverse: Option<extern "C" fn(*const c_void, *mut f32)>,
    pub free: Option<extern "C" fn(*mut c_void)>,
    pub param_desc: *const c_char,
    pub param_min: f32,
    pub param_def: f32,
    pub param_max: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct pl_gamut_map_function {
    pub name: *const c_char,
    pub description: *const c_char,
    pub apply: Option<extern "C" fn(*mut c_void, *const c_void)>,
    pub complete: bool,
    pub reserved: usize,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct pl_sigmoid_params {
    pub center: f32,
    pub slope: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct pl_blend_params {
    pub src_rgb: c_int,
    pub dst_rgb: c_int,
    pub src_alpha: c_int,
    pub dst_alpha: c_int,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct pl_filter_config {
    pub _opaque: [u8; 80],
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct pl_filter_preset {
    pub name: *const c_char,
    pub filter: *const pl_filter_config,
    pub description: *const c_char,
}

// Static descriptor tables only contain immutable C string literals and function pointers.
unsafe impl Sync for pl_tone_map_function {}
unsafe impl Sync for pl_gamut_map_function {}
unsafe impl Sync for pl_filter_preset {}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct pl_tone_map_params {
    pub function: *const pl_tone_map_function,
    pub param: f32,
    pub input_scaling: c_int,
    pub output_scaling: c_int,
    pub lut_size: c_int,
    pub hdr: pl_hdr_metadata,
    pub input_min: f32,
    pub input_max: f32,
    pub input_avg: f32,
    pub output_min: f32,
    pub output_max: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct pl_gamut_map_params {
    pub function: *const pl_gamut_map_function,
    pub input_gamut: pl_raw_primaries,
    pub output_gamut: pl_raw_primaries,
    pub min_luma: f32,
    pub max_luma: f32,
    pub lut_size_i: c_int,
    pub lut_size_c: c_int,
    pub lut_size_h: c_int,
    pub lut_stride: c_int,
    pub constants: pl_gamut_map_constants,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct pl_gamut_map_constants {
    pub perceptual_deadzone: f32,
    pub perceptual_strength: f32,
    pub colorimetric_gamma: f32,
    pub softclip_knee: f32,
    pub softclip_desat: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct pl_var {
    pub name: *const c_char,
    pub type_: c_int,
    pub dim_v: c_int,
    pub dim_m: c_int,
    pub dim_a: c_int,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct pl_var_layout {
    pub offset: usize,
    pub stride: usize,
    pub size: usize,
}

// Color primaries enum values matching libplacebo.
pub const PL_COLOR_PRIM_UNKNOWN: c_int = 0;
pub const PL_COLOR_PRIM_BT_601_525: c_int = 1;
pub const PL_COLOR_PRIM_BT_601_625: c_int = 2;
pub const PL_COLOR_PRIM_BT_709: c_int = 3;
pub const PL_COLOR_PRIM_BT_470M: c_int = 4;
pub const PL_COLOR_PRIM_EBU_3213: c_int = 5;
pub const PL_COLOR_PRIM_BT_2020: c_int = 6;
pub const PL_COLOR_PRIM_APPLE: c_int = 7;
pub const PL_COLOR_PRIM_ADOBE: c_int = 8;
pub const PL_COLOR_PRIM_PRO_PHOTO: c_int = 9;
pub const PL_COLOR_PRIM_CIE_1931: c_int = 10;
pub const PL_COLOR_PRIM_DCI_P3: c_int = 11;
pub const PL_COLOR_PRIM_DISPLAY_P3: c_int = 12;

// Color transfer enum values matching libplacebo.
pub const PL_COLOR_TRC_UNKNOWN: c_int = 0;
pub const PL_COLOR_TRC_BT_1886: c_int = 1;
pub const PL_COLOR_TRC_SRGB: c_int = 2;
pub const PL_COLOR_TRC_LINEAR: c_int = 3;
pub const PL_COLOR_TRC_GAMMA18: c_int = 4;
pub const PL_COLOR_TRC_GAMMA20: c_int = 5;
pub const PL_COLOR_TRC_GAMMA22: c_int = 6;
pub const PL_COLOR_TRC_GAMMA24: c_int = 7;
pub const PL_COLOR_TRC_GAMMA26: c_int = 8;
pub const PL_COLOR_TRC_GAMMA28: c_int = 9;
pub const PL_COLOR_TRC_PRO_PHOTO: c_int = 10;
pub const PL_COLOR_TRC_ST428: c_int = 11;
pub const PL_COLOR_TRC_PQ: c_int = 12;
pub const PL_COLOR_TRC_HLG: c_int = 13;
pub const PL_COLOR_TRC_V_LOG: c_int = 14;
pub const PL_COLOR_TRC_S_LOG1: c_int = 15;
pub const PL_COLOR_TRC_S_LOG2: c_int = 16;

// Color system enum values matching libplacebo.
pub const PL_COLOR_SYSTEM_UNKNOWN: c_int = 0;
pub const PL_COLOR_SYSTEM_BT_601: c_int = 1;
pub const PL_COLOR_SYSTEM_BT_709: c_int = 2;
pub const PL_COLOR_SYSTEM_SMPTE_240M: c_int = 3;
pub const PL_COLOR_SYSTEM_BT_2020_NC: c_int = 4;
pub const PL_COLOR_SYSTEM_BT_2020_C: c_int = 5;
pub const PL_COLOR_SYSTEM_BT_2100_PQ: c_int = 6;
pub const PL_COLOR_SYSTEM_BT_2100_HLG: c_int = 7;
pub const PL_COLOR_SYSTEM_DOLBYVISION: c_int = 8;
pub const PL_COLOR_SYSTEM_YCGCO: c_int = 9;
pub const PL_COLOR_SYSTEM_RGB: c_int = 10;
pub const PL_COLOR_SYSTEM_XYZ: c_int = 11;

// Color levels enum values.
pub const PL_COLOR_LEVELS_UNKNOWN: c_int = 0;
pub const PL_COLOR_LEVELS_LIMITED: c_int = 1;
pub const PL_COLOR_LEVELS_FULL: c_int = 2;

// pl_var_type enum values.
pub const PL_VAR_INVALID: c_int = 0;
pub const PL_VAR_SINT: c_int = 1;
pub const PL_VAR_UINT: c_int = 2;
pub const PL_VAR_FLOAT: c_int = 3;

// Opaque handle types backed by real Rust structs.
pub struct PlLog {
    pub level: c_int,
}

pub struct PlCache {
    pub entries: std::collections::HashMap<u64, Vec<u8>>,
    pub max_total_size: usize,
}

pub struct PlOptions {
    pub kv: std::collections::BTreeMap<String, String>,
    pub hooks: Vec<usize>,
}

pub struct PlQueue {
    pub frames: std::collections::VecDeque<Vec<u8>>,
    pub pts: std::collections::VecDeque<f64>,
}

pub struct PlIccObject {
    pub signature: u64,
    pub size: usize,
}
