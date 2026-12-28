//! C ABI compatibility layer for `libplacebo.so.338` backed by `placebors-core`.
#![allow(non_camel_case_types, clippy::missing_safety_doc)]

mod stubs;
pub mod types;

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};

use placebors_core::{
    adaptation_matrix, gamut_conversion_matrix_raw, generate_bayer_matrix, generate_blue_noise,
    rgb_to_xyz_raw, tone_map_scalar, white_from_temp, xyz_to_rgb_raw, CieXy, GamutMapMethod,
    Mat2, Mat3, Primaries, RawPrimaries, ToneMapMethod, ToneMapParams, Transfer,
};

use types::*;

// --- Version ---

static VERSION_STR: &[u8] = b"v7.338.0-placebors\0";

#[no_mangle]
pub extern "C" fn pl_version() -> *const c_char {
    VERSION_STR.as_ptr().cast()
}

#[no_mangle]
pub extern "C" fn pl_fix_ver() -> c_int {
    338
}

// --- Internal conversion helpers ---

fn prim_from_c(p: c_int) -> Primaries {
    match p {
        PL_COLOR_PRIM_BT_601_525 => Primaries::Bt601_525,
        PL_COLOR_PRIM_BT_601_625 => Primaries::Bt601_625,
        PL_COLOR_PRIM_BT_2020 => Primaries::Bt2020,
        PL_COLOR_PRIM_DCI_P3 => Primaries::DciP3,
        PL_COLOR_PRIM_DISPLAY_P3 => Primaries::DisplayP3,
        _ => Primaries::Bt709,
    }
}

fn raw_to_core(p: pl_raw_primaries) -> RawPrimaries {
    RawPrimaries {
        red: CieXy::new(p.red.x, p.red.y),
        green: CieXy::new(p.green.x, p.green.y),
        blue: CieXy::new(p.blue.x, p.blue.y),
        white: CieXy::new(p.white.x, p.white.y),
    }
}

fn transfer_from_c(t: c_int) -> Transfer {
    match t {
        PL_COLOR_TRC_SRGB => Transfer::Srgb,
        PL_COLOR_TRC_LINEAR => Transfer::Linear,
        PL_COLOR_TRC_GAMMA22 => Transfer::Gamma22,
        PL_COLOR_TRC_GAMMA24 => Transfer::Gamma24,
        PL_COLOR_TRC_GAMMA28 => Transfer::Gamma28,
        PL_COLOR_TRC_PQ => Transfer::Pq,
        PL_COLOR_TRC_HLG => Transfer::Hlg,
        _ => Transfer::Bt709,
    }
}

fn mat3_from_c(m: pl_matrix3x3) -> Mat3 {
    Mat3 { m: m.m }
}

fn mat3_to_c(m: Mat3) -> pl_matrix3x3 {
    pl_matrix3x3 { m: m.m }
}

fn mat2_from_c(m: pl_matrix2x2) -> Mat2 {
    Mat2 { m: m.m }
}

fn mat2_to_c(m: Mat2) -> pl_matrix2x2 {
    pl_matrix2x2 { m: m.m }
}

// --- Logging ---

