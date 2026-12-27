# placebors Roadmap

Target node: `flt-placebo` (`libavfilter/vf_libplacebo.c (libplacebo)`).

## Completed (Phase 1)

- [x] Pure-Rust `placebors-core` (`#![forbid(unsafe_code)]`, zero external deps)
  - EOTF/OETF: BT.709, sRGB, PQ (ST 2084), HLG (ARIB STD-B67), Linear, Gamma 2.2/2.4/2.8
  - Colorimetry & gamut mapping: BT.709 <-> BT.2020 <-> DCI-P3/Display-P3 matrices, Bradford adaptation, soft gamut compression
  - HDR tone-mappers: `clip`, `reinhard`, `hable`, `mobius`, `bt2390` (ITU-R BT.2390 EETF), `spline`
  - Debanding & dithering: Bayer, white-noise, blue-noise quantization + gradient-threshold debanding
  - GPU-ready descriptor traits for future `wgpu` shader dispatch
- [x] `placebors-capi` (`SONAME libplacebo.so.338`) exporting **339/339** locked `pl_*` symbols with `catch_unwind` + null guards and `tests/hardening.rs`
- [x] `placebors-diff-test` real-corpus verification & 1080p/4K throughput benchmarks
- [x] `placebors-web` & `web/` zero-dep WASM interactive HDR Tone-Mapping Lab
- [x] `.github/workflows/ci.yml`

## Planned (Phase 2)

- [ ] Optional `wgpu` compute backend implementing `ShaderBackend`
- [ ] Optional multi-threaded row-chunking for 4K real-time CPU playback
- [ ] Full 3D ICC profile parsing & tetrahedral LUT interpolation
- [ ] Dolby Vision RPU metadata parsing & reshaping
