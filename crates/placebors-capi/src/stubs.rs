//! Clean safe stubs for GPU backend symbols (Vulkan, OpenGL, swapchain, renderer, shaders, etc.).
//! All stubs guard against null pointers and return proper failure/default values.

use std::ffi::{c_char, c_int, c_void};

macro_rules! stub_null {
    ($($name:ident),* $(,)?) => {
        $(
            #[no_mangle]
            pub extern "C" fn $name(_a: *const c_void) -> *mut c_void {
                std::ptr::null_mut()
            }
        )*
    };
}

macro_rules! stub_void {
    ($($name:ident),* $(,)?) => {
        $(
            #[no_mangle]
            pub extern "C" fn $name(_a: *mut c_void) {}
        )*
    };
}

macro_rules! stub_false {
    ($($name:ident),* $(,)?) => {
        $(
            #[no_mangle]
            pub extern "C" fn $name(_a: *const c_void) -> bool {
                false
            }
        )*
    };
}

macro_rules! stub_zero {
    ($($name:ident),* $(,)?) => {
        $(
            #[no_mangle]
            pub extern "C" fn $name(_a: *const c_void) -> c_int {
                0
            }
        )*
    };
}

macro_rules! stub_u64_zero {
    ($($name:ident),* $(,)?) => {
        $(
            #[no_mangle]
            pub extern "C" fn $name(_a: *const c_void) -> u64 {
                0
            }
        )*
    };
}

macro_rules! stub_empty_cstr {
    ($($name:ident),* $(,)?) => {
        $(
            #[no_mangle]
            pub extern "C" fn $name(_a: c_int) -> *const c_char {
                c"".as_ptr()
            }
        )*
    };
}

// Buffer stubs
stub_null!(pl_buf_create, pl_buf_dummy_data);
stub_void!(pl_buf_copy, pl_buf_destroy, pl_buf_write);
stub_false!(pl_buf_export, pl_buf_read, pl_buf_recreate);
stub_zero!(pl_buf_poll);

// Descriptor & dispatch stubs
stub_empty_cstr!(pl_desc_access_glsl_name);
stub_zero!(pl_desc_namespace);
stub_null!(pl_dispatch_begin, pl_dispatch_create);
stub_void!(
    pl_dispatch_abort,
    pl_dispatch_callback,
    pl_dispatch_destroy,
    pl_dispatch_reset_frame,
);
stub_false!(
    pl_dispatch_compute,
    pl_dispatch_finish,
    pl_dispatch_vertex,
);
stub_u64_zero!(pl_dispatch_save);
stub_void!(pl_dispatch_load);

// Error diffusion & filter stubs
stub_zero!(pl_error_diffusion_shmem_req);
stub_null!(
    pl_find_error_diffusion_kernel,
    pl_find_filter_config,
    pl_find_filter_function,
    pl_find_filter_function_preset,
    pl_find_filter_preset,
    pl_filter_generate,
);
stub_void!(pl_filter_free);
stub_false!(pl_filter_config_eq, pl_filter_function_eq);

#[no_mangle]
pub extern "C" fn pl_filter_sample(_f: *const c_void, _x: f64) -> f64 {
    0.0
}

// Format stubs
stub_null!(pl_find_fmt, pl_find_fourcc, pl_find_named_fmt, pl_find_vertex_fmt);
stub_false!(pl_fmt_has_modifier, pl_fmt_is_float, pl_fmt_is_ordered);

// Frame stubs
stub_void!(
    pl_frame_clear_rgba,
    pl_frame_from_swapchain,
    pl_frame_set_chroma_location,
    pl_frames_infer,
    pl_frames_infer_mix,
);
stub_false!(pl_frame_is_cropped);
stub_null!(pl_frame_mix_current, pl_frame_mix_nearest);

// GPU stubs
stub_null!(pl_gpu_dummy_create);
stub_void!(pl_gpu_dummy_destroy, pl_gpu_finish, pl_gpu_flush, pl_gpu_set_cache);
stub_false!(pl_gpu_is_failed);

// HDR detection / DOVI stubs
stub_false!(pl_get_detected_hdr_metadata, pl_get_detected_peak, pl_needs_film_grain);
stub_void!(pl_hdr_metadata_from_dovi_rpu, pl_reset_detected_peak);