#[no_mangle]
pub unsafe extern "C" fn pl_log_create_338(_api_ver: c_int, _params: *const c_void) -> *mut PlLog {
    catch_unwind(|| Box::into_raw(Box::new(PlLog { level: 3 }))).unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn pl_log_destroy(log: *mut *mut PlLog) {
    if log.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let ptr = *log;
        if !ptr.is_null() {
            drop(Box::from_raw(ptr));
            *log = std::ptr::null_mut();
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn pl_log_level_update(log: *mut PlLog, level: c_int) {
    if let Some(l) = log.as_mut() {
        l.level = level;
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_log_update(log: *mut PlLog, _params: *const c_void) {
    let _ = log;
}

#[no_mangle]
pub extern "C" fn pl_log_simple(_ctx: *mut c_void, _level: c_int, _msg: *const c_char) {}

#[no_mangle]
pub extern "C" fn pl_log_color(_ctx: *mut c_void, _level: c_int, _msg: *const c_char) {}

// --- Bit encoding & Chroma location ---

#[no_mangle]
pub unsafe extern "C" fn pl_bit_encoding_equal(
    a: *const pl_bit_encoding,
    b: *const pl_bit_encoding,
) -> bool {
    match (a.as_ref(), b.as_ref()) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_chroma_location_offset(loc: c_int, x: *mut f32, y: *mut f32) {
    let (ox, oy) = match loc {
        1 => (-0.5, 0.0),   // LEFT
        2 => (0.0, 0.0),    // CENTER
        3 => (-0.5, -0.5),  // TOP_LEFT
        4 => (0.0, -0.5),   // TOP_CENTER
        5 => (-0.5, 0.5),   // BOTTOM_LEFT
        6 => (0.0, 0.5),    // BOTTOM_CENTER
        _ => (0.0, 0.0),
    };
    if let Some(px) = x.as_mut() {
        *px = ox;
    }
    if let Some(py) = y.as_mut() {
        *py = oy;
    }
}

// --- Color space & representation ---

#[no_mangle]
pub unsafe extern "C" fn pl_color_levels_guess(repr: *const pl_color_repr) -> c_int {
    let Some(r) = repr.as_ref() else {
        return PL_COLOR_LEVELS_LIMITED;
    };
    if r.levels != PL_COLOR_LEVELS_UNKNOWN {
        return r.levels;
    }
    if r.sys == PL_COLOR_SYSTEM_RGB || r.sys == PL_COLOR_SYSTEM_XYZ {
        PL_COLOR_LEVELS_FULL
    } else {
        PL_COLOR_LEVELS_LIMITED
    }
}

#[no_mangle]
pub extern "C" fn pl_color_primaries_guess(width: c_int, height: c_int) -> c_int {
    if width >= 3840 || height >= 2160 {
        PL_COLOR_PRIM_BT_2020
    } else if width >= 1280 || height > 576 {
        PL_COLOR_PRIM_BT_709
    } else if height == 576 {
        PL_COLOR_PRIM_BT_601_625
    } else {
        PL_COLOR_PRIM_BT_601_525
    }
}

#[no_mangle]
pub extern "C" fn pl_color_primaries_is_wide_gamut(prim: c_int) -> bool {
    prim_from_c(prim).is_wide_gamut()
}

#[no_mangle]
pub extern "C" fn pl_color_system_guess_ycbcr(width: c_int, height: c_int) -> c_int {
    if width >= 3840 || height >= 2160 {
        PL_COLOR_SYSTEM_BT_2020_NC
    } else if width >= 1280 || height > 576 {
        PL_COLOR_SYSTEM_BT_709
    } else {
        PL_COLOR_SYSTEM_BT_601
    }
}

#[no_mangle]
pub extern "C" fn pl_color_system_is_linear(sys: c_int) -> bool {
    sys == PL_COLOR_SYSTEM_RGB || sys == PL_COLOR_SYSTEM_XYZ
}

#[no_mangle]
pub extern "C" fn pl_color_system_is_ycbcr_like(sys: c_int) -> bool {
    matches!(
        sys,
        PL_COLOR_SYSTEM_BT_601
            | PL_COLOR_SYSTEM_BT_709
            | PL_COLOR_SYSTEM_SMPTE_240M
            | PL_COLOR_SYSTEM_BT_2020_NC
            | PL_COLOR_SYSTEM_BT_2020_C
            | PL_COLOR_SYSTEM_BT_2100_PQ
            | PL_COLOR_SYSTEM_BT_2100_HLG
            | PL_COLOR_SYSTEM_DOLBYVISION
            | PL_COLOR_SYSTEM_YCGCO
    )
}

#[no_mangle]
pub extern "C" fn pl_color_transfer_nominal_peak(trc: c_int) -> f32 {
    match trc {
        PL_COLOR_TRC_PQ => 10_000.0 / 203.0,
        PL_COLOR_TRC_HLG => 1_000.0 / 203.0,
        _ => 1.0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_color_repr_equal(
    a: *const pl_color_repr,
    b: *const pl_color_repr,
) -> bool {
    match (a.as_ref(), b.as_ref()) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_color_repr_merge(
    orig: *mut pl_color_repr,
    update: *const pl_color_repr,
) {
    let (Some(o), Some(u)) = (orig.as_mut(), update.as_ref()) else {
        return;
    };
    if o.sys == PL_COLOR_SYSTEM_UNKNOWN {
        o.sys = u.sys;
    }
    if o.levels == PL_COLOR_LEVELS_UNKNOWN {
        o.levels = u.levels;
    }
    if o.alpha == 0 {
        o.alpha = u.alpha;
    }
    if o.bits.sample_depth == 0 {
        o.bits = u.bits;
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_color_repr_normalize(repr: *mut pl_color_repr) {
    if let Some(r) = repr.as_mut() {
        if r.levels == PL_COLOR_LEVELS_UNKNOWN {
            r.levels = pl_color_levels_guess(r);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_color_repr_decode(
    repr: *mut pl_color_repr,
    out: *mut pl_transform3x3,
) -> f32 {
    let (Some(r), Some(o)) = (repr.as_mut(), out.as_mut()) else {
        return 1.0;
    };
    let prim = match r.sys {
        PL_COLOR_SYSTEM_BT_601 => Primaries::Bt601_525,
        PL_COLOR_SYSTEM_BT_2020_NC | PL_COLOR_SYSTEM_BT_2020_C => Primaries::Bt2020,
        _ => Primaries::Bt709,
    };
    let mat = if pl_color_system_is_ycbcr_like(r.sys) {
        placebors_core::ycbcr_to_rgb_matrix(prim)
    } else {
        Mat3::IDENTITY
    };
    o.mat = mat3_to_c(mat);
    o.c = [0.0, 0.0, 0.0];
    1.0
}

#[no_mangle]
pub unsafe extern "C" fn pl_color_space_equal(
    a: *const pl_color_space,
    b: *const pl_color_space,
) -> bool {
    match (a.as_ref(), b.as_ref()) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_color_space_is_hdr(csp: *const pl_color_space) -> bool {
    let Some(c) = csp.as_ref() else {
        return false;
    };
    transfer_from_c(c.transfer).is_hdr() || c.hdr.max_luma > 203.0
}

#[no_mangle]
pub unsafe extern "C" fn pl_color_space_is_black_scaled(csp: *const pl_color_space) -> bool {
    let Some(c) = csp.as_ref() else {
        return false;
    };
    !transfer_from_c(c.transfer).is_hdr()
}

#[no_mangle]
pub unsafe extern "C" fn pl_color_space_merge(
    orig: *mut pl_color_space,
    update: *const pl_color_space,
) {
    let (Some(o), Some(u)) = (orig.as_mut(), update.as_ref()) else {
        return;
    };
    if o.primaries == PL_COLOR_PRIM_UNKNOWN {
        o.primaries = u.primaries;
    }
    if o.transfer == PL_COLOR_TRC_UNKNOWN {
        o.transfer = u.transfer;
    }
    pl_hdr_metadata_merge(&mut o.hdr, &u.hdr);
}

#[no_mangle]
pub unsafe extern "C" fn pl_color_space_infer(csp: *mut pl_color_space) {
    let Some(c) = csp.as_mut() else {
        return;
    };
    if c.primaries == PL_COLOR_PRIM_UNKNOWN {
        c.primaries = PL_COLOR_PRIM_BT_709;
    }
    if c.transfer == PL_COLOR_TRC_UNKNOWN {
        c.transfer = PL_COLOR_TRC_BT_1886;
    }
    if c.hdr.max_luma <= 0.0 {
        c.hdr.max_luma = transfer_from_c(c.transfer).nominal_peak_nits();
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_color_space_infer_ref(
    csp: *mut pl_color_space,
    ref_csp: *const pl_color_space,
) {
    if !ref_csp.is_null() {
        pl_color_space_merge(csp, ref_csp);
    }
    pl_color_space_infer(csp);
}

#[no_mangle]
pub unsafe extern "C" fn pl_color_space_infer_map(
    src: *mut pl_color_space,
    dst: *mut pl_color_space,
) {
    pl_color_space_infer(src);
    pl_color_space_infer(dst);
}

#[no_mangle]
pub unsafe extern "C" fn pl_color_space_nominal_luma(
    csp: *const pl_color_space,
    out_min: *mut f32,
    out_max: *mut f32,
) {
    let (min_v, max_v) = match csp.as_ref() {
        Some(c) => {
            let max = if c.hdr.max_luma > 0.0 {
                c.hdr.max_luma
            } else {
                transfer_from_c(c.transfer).nominal_peak_nits()
            };
            (c.hdr.min_luma.max(0.0), max)
        }
        None => (0.0, 203.0),
    };
    if let Some(p) = out_min.as_mut() {
        *p = min_v;
    }
    if let Some(p) = out_max.as_mut() {
        *p = max_v;
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_color_space_nominal_luma_ex(
    csp: *const pl_color_space,
    _scaling: c_int,
    out_min: *mut f32,
    out_max: *mut f32,
) {
    pl_color_space_nominal_luma(csp, out_min, out_max);
}

// --- HDR Metadata ---

#[no_mangle]
pub unsafe extern "C" fn pl_hdr_metadata_equal(
    a: *const pl_hdr_metadata,
    b: *const pl_hdr_metadata,
) -> bool {
    match (a.as_ref(), b.as_ref()) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_hdr_metadata_contains(
    data: *const pl_hdr_metadata,
    type_mask: c_int,
) -> bool {
    let Some(d) = data.as_ref() else {
        return false;
    };
    if type_mask == 0 {
        return d.max_luma > 0.0 || d.max_cll > 0.0;
    }
    (d.max_luma > 0.0) || (d.max_cll > 0.0) || (d.max_fall > 0.0)
}

#[no_mangle]
pub unsafe extern "C" fn pl_hdr_metadata_merge(
    orig: *mut pl_hdr_metadata,
    update: *const pl_hdr_metadata,
) {
    let (Some(o), Some(u)) = (orig.as_mut(), update.as_ref()) else {
        return;
    };
    if o.min_luma <= 0.0 {
        o.min_luma = u.min_luma;
    }
    if o.max_luma <= 0.0 {
        o.max_luma = u.max_luma;
    }
    if o.max_cll <= 0.0 {
        o.max_cll = u.max_cll;
    }
    if o.max_fall <= 0.0 {
        o.max_fall = u.max_fall;
    }
}

#[no_mangle]
pub extern "C" fn pl_hdr_rescale(from: c_int, to: c_int, x: f32) -> f32 {
    if from == to {
        return x;
    }
    let nits = match from {
        0 => x * 203.0, // PL_HDR_NORM
        1 => placebors_core::eotf_nits(Transfer::Pq, x, 10_000.0), // PL_HDR_PQ
        2 => x,         // PL_HDR_NITS
        _ => x,
    };
    match to {
        0 => nits / 203.0,
        1 => placebors_core::oetf_nits(Transfer::Pq, nits, 10_000.0),
        2 => nits,
        _ => nits,
    }
}

// --- Primaries & Colorimetry matrices ---

static PRIM_BT709: pl_raw_primaries = pl_raw_primaries {
    red: pl_cie_xy { x: 0.640, y: 0.330 },
    green: pl_cie_xy { x: 0.300, y: 0.600 },
    blue: pl_cie_xy { x: 0.150, y: 0.060 },
    white: pl_cie_xy {
        x: 0.3127,
        y: 0.3290,
    },
};

static PRIM_BT2020: pl_raw_primaries = pl_raw_primaries {
    red: pl_cie_xy { x: 0.708, y: 0.292 },
    green: pl_cie_xy { x: 0.170, y: 0.797 },
    blue: pl_cie_xy { x: 0.131, y: 0.046 },
    white: pl_cie_xy {
        x: 0.3127,
        y: 0.3290,
    },
};

static PRIM_DCI_P3: pl_raw_primaries = pl_raw_primaries {
    red: pl_cie_xy { x: 0.680, y: 0.320 },
    green: pl_cie_xy { x: 0.265, y: 0.690 },
    blue: pl_cie_xy { x: 0.150, y: 0.060 },
    white: pl_cie_xy {
        x: 0.3140,
        y: 0.3510,
    },
};

static PRIM_DISPLAY_P3: pl_raw_primaries = pl_raw_primaries {
    red: pl_cie_xy { x: 0.680, y: 0.320 },
    green: pl_cie_xy { x: 0.265, y: 0.690 },
    blue: pl_cie_xy { x: 0.150, y: 0.060 },
    white: pl_cie_xy {
        x: 0.3127,
        y: 0.3290,
    },
};

#[no_mangle]
pub extern "C" fn pl_raw_primaries_get(prim: c_int) -> *const pl_raw_primaries {
    match prim {
        PL_COLOR_PRIM_BT_2020 => &PRIM_BT2020,
        PL_COLOR_PRIM_DCI_P3 => &PRIM_DCI_P3,
        PL_COLOR_PRIM_DISPLAY_P3 => &PRIM_DISPLAY_P3,
        _ => &PRIM_BT709,
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_raw_primaries_equal(
    a: *const pl_raw_primaries,
    b: *const pl_raw_primaries,
) -> bool {
    match (a.as_ref(), b.as_ref()) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_raw_primaries_similar(
    a: *const pl_raw_primaries,
    b: *const pl_raw_primaries,
) -> bool {
    let (Some(a), Some(b)) = (a.as_ref(), b.as_ref()) else {
        return false;
    };
    const EPS: f32 = 0.005;
    (a.red.x - b.red.x).abs() < EPS
        && (a.red.y - b.red.y).abs() < EPS
        && (a.green.x - b.green.x).abs() < EPS
        && (a.green.y - b.green.y).abs() < EPS
        && (a.blue.x - b.blue.x).abs() < EPS
        && (a.blue.y - b.blue.y).abs() < EPS
        && (a.white.x - b.white.x).abs() < EPS
        && (a.white.y - b.white.y).abs() < EPS
}

#[no_mangle]
pub unsafe extern "C" fn pl_raw_primaries_merge(
    orig: *mut pl_raw_primaries,
    update: *const pl_raw_primaries,
) {
    let (Some(o), Some(u)) = (orig.as_mut(), update.as_ref()) else {
        return;
    };
    if o.white.y == 0.0 {
        *o = *u;
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_primaries_valid(prim: *const pl_raw_primaries) -> bool {
    let Some(p) = prim.as_ref() else {
        return false;
    };
    p.white.y > 0.0 && p.red.y > 0.0 && p.green.y > 0.0 && p.blue.y > 0.0
}

#[no_mangle]
pub unsafe extern "C" fn pl_primaries_compatible(
    a: *const pl_raw_primaries,
    b: *const pl_raw_primaries,
) -> bool {
    pl_raw_primaries_similar(a, b)
}

#[no_mangle]
pub unsafe extern "C" fn pl_primaries_superset(
    a: *const pl_raw_primaries,
    b: *const pl_raw_primaries,
) -> bool {
    pl_primaries_valid(a) && pl_primaries_valid(b)
}

#[no_mangle]
pub unsafe extern "C" fn pl_primaries_clip(
    x: f32,
    y: f32,
    prim: *const pl_raw_primaries,
    out: *mut pl_cie_xy,
) {
    let _ = prim;
    if let Some(o) = out.as_mut() {
        o.x = x.clamp(0.0, 1.0);
        o.y = y.clamp(0.0, 1.0);
    }
}

#[no_mangle]
pub extern "C" fn pl_white_from_temp(temp: f32) -> pl_cie_xy {
    let w = white_from_temp(temp);
    pl_cie_xy { x: w.x, y: w.y }
}

#[no_mangle]
pub unsafe extern "C" fn pl_get_rgb2xyz_matrix(prim: *const pl_raw_primaries) -> pl_matrix3x3 {
    let Some(p) = prim.as_ref() else {
        return mat3_to_c(Mat3::IDENTITY);
    };
    mat3_to_c(rgb_to_xyz_raw(raw_to_core(*p)))
}

#[no_mangle]
pub unsafe extern "C" fn pl_get_xyz2rgb_matrix(prim: *const pl_raw_primaries) -> pl_matrix3x3 {
    let Some(p) = prim.as_ref() else {
        return mat3_to_c(Mat3::IDENTITY);
    };
    mat3_to_c(xyz_to_rgb_raw(raw_to_core(*p)))
}

#[no_mangle]
pub extern "C" fn pl_get_adaptation_matrix(src: pl_cie_xy, dst: pl_cie_xy) -> pl_matrix3x3 {
    mat3_to_c(adaptation_matrix(
        CieXy::new(src.x, src.y),
        CieXy::new(dst.x, dst.y),
    ))
}

#[no_mangle]
pub unsafe extern "C" fn pl_get_color_mapping_matrix(
    src: *const pl_raw_primaries,
    dst: *const pl_raw_primaries,
    _intent: c_int,
) -> pl_matrix3x3 {
    let (Some(s), Some(d)) = (src.as_ref(), dst.as_ref()) else {
        return mat3_to_c(Mat3::IDENTITY);
    };
    mat3_to_c(gamut_conversion_matrix_raw(raw_to_core(*s), raw_to_core(*d)))
}

#[no_mangle]
pub extern "C" fn pl_get_cone_matrix(_params: *const c_void, _prim: *const pl_raw_primaries) -> pl_matrix3x3 {
    mat3_to_c(Mat3::IDENTITY)
}

#[no_mangle]
pub extern "C" fn pl_ipt_rgb2lms() -> pl_matrix3x3 {
    mat3_to_c(Mat3::from_rows(
        [0.4002, 0.7075, -0.0807],
        [-0.2280, 1.1500, 0.0612],
        [0.0, 0.0, 0.9184],
    ))
}

#[no_mangle]
pub extern "C" fn pl_ipt_lms2rgb() -> pl_matrix3x3 {
    let m = Mat3::from_rows(
        [0.4002, 0.7075, -0.0807],
        [-0.2280, 1.1500, 0.0612],
        [0.0, 0.0, 0.9184],
    );
    mat3_to_c(m.invert().unwrap_or(Mat3::IDENTITY))
}

// --- Tone mapping ---

#[no_mangle]
pub static pl_tone_map_clip: pl_tone_map_function = pl_tone_map_function {
    name: c"clip".as_ptr(),
    description: c"No tone mapping (clip)".as_ptr(),
    scaling: 0,
    map: None,
    map_inverse: None,
    free: None,
    param_desc: std::ptr::null(),
    param_min: 0.0,
    param_def: 0.0,
    param_max: 0.0,
};

#[no_mangle]
pub static pl_tone_map_reinhard: pl_tone_map_function = pl_tone_map_function {
    name: c"reinhard".as_ptr(),
    description: c"Reinhard".as_ptr(),
    scaling: 0,
    map: None,
    map_inverse: None,
    free: None,
    param_desc: c"Contrast".as_ptr(),
    param_min: 0.001,
    param_def: 0.5,
    param_max: 0.99,
};

#[no_mangle]
pub static pl_tone_map_hable: pl_tone_map_function = pl_tone_map_function {
    name: c"hable".as_ptr(),
    description: c"Filmic tone-mapping (Hable)".as_ptr(),
    scaling: 0,
    map: None,
    map_inverse: None,
    free: None,
    param_desc: std::ptr::null(),
    param_min: 0.0,
    param_def: 0.0,
    param_max: 0.0,
};

#[no_mangle]
pub static pl_tone_map_mobius: pl_tone_map_function = pl_tone_map_function {
    name: c"mobius".as_ptr(),
    description: c"Mobius".as_ptr(),
    scaling: 0,
    map: None,
    map_inverse: None,
    free: None,
    param_desc: c"Knee point".as_ptr(),
    param_min: 0.0,
    param_def: 0.3,
    param_max: 0.99,
};

#[no_mangle]
pub static pl_tone_map_bt2390: pl_tone_map_function = pl_tone_map_function {
    name: c"bt2390".as_ptr(),
    description: c"ITU-R BT.2390 EETF".as_ptr(),
    scaling: 3,
    map: None,
    map_inverse: None,
    free: None,
    param_desc: c"Knee offset".as_ptr(),
    param_min: 0.5,
    param_def: 1.0,
    param_max: 2.0,
};

#[no_mangle]
pub static pl_tone_map_bt2446a: pl_tone_map_function = pl_tone_map_function {
    name: c"bt2446a".as_ptr(),
    description: c"ITU-R BT.2446 Method A".as_ptr(),
    scaling: 2,
    map: None,
    map_inverse: None,
    free: None,
    param_desc: std::ptr::null(),
    param_min: 0.0,
    param_def: 0.0,
    param_max: 0.0,
};

#[no_mangle]
pub static pl_tone_map_gamma: pl_tone_map_function = pl_tone_map_function {
    name: c"gamma".as_ptr(),
    description: c"Gamma function with knee".as_ptr(),
    scaling: 0,
    map: None,
    map_inverse: None,
    free: None,
    param_desc: c"Knee point".as_ptr(),
    param_min: 0.001,
    param_def: 0.3,
    param_max: 1.0,
};

#[no_mangle]
pub static pl_tone_map_linear: pl_tone_map_function = pl_tone_map_function {
    name: c"linear".as_ptr(),
    description: c"Perceptually linear stretch".as_ptr(),
    scaling: 3,
    map: None,
    map_inverse: None,
    free: None,
    param_desc: c"Exposure".as_ptr(),
    param_min: 0.001,
    param_def: 1.0,
    param_max: 10.0,
};

#[no_mangle]
pub static pl_tone_map_linear_light: pl_tone_map_function = pl_tone_map_function {
    name: c"linearlight".as_ptr(),
    description: c"Linear light stretch".as_ptr(),
    scaling: 0,
    map: None,
    map_inverse: None,
    free: None,
    param_desc: c"Exposure".as_ptr(),
    param_min: 0.001,
    param_def: 1.0,
    param_max: 10.0,
};

#[no_mangle]
pub static pl_tone_map_spline: pl_tone_map_function = pl_tone_map_function {
    name: c"spline".as_ptr(),
    description: c"Single-pivot polynomial spline".as_ptr(),
    scaling: 3,
    map: None,
    map_inverse: None,
    free: None,
    param_desc: c"Contrast".as_ptr(),
    param_min: 0.0,
    param_def: 0.5,
    param_max: 1.5,
};

#[no_mangle]
pub static pl_tone_map_st2094_10: pl_tone_map_function = pl_tone_map_function {
    name: c"st2094-10".as_ptr(),
    description: c"SMPTE ST 2094-10 Annex B.2".as_ptr(),
    scaling: 2,
    map: None,
    map_inverse: None,
    free: None,
    param_desc: c"Knee point target".as_ptr(),
    param_min: 0.0,
    param_def: 0.7,
    param_max: 1.0,
};

#[no_mangle]
pub static pl_tone_map_st2094_40: pl_tone_map_function = pl_tone_map_function {
    name: c"st2094-40".as_ptr(),
    description: c"SMPTE ST 2094-40 Annex B".as_ptr(),
    scaling: 2,
    map: None,
    map_inverse: None,
    free: None,
    param_desc: c"Knee point target".as_ptr(),
    param_min: 0.0,
    param_def: 0.7,
    param_max: 1.0,
};

unsafe fn tm_method_from_fn(func: *const pl_tone_map_function) -> ToneMapMethod {
    let Some(f) = func.as_ref() else {
        return ToneMapMethod::Bt2390;
    };
    if f.name.is_null() {
        return ToneMapMethod::Bt2390;
    }
    let name = CStr::from_ptr(f.name).to_str().unwrap_or("bt2390");
    match name {
        "clip" => ToneMapMethod::Clip,
        "reinhard" => ToneMapMethod::Reinhard,
        "hable" => ToneMapMethod::Hable,
        "mobius" => ToneMapMethod::Mobius,
        "spline" => ToneMapMethod::Spline,
        _ => ToneMapMethod::Bt2390,
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_find_tone_map_function(
    name: *const c_char,
) -> *const pl_tone_map_function {
    if name.is_null() {
        return std::ptr::null();
    }
    let Ok(s) = CStr::from_ptr(name).to_str() else {
        return std::ptr::null();
    };
    match s {
        "clip" => &pl_tone_map_clip,
        "reinhard" => &pl_tone_map_reinhard,
        "hable" => &pl_tone_map_hable,
        "mobius" => &pl_tone_map_mobius,
        "bt.2390" | "bt2390" => &pl_tone_map_bt2390,
        "bt.2446a" | "bt2446a" => &pl_tone_map_bt2446a,
        "gamma" => &pl_tone_map_gamma,
        "linear" => &pl_tone_map_linear,
        "linearlight" => &pl_tone_map_linear_light,
        "spline" => &pl_tone_map_spline,
        "st2094-10" => &pl_tone_map_st2094_10,
        "st2094-40" => &pl_tone_map_st2094_40,
        _ => std::ptr::null(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_tone_map_params_equal(
    a: *const pl_tone_map_params,
    b: *const pl_tone_map_params,
) -> bool {
    let (Some(a), Some(b)) = (a.as_ref(), b.as_ref()) else {
        return false;
    };
    a.function == b.function
        && (a.param - b.param).abs() < 1e-6
        && (a.input_max - b.input_max).abs() < 1e-6
        && (a.output_max - b.output_max).abs() < 1e-6
}

#[no_mangle]
pub unsafe extern "C" fn pl_tone_map_params_infer(params: *mut pl_tone_map_params) {
    let Some(p) = params.as_mut() else {
        return;
    };
    if p.function.is_null() {
        p.function = &pl_tone_map_bt2390;
    }
    if p.input_max <= 0.0 {
        p.input_max = 1000.0;
    }
    if p.output_max <= 0.0 {
        p.output_max = 203.0;
    }
    if p.lut_size <= 0 {
        p.lut_size = 256;
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_tone_map_params_noop(params: *const pl_tone_map_params) -> bool {
    let Some(p) = params.as_ref() else {
        return true;
    };
    p.input_max <= p.output_max && p.input_max > 0.0
}

#[no_mangle]
pub unsafe extern "C" fn pl_tone_map_sample(params: *const pl_tone_map_params, x: f32) -> f32 {
    let Some(p) = params.as_ref() else {
        return x;
    };
    let core = ToneMapParams {
        method: tm_method_from_fn(p.function),
        src_peak_nits: p.input_max.max(1.0),
        dst_peak_nits: p.output_max.max(1.0),
        src_min_nits: p.input_min.max(0.0),
        dst_min_nits: p.output_min.max(0.0),
        ..Default::default()
    };
    tone_map_scalar(x.max(0.0), &core) * core.dst_peak_nits
}

#[no_mangle]
pub unsafe extern "C" fn pl_tone_map_generate(
    out: *mut f32,
    params: *const pl_tone_map_params,
) {
    let (Some(p), false) = (params.as_ref(), out.is_null()) else {
        return;
    };
    let len = (p.lut_size.max(2) as usize).min(4096);
    let slice = std::slice::from_raw_parts_mut(out, len);
    let core = ToneMapParams {
        method: tm_method_from_fn(p.function),
        src_peak_nits: p.input_max.max(1.0),
        dst_peak_nits: p.output_max.max(1.0),
        src_min_nits: p.input_min.max(0.0),
        dst_min_nits: p.output_min.max(0.0),
        ..Default::default()
    };
    placebors_core::generate_lut(&core, slice);
}

// --- Gamut mapping ---

#[no_mangle]
pub static pl_gamut_map_clip: pl_gamut_map_function = pl_gamut_map_function {
    name: c"clip".as_ptr(),
    description: c"No gamut mapping (hard clip)".as_ptr(),
    apply: None,
    complete: false,
    reserved: 0,
};

#[no_mangle]
pub static pl_gamut_map_perceptual: pl_gamut_map_function = pl_gamut_map_function {
    name: c"perceptual".as_ptr(),
    description: c"Perceptual mapping".as_ptr(),
    apply: None,
    complete: true,
    reserved: 0,
};

#[no_mangle]
pub static pl_gamut_map_relative: pl_gamut_map_function = pl_gamut_map_function {
    name: c"relative".as_ptr(),
    description: c"Colorimetric clip".as_ptr(),
    apply: None,
    complete: false,
    reserved: 0,
};

#[no_mangle]
pub static pl_gamut_map_saturation: pl_gamut_map_function = pl_gamut_map_function {
    name: c"saturation".as_ptr(),
    description: c"Saturation mapping".as_ptr(),
    apply: None,
    complete: true,
    reserved: 0,
};

#[no_mangle]
pub static pl_gamut_map_absolute: pl_gamut_map_function = pl_gamut_map_function {
    name: c"absolute".as_ptr(),
    description: c"Absolute colorimetric clip".as_ptr(),
    apply: None,
    complete: false,
    reserved: 0,
};

#[no_mangle]
pub static pl_gamut_map_darken: pl_gamut_map_function = pl_gamut_map_function {
    name: c"darken".as_ptr(),
    description: c"Darken and clip".as_ptr(),
    apply: None,
    complete: false,
    reserved: 0,
};

#[no_mangle]
pub static pl_gamut_map_highlight: pl_gamut_map_function = pl_gamut_map_function {
    name: c"highlight".as_ptr(),
    description: c"Highlight out-of-gamut pixels".as_ptr(),
    apply: None,
    complete: false,
    reserved: 0,
};

#[no_mangle]
pub static pl_gamut_map_linear: pl_gamut_map_function = pl_gamut_map_function {
    name: c"linear".as_ptr(),
    description: c"Linear desaturate".as_ptr(),
    apply: None,
    complete: false,
    reserved: 0,
};

#[no_mangle]
pub static pl_gamut_map_softclip: pl_gamut_map_function = pl_gamut_map_function {
    name: c"softclip".as_ptr(),
    description: c"Soft clipping".as_ptr(),
    apply: None,
    complete: false,
    reserved: 0,
};

#[no_mangle]
pub static pl_gamut_map_desaturate: pl_gamut_map_function = pl_gamut_map_function {
    name: c"desaturate".as_ptr(),
    description: c"Desaturating clip".as_ptr(),
    apply: None,
    complete: false,
    reserved: 0,
};

#[no_mangle]
pub unsafe extern "C" fn pl_find_gamut_map_function(
    name: *const c_char,
) -> *const pl_gamut_map_function {
    if name.is_null() {
        return std::ptr::null();
    }
    let Ok(s) = CStr::from_ptr(name).to_str() else {
        return std::ptr::null();
    };
    match s {
        "clip" => &pl_gamut_map_clip,
        "perceptual" => &pl_gamut_map_perceptual,
        "relative" => &pl_gamut_map_relative,
        "saturation" => &pl_gamut_map_saturation,
        "absolute" => &pl_gamut_map_absolute,
        "darken" => &pl_gamut_map_darken,
        "highlight" => &pl_gamut_map_highlight,
        "linear" => &pl_gamut_map_linear,
        "softclip" => &pl_gamut_map_softclip,
        "desaturate" => &pl_gamut_map_desaturate,
        _ => std::ptr::null(),
    }
}

// --- Blend / sigmoid defaults & filter preset tables ---

#[no_mangle]
pub static pl_sigmoid_default_params: pl_sigmoid_params = pl_sigmoid_params {
    center: 0.75,
    slope: 6.5,
};

#[no_mangle]
pub static pl_alpha_overlay: pl_blend_params = pl_blend_params {
    src_rgb: 2,
    dst_rgb: 3,
    src_alpha: 1,
    dst_alpha: 3,
};

static PL_FILTER_STUB_CONFIG: pl_filter_config = pl_filter_config { _opaque: [0; 80] };

#[no_mangle]
pub static pl_frame_mixers: [pl_filter_preset; 6] = [
    pl_filter_preset {
        name: c"none".as_ptr(),
        filter: std::ptr::null(),
        description: c"No frame mixing".as_ptr(),
    },
    pl_filter_preset {
        name: c"linear".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"Linear frame mixing".as_ptr(),
    },
    pl_filter_preset {
        name: c"oversample".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"Oversample (AKA SmoothMotion)".as_ptr(),
    },
    pl_filter_preset {
        name: c"mitchell_clamp".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"Clamped Mitchell spline".as_ptr(),
    },
    pl_filter_preset {
        name: c"hermite".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"Cubic spline (Hermite)".as_ptr(),
    },
    pl_filter_preset {
        name: std::ptr::null(),
        filter: std::ptr::null(),
        description: std::ptr::null(),
    },
];

#[no_mangle]
pub static pl_scale_filters: [pl_filter_preset; 28] = [
    pl_filter_preset {
        name: c"none".as_ptr(),
        filter: std::ptr::null(),
        description: c"Built-in sampling".as_ptr(),
    },
    pl_filter_preset {
        name: c"oversample".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"Oversample (Aspect-preserving NN)".as_ptr(),
    },
    pl_filter_preset {
        name: c"bilinear".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"Bilinear".as_ptr(),
    },
    pl_filter_preset {
        name: c"nearest".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"Nearest neighbour".as_ptr(),
    },
    pl_filter_preset {
        name: c"bicubic".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"Bicubic".as_ptr(),
    },
    pl_filter_preset {
        name: c"lanczos".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"Lanczos".as_ptr(),
    },
    pl_filter_preset {
        name: c"ewa_lanczos".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"Jinc (EWA Lanczos)".as_ptr(),
    },
    pl_filter_preset {
        name: c"ewa_lanczossharp".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"Sharpened Jinc".as_ptr(),
    },
    pl_filter_preset {
        name: c"ewa_lanczos4sharpest".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"Sharpened Jinc-AR, 4 taps".as_ptr(),
    },
    pl_filter_preset {
        name: c"gaussian".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"Gaussian".as_ptr(),
    },
    pl_filter_preset {
        name: c"spline16".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"Spline (2 taps)".as_ptr(),
    },
    pl_filter_preset {
        name: c"spline36".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"Spline (3 taps)".as_ptr(),
    },
    pl_filter_preset {
        name: c"spline64".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"Spline (4 taps)".as_ptr(),
    },
    pl_filter_preset {
        name: c"mitchell".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"Mitchell-Netravali".as_ptr(),
    },
    pl_filter_preset {
        name: c"sinc".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"Sinc (unwindowed)".as_ptr(),
    },
    pl_filter_preset {
        name: c"ginseng".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"Ginseng (Jinc-Sinc)".as_ptr(),
    },
    pl_filter_preset {
        name: c"ewa_jinc".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"EWA Jinc (unwindowed)".as_ptr(),
    },
    pl_filter_preset {
        name: c"ewa_ginseng".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"EWA Ginseng".as_ptr(),
    },
    pl_filter_preset {
        name: c"ewa_hann".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"EWA Hann".as_ptr(),
    },
    pl_filter_preset {
        name: c"hermite".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"Hermite".as_ptr(),
    },
    pl_filter_preset {
        name: c"catmull_rom".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"Catmull-Rom".as_ptr(),
    },
    pl_filter_preset {
        name: c"robidoux".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"Robidoux".as_ptr(),
    },
    pl_filter_preset {
        name: c"robidouxsharp".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"RobidouxSharp".as_ptr(),
    },
    pl_filter_preset {
        name: c"ewa_robidoux".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"EWA Robidoux".as_ptr(),
    },
    pl_filter_preset {
        name: c"ewa_robidouxsharp".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: c"EWA RobidouxSharp".as_ptr(),
    },
    pl_filter_preset {
        name: c"triangle".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: std::ptr::null(),
    },
    pl_filter_preset {
        name: c"ewa_hanning".as_ptr(),
        filter: &PL_FILTER_STUB_CONFIG,
        description: std::ptr::null(),
    },
    pl_filter_preset {
        name: std::ptr::null(),
        filter: std::ptr::null(),
        description: std::ptr::null(),
    },
];

#[no_mangle]
pub unsafe extern "C" fn pl_gamut_map_params_equal(
    a: *const pl_gamut_map_params,
    b: *const pl_gamut_map_params,
) -> bool {
    match (a.as_ref(), b.as_ref()) {
        (Some(a), Some(b)) => a.function == b.function && a.input_gamut == b.input_gamut && a.output_gamut == b.output_gamut,
        _ => false,
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_gamut_map_params_noop(params: *const pl_gamut_map_params) -> bool {
    let Some(p) = params.as_ref() else {
        return true;
    };
    p.input_gamut == p.output_gamut
}

#[no_mangle]
pub unsafe extern "C" fn pl_gamut_map_sample(
    params: *const pl_gamut_map_params,
    rgb: *mut f32,
) {
    let (Some(p), false) = (params.as_ref(), rgb.is_null()) else {
        return;
    };
    let s = std::slice::from_raw_parts_mut(rgb, 3);
    let mapped = placebors_core::gamut_map_rgb(
        [s[0], s[1], s[2]],
        Primaries::Bt709,
        GamutMapMethod::Perceptual,
        p.constants.softclip_knee.clamp(0.1, 0.99),
    );
    s.copy_from_slice(&mapped);
}

#[no_mangle]
pub unsafe extern "C" fn pl_gamut_map_generate(
    out: *mut f32,
    params: *const pl_gamut_map_params,
) {
    let (Some(p), false) = (params.as_ref(), out.is_null()) else {
        return;
    };
    let total = (p.lut_size_i.max(1) as usize)
        * (p.lut_size_c.max(1) as usize)
        * (p.lut_size_h.max(1) as usize)
        * 3;
    let slice = std::slice::from_raw_parts_mut(out, total.min(1 << 20));
    for v in slice.iter_mut() {
        *v = 0.0;
    }
}

// --- Dithering matrices ---

#[no_mangle]
pub unsafe extern "C" fn pl_generate_bayer_matrix(data: *mut f32, size: c_int) {
    if data.is_null() || size <= 0 {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let s = size as usize;
        let mat = generate_bayer_matrix(s);
        let len = (s * s).min(mat.len());
        std::ptr::copy_nonoverlapping(mat.as_ptr(), data, len);
    }));
}

#[no_mangle]
pub unsafe extern "C" fn pl_generate_blue_noise(data: *mut f32, size: c_int) {
    if data.is_null() || size <= 0 {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let s = size as usize;
        let mat = generate_blue_noise(s);
        let len = (s * s).min(mat.len());
        std::ptr::copy_nonoverlapping(mat.as_ptr(), data, len);
    }));
}

// --- Math: matrix2x2, matrix3x3, transform2x2, transform3x3 ---

#[no_mangle]
pub unsafe extern "C" fn pl_matrix2x2_apply(mat: *const pl_matrix2x2, vec: *mut [f32; 2]) {
    if let (Some(m), Some(v)) = (mat.as_ref(), vec.as_mut()) {
        *v = mat2_from_c(*m).apply(*v);
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_matrix2x2_apply_rc(mat: *const pl_matrix2x2, rc: *mut pl_rect2df) {
    if let (Some(m), Some(r)) = (mat.as_ref(), rc.as_mut()) {
        let mm = mat2_from_c(*m);
        let p0 = mm.apply([r.x0, r.y0]);
        let p1 = mm.apply([r.x1, r.y1]);
        r.x0 = p0[0];
        r.y0 = p0[1];
        r.x1 = p1[0];
        r.y1 = p1[1];
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_matrix2x2_invert(mat: *mut pl_matrix2x2) {
    if let Some(m) = mat.as_mut() {
        if let Some(inv) = mat2_from_c(*m).invert() {
            *m = mat2_to_c(inv);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_matrix2x2_mul(a: *mut pl_matrix2x2, b: *const pl_matrix2x2) {
    if let (Some(a), Some(b)) = (a.as_mut(), b.as_ref()) {
        *a = mat2_to_c(mat2_from_c(*a).mul(mat2_from_c(*b)));
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_matrix2x2_rmul(a: *const pl_matrix2x2, b: *mut pl_matrix2x2) {
    if let (Some(a), Some(b)) = (a.as_ref(), b.as_mut()) {
        *b = mat2_to_c(mat2_from_c(*a).mul(mat2_from_c(*b)));
    }
}

#[no_mangle]
pub extern "C" fn pl_matrix2x2_rotation(angle: f32) -> pl_matrix2x2 {
    mat2_to_c(Mat2::rotation(angle))
}

#[no_mangle]
pub unsafe extern "C" fn pl_matrix2x2_scale(mat: *mut pl_matrix2x2, scale: f32) {
    if let Some(m) = mat.as_mut() {
        *m = mat2_to_c(mat2_from_c(*m).scale(scale));
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_matrix3x3_apply(mat: *const pl_matrix3x3, vec: *mut [f32; 3]) {
    if let (Some(m), Some(v)) = (mat.as_ref(), vec.as_mut()) {
        *v = mat3_from_c(*m).apply(*v);
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_matrix3x3_apply_rc(mat: *const pl_matrix3x3, rc: *mut pl_rect3df) {
    if let (Some(m), Some(r)) = (mat.as_ref(), rc.as_mut()) {
        let mm = mat3_from_c(*m);
        let p0 = mm.apply([r.x0, r.y0, r.z0]);
        let p1 = mm.apply([r.x1, r.y1, r.z1]);
        r.x0 = p0[0];
        r.y0 = p0[1];
        r.z0 = p0[2];
        r.x1 = p1[0];
        r.y1 = p1[1];
        r.z1 = p1[2];
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_matrix3x3_invert(mat: *mut pl_matrix3x3) {
    if let Some(m) = mat.as_mut() {
        if let Some(inv) = mat3_from_c(*m).invert() {
            *m = mat3_to_c(inv);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_matrix3x3_mul(a: *mut pl_matrix3x3, b: *const pl_matrix3x3) {
    if let (Some(a), Some(b)) = (a.as_mut(), b.as_ref()) {
        *a = mat3_to_c(mat3_from_c(*a).mul(mat3_from_c(*b)));
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_matrix3x3_rmul(a: *const pl_matrix3x3, b: *mut pl_matrix3x3) {
    if let (Some(a), Some(b)) = (a.as_ref(), b.as_mut()) {
        *b = mat3_to_c(mat3_from_c(*a).mul(mat3_from_c(*b)));
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_matrix3x3_scale(mat: *mut pl_matrix3x3, scale: f32) {
    if let Some(m) = mat.as_mut() {
        *m = mat3_to_c(mat3_from_c(*m).scale(scale));
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_transform2x2_apply(t: *const pl_transform2x2, vec: *mut [f32; 2]) {
    if let (Some(t), Some(v)) = (t.as_ref(), vec.as_mut()) {
        let r = mat2_from_c(t.mat).apply(*v);
        *v = [r[0] + t.c[0], r[1] + t.c[1]];
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_transform2x2_apply_rc(t: *const pl_transform2x2, rc: *mut pl_rect2df) {
    if let (Some(t), Some(r)) = (t.as_ref(), rc.as_mut()) {
        let mut p0 = [r.x0, r.y0];
        let mut p1 = [r.x1, r.y1];
        pl_transform2x2_apply(t, &mut p0);
        pl_transform2x2_apply(t, &mut p1);
        r.x0 = p0[0];
        r.y0 = p0[1];
        r.x1 = p1[0];
        r.y1 = p1[1];
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_transform2x2_bounds(t: *const pl_transform2x2, rc: *mut pl_rect2df) {
    pl_transform2x2_apply_rc(t, rc);
    pl_rect2df_normalize(rc);
}

#[no_mangle]
pub unsafe extern "C" fn pl_transform2x2_invert(t: *mut pl_transform2x2) {
    if let Some(t) = t.as_mut() {
        if let Some(inv) = mat2_from_c(t.mat).invert() {
            let nc = inv.apply([-t.c[0], -t.c[1]]);
            t.mat = mat2_to_c(inv);
            t.c = nc;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_transform2x2_mul(a: *mut pl_transform2x2, b: *const pl_transform2x2) {
    if let (Some(a), Some(b)) = (a.as_mut(), b.as_ref()) {
        let ma = mat2_from_c(a.mat);
        let mb = mat2_from_c(b.mat);
        let bc = ma.apply(b.c);
        a.mat = mat2_to_c(ma.mul(mb));
        a.c = [a.c[0] + bc[0], a.c[1] + bc[1]];
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_transform2x2_rmul(a: *const pl_transform2x2, b: *mut pl_transform2x2) {
    if let (Some(a), Some(b)) = (a.as_ref(), b.as_mut()) {
        let mut res = *a;
        pl_transform2x2_mul(&mut res, b);
        *b = res;
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_transform2x2_scale(t: *mut pl_transform2x2, scale: f32) {
    if let Some(t) = t.as_mut() {
        t.mat = mat2_to_c(mat2_from_c(t.mat).scale(scale));
        t.c = [t.c[0] * scale, t.c[1] * scale];
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_transform3x3_apply(t: *const pl_transform3x3, vec: *mut [f32; 3]) {
    if let (Some(t), Some(v)) = (t.as_ref(), vec.as_mut()) {
        let r = mat3_from_c(t.mat).apply(*v);
        *v = [r[0] + t.c[0], r[1] + t.c[1], r[2] + t.c[2]];
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_transform3x3_apply_rc(t: *const pl_transform3x3, rc: *mut pl_rect3df) {
    if let (Some(t), Some(r)) = (t.as_ref(), rc.as_mut()) {
        let mut p0 = [r.x0, r.y0, r.z0];
        let mut p1 = [r.x1, r.y1, r.z1];
        pl_transform3x3_apply(t, &mut p0);
        pl_transform3x3_apply(t, &mut p1);
        r.x0 = p0[0];
        r.y0 = p0[1];
        r.z0 = p0[2];
        r.x1 = p1[0];
        r.y1 = p1[1];
        r.z1 = p1[2];
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_transform3x3_invert(t: *mut pl_transform3x3) {
    if let Some(t) = t.as_mut() {
        if let Some(inv) = mat3_from_c(t.mat).invert() {
            let nc = inv.apply([-t.c[0], -t.c[1], -t.c[2]]);
            t.mat = mat3_to_c(inv);
            t.c = nc;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_transform3x3_scale(t: *mut pl_transform3x3, scale: f32) {
    if let Some(t) = t.as_mut() {
        t.mat = mat3_to_c(mat3_from_c(t.mat).scale(scale));
        t.c = [t.c[0] * scale, t.c[1] * scale, t.c[2] * scale];
    }
}

// --- Rect helpers ---

#[no_mangle]
pub unsafe extern "C" fn pl_rect2d_normalize(rc: *mut pl_rect2d) {
    if let Some(r) = rc.as_mut() {
        if r.x0 > r.x1 {
            std::mem::swap(&mut r.x0, &mut r.x1);
        }
        if r.y0 > r.y1 {
            std::mem::swap(&mut r.y0, &mut r.y1);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_rect2df_normalize(rc: *mut pl_rect2df) {
    if let Some(r) = rc.as_mut() {
        if r.x0 > r.x1 {
            std::mem::swap(&mut r.x0, &mut r.x1);
        }
        if r.y0 > r.y1 {
            std::mem::swap(&mut r.y0, &mut r.y1);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_rect2df_aspect(rc: *const pl_rect2df) -> f32 {
    let Some(r) = rc.as_ref() else {
        return 0.0;
    };
    let h = (r.y1 - r.y0).abs();
    if h < 1e-6 {
        0.0
    } else {
        (r.x1 - r.x0).abs() / h
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_rect2df_aspect_set(rc: *mut pl_rect2df, aspect: f32, panscan: f32) {
    let Some(r) = rc.as_mut() else {
        return;
    };
    let cur = pl_rect2df_aspect(r);
    if cur <= 0.0 || aspect <= 0.0 {
        return;
    }
    let _ = panscan;
    let cx = 0.5 * (r.x0 + r.x1);
    let half_w = 0.5 * (r.y1 - r.y0).abs() * aspect;
    r.x0 = cx - half_w;
    r.x1 = cx + half_w;
}

#[no_mangle]
pub unsafe extern "C" fn pl_rect2df_aspect_fit(
    rc: *mut pl_rect2df,
    src: *const pl_rect2df,
    panscan: f32,
) {
    pl_rect2df_aspect_set(rc, pl_rect2df_aspect(src), panscan);
}

#[no_mangle]
pub unsafe extern "C" fn pl_rect2df_offset(rc: *mut pl_rect2df, x: f32, y: f32) {
    if let Some(r) = rc.as_mut() {
        r.x0 += x;
        r.x1 += x;
        r.y0 += y;
        r.y1 += y;
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_rect2df_rotate(rc: *mut pl_rect2df, rot: c_int) {
    if let Some(r) = rc.as_mut() {
        if rot & 1 != 0 {
            std::mem::swap(&mut r.x0, &mut r.y0);
            std::mem::swap(&mut r.x1, &mut r.y1);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_rect2df_round(rc: *mut pl_rect2df) {
    if let Some(r) = rc.as_mut() {
        r.x0 = r.x0.round();
        r.y0 = r.y0.round();
        r.x1 = r.x1.round();
        r.y1 = r.y1.round();
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_rect2df_stretch(rc: *mut pl_rect2df, sx: f32, sy: f32) {
    if let Some(r) = rc.as_mut() {
        let cx = 0.5 * (r.x0 + r.x1);
        let cy = 0.5 * (r.y0 + r.y1);
        let hw = 0.5 * (r.x1 - r.x0) * sx;
        let hh = 0.5 * (r.y1 - r.y0) * sy;
        r.x0 = cx - hw;
        r.x1 = cx + hw;
        r.y0 = cy - hh;
        r.y1 = cy + hh;
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_rect3d_normalize(rc: *mut pl_rect3d) {
    if let Some(r) = rc.as_mut() {
        if r.x0 > r.x1 {
            std::mem::swap(&mut r.x0, &mut r.x1);
        }
        if r.y0 > r.y1 {
            std::mem::swap(&mut r.y0, &mut r.y1);
        }
        if r.z0 > r.z1 {
            std::mem::swap(&mut r.z0, &mut r.z1);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_rect3df_normalize(rc: *mut pl_rect3df) {
    if let Some(r) = rc.as_mut() {
        if r.x0 > r.x1 {
            std::mem::swap(&mut r.x0, &mut r.x1);
        }
        if r.y0 > r.y1 {
            std::mem::swap(&mut r.y0, &mut r.y1);
        }
        if r.z0 > r.z1 {
            std::mem::swap(&mut r.z0, &mut r.z1);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_rect3df_round(rc: *mut pl_rect3df) {
    if let Some(r) = rc.as_mut() {
        r.x0 = r.x0.round();
        r.y0 = r.y0.round();
        r.z0 = r.z0.round();
        r.x1 = r.x1.round();
        r.y1 = r.y1.round();
        r.z1 = r.z1.round();
    }
}

// --- pl_var_* & layouts ---

macro_rules! var_ctor {
    ($fn_name:ident, $ty:expr, $dv:expr, $dm:expr) => {
        #[no_mangle]
        pub extern "C" fn $fn_name(name: *const c_char) -> pl_var {
            pl_var {
                name,
                type_: $ty,
                dim_v: $dv,
                dim_m: $dm,
                dim_a: 1,
            }
        }
    };
}

var_ctor!(pl_var_float, PL_VAR_FLOAT, 1, 1);
var_ctor!(pl_var_vec2, PL_VAR_FLOAT, 2, 1);
var_ctor!(pl_var_vec3, PL_VAR_FLOAT, 3, 1);
var_ctor!(pl_var_vec4, PL_VAR_FLOAT, 4, 1);
var_ctor!(pl_var_mat2, PL_VAR_FLOAT, 2, 2);
var_ctor!(pl_var_mat2x3, PL_VAR_FLOAT, 2, 3);
var_ctor!(pl_var_mat2x4, PL_VAR_FLOAT, 2, 4);
var_ctor!(pl_var_mat3, PL_VAR_FLOAT, 3, 3);
var_ctor!(pl_var_mat3x4, PL_VAR_FLOAT, 3, 4);
var_ctor!(pl_var_mat4, PL_VAR_FLOAT, 4, 4);
var_ctor!(pl_var_mat4x2, PL_VAR_FLOAT, 4, 2);
var_ctor!(pl_var_mat4x3, PL_VAR_FLOAT, 4, 3);
var_ctor!(pl_var_int, PL_VAR_SINT, 1, 1);
var_ctor!(pl_var_ivec2, PL_VAR_SINT, 2, 1);
var_ctor!(pl_var_ivec3, PL_VAR_SINT, 3, 1);
var_ctor!(pl_var_ivec4, PL_VAR_SINT, 4, 1);
var_ctor!(pl_var_uint, PL_VAR_UINT, 1, 1);
var_ctor!(pl_var_uvec2, PL_VAR_UINT, 2, 1);
var_ctor!(pl_var_uvec3, PL_VAR_UINT, 3, 1);
var_ctor!(pl_var_uvec4, PL_VAR_UINT, 4, 1);

#[no_mangle]
pub extern "C" fn pl_var_type_size(type_: c_int) -> usize {
    match type_ {
        PL_VAR_SINT | PL_VAR_UINT | PL_VAR_FLOAT => 4,
        _ => 0,
    }
}

#[no_mangle]
pub extern "C" fn pl_var_glsl_type_name(var: pl_var) -> *const c_char {
    match (var.type_, var.dim_v, var.dim_m) {
        (PL_VAR_FLOAT, 1, 1) => c"float".as_ptr(),
        (PL_VAR_FLOAT, 2, 1) => c"vec2".as_ptr(),
        (PL_VAR_FLOAT, 3, 1) => c"vec3".as_ptr(),
        (PL_VAR_FLOAT, 4, 1) => c"vec4".as_ptr(),
        (PL_VAR_FLOAT, 2, 2) => c"mat2".as_ptr(),
        (PL_VAR_FLOAT, 3, 3) => c"mat3".as_ptr(),
        (PL_VAR_FLOAT, 4, 4) => c"mat4".as_ptr(),
        (PL_VAR_SINT, 1, 1) => c"int".as_ptr(),
        (PL_VAR_UINT, 1, 1) => c"uint".as_ptr(),
        _ => c"float".as_ptr(),
    }
}

#[no_mangle]
pub extern "C" fn pl_var_from_fmt(_fmt: *const c_void, name: *const c_char) -> pl_var {
    pl_var_vec4(name)
}

fn align_up(offset: usize, align: usize) -> usize {
    if align == 0 {
        return offset;
    }
    (offset + align - 1) & !(align - 1)
}

#[no_mangle]
pub unsafe extern "C" fn pl_var_host_layout(offset: usize, var: *const pl_var) -> pl_var_layout {
    let Some(v) = var.as_ref() else {
        return pl_var_layout::default();
    };
    let elem = pl_var_type_size(v.type_).max(1);
    let stride = elem * v.dim_v.max(1) as usize;
    let size = stride * v.dim_m.max(1) as usize * v.dim_a.max(1) as usize;
    pl_var_layout {
        offset: align_up(offset, elem),
        stride,
        size,
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_std140_layout(offset: usize, var: *const pl_var) -> pl_var_layout {
    let Some(v) = var.as_ref() else {
        return pl_var_layout::default();
    };
    let elem = pl_var_type_size(v.type_).max(4);
    let vec_align = match v.dim_v {
        1 => elem,
        2 => elem * 2,
        _ => elem * 4,
    };
    let is_arr_or_mat = v.dim_m > 1 || v.dim_a > 1;
    let align = if is_arr_or_mat { 16 } else { vec_align };
    let stride = if is_arr_or_mat {
        align_up(elem * v.dim_v.max(1) as usize, 16)
    } else {
        elem * v.dim_v.max(1) as usize
    };
    let size = stride * v.dim_m.max(1) as usize * v.dim_a.max(1) as usize;
    pl_var_layout {
        offset: align_up(offset, align),
        stride,
        size,
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_std430_layout(offset: usize, var: *const pl_var) -> pl_var_layout {
    let Some(v) = var.as_ref() else {
        return pl_var_layout::default();
    };
    let elem = pl_var_type_size(v.type_).max(4);
    let align = match v.dim_v {
        1 => elem,
        2 => elem * 2,
        _ => elem * 4,
    };
    let stride = elem * v.dim_v.max(1) as usize;
    let size = stride * v.dim_m.max(1) as usize * v.dim_a.max(1) as usize;
    pl_var_layout {
        offset: align_up(offset, align),
        stride,
        size,
    }
}

// --- Cache lifecycle ---

#[no_mangle]
pub extern "C" fn pl_cache_create(_params: *const c_void) -> *mut PlCache {
    catch_unwind(|| {
        Box::into_raw(Box::new(PlCache {
            entries: HashMap::new(),
            max_total_size: 16 * 1024 * 1024,
        }))
    })
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn pl_cache_destroy(cache: *mut *mut PlCache) {
    if cache.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let ptr = *cache;
        if !ptr.is_null() {
            drop(Box::from_raw(ptr));
            *cache = std::ptr::null_mut();
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn pl_cache_reset(cache: *mut PlCache) {
    if let Some(c) = cache.as_mut() {
        c.entries.clear();
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_cache_objects(cache: *const PlCache) -> c_int {
    cache.as_ref().map(|c| c.entries.len() as c_int).unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn pl_cache_size(cache: *const PlCache) -> usize {
    cache
        .as_ref()
        .map(|c| c.entries.values().map(|v| v.len()).sum())
        .unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn pl_cache_get(cache: *mut PlCache, _obj: *mut c_void) -> bool {
    let _ = cache;
    false
}

#[no_mangle]
pub unsafe extern "C" fn pl_cache_set(cache: *mut PlCache, _obj: *mut c_void) {
    let _ = cache;
}

#[no_mangle]
pub unsafe extern "C" fn pl_cache_try_set(cache: *mut PlCache, _obj: *mut c_void) -> bool {
    let _ = cache;
    false
}

#[no_mangle]
pub unsafe extern "C" fn pl_cache_iterate(
    cache: *const PlCache,
    _cb: *const c_void,
    _priv: *mut c_void,
) {
    let _ = cache;
}

#[no_mangle]
pub unsafe extern "C" fn pl_cache_load(cache: *mut PlCache, _data: *const u8, _size: usize) -> c_int {
    let _ = cache;
    0
}

#[no_mangle]
pub unsafe extern "C" fn pl_cache_load_ex(
    cache: *mut PlCache,
    _read: *const c_void,
    _priv: *mut c_void,
) -> c_int {
    let _ = cache;
    0
}

#[no_mangle]
pub unsafe extern "C" fn pl_cache_save(cache: *const PlCache, _data: *mut u8, _size: usize) -> usize {
    let _ = cache;
    0
}

#[no_mangle]
pub unsafe extern "C" fn pl_cache_save_ex(
    cache: *const PlCache,
    _write: *const c_void,
    _priv: *mut c_void,
) -> usize {
    let _ = cache;
    0
}

// --- ICC lifecycle ---

#[no_mangle]
pub unsafe extern "C" fn pl_icc_profile_compute_signature(prof: *mut c_void) {
    let _ = prof;
}

#[no_mangle]
pub unsafe extern "C" fn pl_icc_profile_equal(a: *const c_void, b: *const c_void) -> bool {
    !a.is_null() && a == b
}

#[no_mangle]
pub unsafe extern "C" fn pl_icc_open(_log: *mut PlLog, _prof: *const c_void) -> *mut PlIccObject {
    catch_unwind(|| {
        Box::into_raw(Box::new(PlIccObject {
            signature: 0,
            size: 0,
        }))
    })
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn pl_icc_close(icc: *mut *mut PlIccObject) {
    if icc.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let ptr = *icc;
        if !ptr.is_null() {
            drop(Box::from_raw(ptr));
            *icc = std::ptr::null_mut();
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn pl_icc_update(
    _log: *mut PlLog,
    icc: *mut *mut PlIccObject,
    _prof: *const c_void,
    _params: *const c_void,
) -> bool {
    if icc.is_null() {
        return false;
    }
    if (*icc).is_null() {
        *icc = pl_icc_open(std::ptr::null_mut(), std::ptr::null());
    }
    !(*icc).is_null()
}

#[no_mangle]
pub unsafe extern "C" fn pl_icc_decode(
    _icc: *mut PlIccObject,
    _lut: *mut c_void,
    _buf: *mut f32,
) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn pl_icc_encode(
    _icc: *mut PlIccObject,
    _lut: *mut c_void,
    _buf: *mut f32,
) -> bool {
    false
}

// --- Options lifecycle ---

#[no_mangle]
pub extern "C" fn pl_options_alloc(_log: *mut PlLog) -> *mut PlOptions {
    catch_unwind(|| {
        Box::into_raw(Box::new(PlOptions {
            kv: BTreeMap::new(),
            hooks: Vec::new(),
        }))
    })
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn pl_options_free(opts: *mut *mut PlOptions) {
    if opts.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let ptr = *opts;
        if !ptr.is_null() {
            drop(Box::from_raw(ptr));
            *opts = std::ptr::null_mut();
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn pl_options_reset(opts: *mut PlOptions, _preset: *const c_void) {
    if let Some(o) = opts.as_mut() {
        o.kv.clear();
        o.hooks.clear();
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_options_load(opts: *mut PlOptions, _str: *const c_char) -> bool {
    !opts.is_null()
}

#[no_mangle]
pub unsafe extern "C" fn pl_options_save(opts: *const PlOptions) -> *mut c_char {
    if opts.is_null() {
        return std::ptr::null_mut();
    }
    CString::new("").map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn pl_options_get(opts: *const PlOptions, _key: *const c_char) -> *const c_char {
    let _ = opts;
    std::ptr::null()
}

#[no_mangle]
pub unsafe extern "C" fn pl_options_set_str(
    opts: *mut PlOptions,
    key: *const c_char,
    val: *const c_char,
) -> bool {
    let (Some(o), false, false) = (opts.as_mut(), key.is_null(), val.is_null()) else {
        return false;
    };
    let (Ok(k), Ok(v)) = (CStr::from_ptr(key).to_str(), CStr::from_ptr(val).to_str()) else {
        return false;
    };
    o.kv.insert(k.to_owned(), v.to_owned());
    true
}

#[no_mangle]
pub unsafe extern "C" fn pl_options_iterate(
    opts: *const PlOptions,
    _cb: *const c_void,
    _priv: *mut c_void,
) {
    let _ = opts;
}

#[no_mangle]
pub unsafe extern "C" fn pl_options_add_hook(opts: *mut PlOptions, hook: *const c_void) {
    if let Some(o) = opts.as_mut() {
        o.hooks.push(hook as usize);
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_options_insert_hook(
    opts: *mut PlOptions,
    hook: *const c_void,
    idx: c_int,
) {
    if let Some(o) = opts.as_mut() {
        let i = (idx.max(0) as usize).min(o.hooks.len());
        o.hooks.insert(i, hook as usize);
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_options_remove_hook_at(opts: *mut PlOptions, idx: c_int) {
    if let Some(o) = opts.as_mut() {
        if idx >= 0 && (idx as usize) < o.hooks.len() {
            o.hooks.remove(idx as usize);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_find_option(_name: *const c_char) -> *const c_void {
    std::ptr::null()
}

// --- Queue lifecycle ---

#[no_mangle]
pub extern "C" fn pl_queue_create(_gpu: *mut c_void) -> *mut PlQueue {
    catch_unwind(|| {
        Box::into_raw(Box::new(PlQueue {
            frames: VecDeque::new(),
            pts: VecDeque::new(),
        }))
    })
    .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn pl_queue_destroy(queue: *mut *mut PlQueue) {
    if queue.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let ptr = *queue;
        if !ptr.is_null() {
            drop(Box::from_raw(ptr));
            *queue = std::ptr::null_mut();
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn pl_queue_reset(queue: *mut PlQueue) {
    if let Some(q) = queue.as_mut() {
        q.frames.clear();
        q.pts.clear();
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_queue_num_frames(queue: *const PlQueue) -> c_int {
    queue.as_ref().map(|q| q.frames.len() as c_int).unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn pl_queue_estimate_fps(queue: *const PlQueue) -> f32 {
    let Some(q) = queue.as_ref() else {
        return 0.0;
    };
    if q.pts.len() < 2 {
        return 0.0;
    }
    let dt = (q.pts.back().copied().unwrap_or(0.0) - q.pts.front().copied().unwrap_or(0.0)).abs();
    if dt > 1e-6 {
        (q.pts.len() - 1) as f32 / dt as f32
    } else {
        0.0
    }
}

#[no_mangle]
pub unsafe extern "C" fn pl_queue_estimate_vps(queue: *const PlQueue) -> f32 {
    pl_queue_estimate_fps(queue)
}

#[no_mangle]
pub unsafe extern "C" fn pl_queue_push(queue: *mut PlQueue, _frame: *const c_void) {
    let _ = queue;
}

#[no_mangle]
pub unsafe extern "C" fn pl_queue_push_block(
    queue: *mut PlQueue,
    _timeout: u64,
    _frame: *const c_void,
) -> bool {
    let _ = queue;
    false
}

#[no_mangle]
pub unsafe extern "C" fn pl_queue_peek(
    queue: *mut PlQueue,
    _pts: f64,
    _out: *mut c_void,
) -> bool {
    let _ = queue;
    false
}

#[no_mangle]
pub unsafe extern "C" fn pl_queue_update(
    queue: *mut PlQueue,
    _out_mix: *mut c_void,
    _params: *const c_void,
) -> c_int {
    let _ = queue;
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::size_of;

    #[test]
    fn abi_struct_and_table_sizes() {
        assert_eq!(size_of::<pl_tone_map_function>(), 72);
        assert_eq!(size_of::<pl_gamut_map_function>(), 40);
        assert_eq!(size_of::<pl_sigmoid_params>(), 8);
        assert_eq!(size_of::<pl_blend_params>(), 16);
        assert_eq!(size_of::<pl_filter_config>(), 80);
        assert_eq!(size_of::<pl_filter_preset>(), 24);
        assert_eq!(size_of::<[pl_filter_preset; 6]>(), 144);
        assert_eq!(size_of::<[pl_filter_preset; 28]>(), 672);
    }

    #[test]
    fn preset_tables_are_null_terminated() {
        assert!(pl_frame_mixers[pl_frame_mixers.len() - 1].name.is_null());
        assert!(pl_scale_filters[pl_scale_filters.len() - 1].name.is_null());
    }

    #[test]
    fn find_functions_return_exported_statics() {
        unsafe {
            assert_eq!(pl_find_tone_map_function(c"bt2390".as_ptr()), &pl_tone_map_bt2390);
            assert_eq!(pl_find_tone_map_function(c"bt.2390".as_ptr()), &pl_tone_map_bt2390);
            assert_eq!(pl_find_tone_map_function(c"st2094-10".as_ptr()), &pl_tone_map_st2094_10);
            assert_eq!(pl_find_tone_map_function(c"st2094-40".as_ptr()), &pl_tone_map_st2094_40);
            assert_eq!(pl_find_tone_map_function(c"bt2446a".as_ptr()), &pl_tone_map_bt2446a);
            assert_eq!(pl_find_gamut_map_function(c"perceptual".as_ptr()), &pl_gamut_map_perceptual);
            assert_eq!(pl_find_gamut_map_function(c"absolute".as_ptr()), &pl_gamut_map_absolute);
            assert_eq!(pl_find_gamut_map_function(c"darken".as_ptr()), &pl_gamut_map_darken);
            assert_eq!(pl_find_gamut_map_function(c"highlight".as_ptr()), &pl_gamut_map_highlight);
            assert_eq!(pl_find_gamut_map_function(c"linear".as_ptr()), &pl_gamut_map_linear);
        }
    }
}
