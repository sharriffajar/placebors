use std::ffi::CStr;
use std::ptr;

use placebors_capi::types::*;
use placebors_capi::*;

#[test]
fn version_and_abi_number() {
    assert_eq!(pl_fix_ver(), 338);
    let ver = unsafe { CStr::from_ptr(pl_version()).to_str().unwrap() };
    assert!(ver.contains("338"));
}

#[test]
fn null_pointer_safety() {
    unsafe {
        pl_log_destroy(ptr::null_mut());
        pl_log_level_update(ptr::null_mut(), 0);
        assert!(!pl_color_space_is_hdr(ptr::null()));
        assert!(!pl_color_space_equal(ptr::null(), ptr::null()));
        pl_color_space_infer(ptr::null_mut());
        assert!(!pl_color_repr_equal(ptr::null(), ptr::null()));
        pl_color_repr_normalize(ptr::null_mut());
        assert!(!pl_hdr_metadata_equal(ptr::null(), ptr::null()));
        assert!(!pl_primaries_valid(ptr::null()));
        assert!(pl_find_tone_map_function(ptr::null()).is_null());
        assert!(pl_find_gamut_map_function(ptr::null()).is_null());
        pl_tone_map_generate(ptr::null_mut(), ptr::null());
        pl_gamut_map_generate(ptr::null_mut(), ptr::null());
        pl_generate_bayer_matrix(ptr::null_mut(), 8);
        pl_generate_blue_noise(ptr::null_mut(), 32);
        pl_cache_destroy(ptr::null_mut());
        pl_icc_close(ptr::null_mut());
        pl_options_free(ptr::null_mut());
        pl_queue_destroy(ptr::null_mut());
    }
}

#[test]
fn lifecycles_log_cache_options_queue_icc() {
    unsafe {
        let mut log = pl_log_create_338(338, ptr::null());
        assert!(!log.is_null());
        pl_log_level_update(log, 4);
        pl_log_destroy(&mut log);
        assert!(log.is_null());

        let mut cache = pl_cache_create(ptr::null());
        assert!(!cache.is_null());
        assert_eq!(pl_cache_objects(cache), 0);
        assert_eq!(pl_cache_size(cache), 0);
        pl_cache_destroy(&mut cache);
        assert!(cache.is_null());

        let mut opts = pl_options_alloc(ptr::null_mut());
        assert!(!opts.is_null());
        assert!(pl_options_set_str(opts, c"tone_mapping".as_ptr(), c"bt.2390".as_ptr()));
        pl_options_reset(opts, ptr::null());
        pl_options_free(&mut opts);
        assert!(opts.is_null());

        let mut queue = pl_queue_create(ptr::null_mut());
        assert!(!queue.is_null());
        assert_eq!(pl_queue_num_frames(queue), 0);
        pl_queue_destroy(&mut queue);
        assert!(queue.is_null());

        let mut icc = pl_icc_open(ptr::null_mut(), ptr::null());
        assert!(!icc.is_null());
        pl_icc_close(&mut icc);
        assert!(icc.is_null());
    }
}

#[test]
fn tone_map_and_gamut_map_capi() {
    unsafe {
        for name in [c"clip", c"reinhard", c"hable", c"mobius", c"bt.2390", c"spline"] {
            let fn_ptr = pl_find_tone_map_function(name.as_ptr());
            assert!(!fn_ptr.is_null(), "missing {:?}", name);

            let mut params = pl_tone_map_params {
                function: fn_ptr,
                param: 0.4,
                input_scaling: 2,
                output_scaling: 2,
                lut_size: 128,
                hdr: pl_hdr_metadata::default(),
                input_min: 0.0,
                input_max: 4000.0,
                input_avg: 0.0,
                output_min: 0.0,
                output_max: 203.0,
            };
            pl_tone_map_params_infer(&mut params);
            assert!(!pl_tone_map_params_noop(&params));

            let mut lut = vec![0.0f32; 128];
            pl_tone_map_generate(lut.as_mut_ptr(), &params);
            assert!(lut[0] <= 0.01);
            assert!(lut[127] >= 0.99);

            let mid = pl_tone_map_sample(&params, 203.0);
            assert!(mid > 0.0 && mid <= 203.5);
        }

        let gm = pl_find_gamut_map_function(c"perceptual".as_ptr());
        assert!(!gm.is_null());
        let p2020 = pl_raw_primaries_get(PL_COLOR_PRIM_BT_2020);
        let p709 = pl_raw_primaries_get(PL_COLOR_PRIM_BT_709);
        let mat = pl_get_color_mapping_matrix(p2020, p709, 0);
        let mut white = [1.0f32, 1.0, 1.0];
        pl_matrix3x3_apply(&mat, &mut white);
        assert!((white[0] - 1.0).abs() < 1e-2);
        assert!((white[1] - 1.0).abs() < 1e-2);
        assert!((white[2] - 1.0).abs() < 1e-2);
    }
}

#[test]
fn dither_matrices_and_layouts() {
    unsafe {
        let mut bayer = vec![0.0f32; 64];
        pl_generate_bayer_matrix(bayer.as_mut_ptr(), 8);
        assert!(bayer.iter().all(|&v| (0.0..1.0).contains(&v)));

        let mut blue = vec![0.0f32; 32 * 32];
        pl_generate_blue_noise(blue.as_mut_ptr(), 32);
        assert!(blue.iter().all(|&v| (0.0..1.0).contains(&v)));

        let v4 = pl_var_vec4(c"color".as_ptr());
        let l140 = pl_std140_layout(4, &v4);
        assert_eq!(l140.offset, 16);
        assert_eq!(l140.size, 16);

        let l430 = pl_std430_layout(4, &v4);
        assert_eq!(l430.offset, 16);
        assert_eq!(l430.size, 16);
    }
}