// LUT / MPV user shader stubs
stub_void!(pl_lut_free, pl_mpv_user_shader_destroy);
stub_null!(pl_lut_parse_cube, pl_mpv_user_shader_parse);

// OpenGL stubs
stub_null!(
    pl_opengl_create,
    pl_opengl_create_swapchain,
    pl_opengl_get,
    pl_opengl_wrap,
);
stub_void!(pl_opengl_destroy, pl_opengl_swapchain_update_fb);
stub_false!(pl_opengl_unwrap);

// Pass & plane stubs
stub_null!(pl_pass_create, pl_plane_find_fmt);
stub_void!(pl_pass_destroy, pl_pass_run);
stub_false!(pl_plane_data_align, pl_recreate_plane, pl_upload_plane);
stub_void!(pl_plane_data_from_comps, pl_plane_data_from_mask);

// Renderer stubs
stub_null!(pl_renderer_create, pl_renderer_get_hdr_metadata);
stub_void!(
    pl_renderer_destroy,
    pl_renderer_flush_cache,
    pl_renderer_load,
    pl_renderer_reset_errors,
);
stub_false!(pl_render_image, pl_render_image_mix);
stub_zero!(pl_renderer_get_errors);
stub_u64_zero!(pl_renderer_save);

// Shader stubs
stub_null!(
    pl_shader_alloc,
    pl_shader_finalize,
    pl_shader_info_ref,
);
stub_void!(
    pl_shader_color_map,
    pl_shader_color_map_ex,
    pl_shader_cone_distort,
    pl_shader_custom,
    pl_shader_custom_lut,
    pl_shader_deband,
    pl_shader_decode_color,
    pl_shader_deinterlace,
    pl_shader_delinearize,
    pl_shader_detect_peak,
    pl_shader_distort,
    pl_shader_dither,
    pl_shader_dovi_reshape,
    pl_shader_encode_color,
    pl_shader_error_diffusion,
    pl_shader_extract_features,
    pl_shader_film_grain,
    pl_shader_free,
    pl_shader_info_deref,
    pl_shader_linearize,
    pl_shader_obj_destroy,
    pl_shader_reset,
    pl_shader_sample_bicubic,
    pl_shader_sample_bilinear,
    pl_shader_sample_direct,
    pl_shader_sample_gaussian,
    pl_shader_sample_hermite,
    pl_shader_sample_nearest,
    pl_shader_sample_ortho2,
    pl_shader_sample_oversample,
    pl_shader_sample_polar,
    pl_shader_set_alpha,
    pl_shader_sigmoidize,
    pl_shader_unsigmoidize,
);
stub_false!(pl_shader_is_compute, pl_shader_is_failed, pl_shader_output_size);

// Swapchain stubs
stub_void!(
    pl_swapchain_colorspace_hint,
    pl_swapchain_destroy,
    pl_swapchain_swap_buffers,
);
stub_zero!(pl_swapchain_latency);
stub_false!(
    pl_swapchain_resize,
    pl_swapchain_start_frame,
    pl_swapchain_submit_frame,
);

// Sync / Timer / Texture stubs
stub_null!(
    pl_sync_create,
    pl_timer_create,
    pl_tex_create,
    pl_tex_dummy_create,
    pl_tex_dummy_data,
);
stub_void!(
    pl_sync_destroy,
    pl_timer_destroy,
    pl_tex_blit,
    pl_tex_clear,
    pl_tex_clear_ex,
    pl_tex_destroy,
    pl_tex_invalidate,
);
stub_u64_zero!(pl_timer_query);
stub_false!(
    pl_tex_download,
    pl_tex_export,
    pl_tex_recreate,
    pl_tex_upload,
);
stub_zero!(pl_tex_poll);

// Vulkan stubs
stub_null!(
    pl_vk_inst_create,
    pl_vulkan_choose_device,
    pl_vulkan_create,
    pl_vulkan_create_swapchain,
    pl_vulkan_get,
    pl_vulkan_hold_raw,
    pl_vulkan_import,
    pl_vulkan_sem_create,
    pl_vulkan_wrap,
);
stub_void!(
    pl_vk_inst_destroy,
    pl_vulkan_destroy,
    pl_vulkan_release,
    pl_vulkan_release_ex,
    pl_vulkan_sem_destroy,
);
stub_false!(
    pl_vulkan_hold,
    pl_vulkan_hold_ex,
    pl_vulkan_swapchain_suboptimal,
    pl_vulkan_unwrap,
);
