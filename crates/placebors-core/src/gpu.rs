//! GPU-ready descriptor traits and uniform layouts for future `wgpu` shader dispatch.

use crate::tonemap::ToneMapParams;

/// Logical shader stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShaderStage {
    Vertex,
    Fragment,
    Compute,
}

/// GPU buffer binding usage flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BindingKind {
    UniformBuffer,
    StorageBufferReadOnly,
    StorageBufferReadWrite,
    Texture2D,
    Sampler,
}

/// Descriptor for a single shader resource binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BindingDescriptor {
    pub binding: u32,
    pub kind: BindingKind,
    pub stage: ShaderStage,
    pub name: &'static str,
}

/// Flat std140-aligned uniform block for tone-mapping compute/fragment shaders.
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct ToneMapUniforms {
    pub src_peak_nits: f32,
    pub dst_peak_nits: f32,
    pub exposure: f32,
    pub contrast: f32,
    pub knee_adaptation: f32,
    pub knee_min: f32,
    pub knee_max: f32,
    pub knee_default: f32,
    pub method_id: u32,
    pub gamut_map_id: u32,
    pub _pad0: u32,
    pub _pad1: u32,
}

impl From<&ToneMapParams> for ToneMapUniforms {
    fn from(p: &ToneMapParams) -> Self {
        Self {
            src_peak_nits: p.src_peak_nits,
            dst_peak_nits: p.dst_peak_nits,
            exposure: p.exposure,
            contrast: p.contrast,
            knee_adaptation: p.knee_adaptation,
            knee_min: p.knee_min,
            knee_max: p.knee_max,
            knee_default: p.knee_default,
            method_id: p.method as u32,
            gamut_map_id: p.gamut_map as u32,
            _pad0: 0,
            _pad1: 0,
        }
    }
}

/// Compute workgroup dispatch descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComputeDispatch {
    pub label: &'static str,
    pub workgroups_x: u32,
    pub workgroups_y: u32,
    pub workgroups_z: u32,
}

impl ComputeDispatch {
    pub const fn for_image_2d(label: &'static str, width: u32, height: u32, tile: u32) -> Self {
        let t = if tile == 0 { 16 } else { tile };
        Self {
            label,
            workgroups_x: width.div_ceil(t),
            workgroups_y: height.div_ceil(t),
            workgroups_z: 1,
        }
    }
}

/// Static binding layout for the standard placebors tone-mapping compute shader.
pub const TONEMAP_BINDINGS: &[BindingDescriptor] = &[
    BindingDescriptor {
        binding: 0,
        kind: BindingKind::UniformBuffer,
        stage: ShaderStage::Compute,
        name: "ToneMapUniforms",
    },
    BindingDescriptor {
        binding: 1,
        kind: BindingKind::Texture2D,
        stage: ShaderStage::Compute,
        name: "src_tex",
    },
    BindingDescriptor {
        binding: 2,
        kind: BindingKind::StorageBufferReadWrite,
        stage: ShaderStage::Compute,
        name: "dst_buf",
    },
    BindingDescriptor {
        binding: 3,
        kind: BindingKind::Sampler,
        stage: ShaderStage::Compute,
        name: "lut_sampler",
    },
];

/// Abstract backend trait implemented by the CPU fallback today and `wgpu` in the future.
pub trait ShaderBackend {
    fn backend_name(&self) -> &'static str;
    fn supports_compute(&self) -> bool;
    fn max_texture_dim(&self) -> u32;
    fn dispatch_tonemap(
        &mut self,
        dispatch: ComputeDispatch,
        uniforms: &ToneMapUniforms,
        src_nits: &[f32],
        dst_out: &mut [f32],
    );
}

/// Zero-dependency pure-Rust CPU implementation of [`ShaderBackend`].
#[derive(Debug, Default)]
pub struct CpuBackend;

impl ShaderBackend for CpuBackend {
    fn backend_name(&self) -> &'static str {
        "cpu-scalar"
    }

    fn supports_compute(&self) -> bool {
        true
    }

    fn max_texture_dim(&self) -> u32 {
        16_384
    }

    fn dispatch_tonemap(
        &mut self,
        _dispatch: ComputeDispatch,
        uniforms: &ToneMapUniforms,
        src_nits: &[f32],
        dst_out: &mut [f32],
    ) {
        let params = ToneMapParams {
            src_peak_nits: uniforms.src_peak_nits,
            dst_peak_nits: uniforms.dst_peak_nits,
            exposure: uniforms.exposure,
            contrast: uniforms.contrast,
            knee_adaptation: uniforms.knee_adaptation,
            knee_min: uniforms.knee_min,
            knee_max: uniforms.knee_max,
            knee_default: uniforms.knee_default,
            ..Default::default()
        };
        crate::tonemap::tone_map_rgb_packed_fast(
            src_nits,
            dst_out,
            crate::colorimetry::Primaries::Bt2020,
            crate::colorimetry::Primaries::Bt709,
            &params,
        );
    }
}
