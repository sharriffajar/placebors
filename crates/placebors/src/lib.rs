#![forbid(unsafe_code)]
//! Public safe facade for `placebors`.

pub use placebors_core::*;

/// High-level HDR-to-SDR color pipeline configuration.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PipelineConfig {
    pub src_primaries: Primaries,
    pub dst_primaries: Primaries,
    pub src_transfer: Transfer,
    pub dst_transfer: Transfer,
    pub tone_map: ToneMapParams,
    pub deband: Option<DebandParams>,
    pub dither: DitherMethod,
}

impl Default for PipelineConfig {
    fn default() -> Self {
        Self {
            src_primaries: Primaries::Bt2020,
            dst_primaries: Primaries::Bt709,
            src_transfer: Transfer::Pq,
            dst_transfer: Transfer::Bt709,
            tone_map: ToneMapParams::default(),
            deband: None,
            dither: DitherMethod::BlueNoise,
        }
    }
}

/// Processes a packed RGB f32 HDR frame (encoded in `src_transfer`) to 8-bit SDR RGB.
pub fn process_hdr_to_sdr_u8(
    src_encoded: &[f32],
    dst_u8: &mut [u8],
    width: usize,
    height: usize,
    config: &PipelineConfig,
    frame_seed: u32,
) {
    let pixels = width * height;
    assert!(src_encoded.len() >= pixels * 3);
    assert!(dst_u8.len() >= pixels * 3);

    let mut lin_nits = vec![0.0f32; pixels * 3];
    for (s, d) in src_encoded[..pixels * 3].iter().zip(lin_nits.iter_mut()) {
        *d = eotf_nits(config.src_transfer, *s, config.tone_map.src_peak_nits);
    }

    let mut mapped = vec![0.0f32; pixels * 3];
    tone_map_rgb_packed_fast(
        &lin_nits,
        &mut mapped,
        config.src_primaries,
        config.dst_primaries,
        &config.tone_map,
    );
    apply_oetf_slice(config.dst_transfer, &mut mapped);

    let final_rgb = if let Some(ref db) = config.deband {
        let mut debanded = vec![0.0f32; pixels * 3];
        deband_frame_rgb(&mapped, &mut debanded, width, height, db);
        debanded
    } else {
        mapped
    };

    let tables = DitherTables::new();
    dither_frame_f32_to_u8_with_tables(&final_rgb, dst_u8, width, height, config.dither, frame_seed, &tables);
}
