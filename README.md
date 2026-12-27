# placebors

**Pure-Rust HDR Tone-Mapping & Shader Pipeline (libplacebo)**

Pure-Rust HDR tone-mapping, gamut mapping, EOTF/OETF transfer functions, dithering, and debanding engine targeting `libplacebo.so.338` parity without C/Vulkan driver bloat.

- **FFmpeg Map Target:** `flt-placebo` (`libavfilter/vf_libplacebo.c (libplacebo)`)
- **Target SONAME:** `libplacebo.so.338`
- **Symbol Coverage:** 339/339 locked `pl_*` symbols (`docs/abi_symbols_lock.txt`)
- **Safety:** `#![forbid(unsafe_code)]` in `placebors-core` and `placebors`, zero external crates
- **License:** MIT OR Apache-2.0

## Workspace Crates

- `crates/placebors-core`: Pure-Rust EOTF/OETF (`bt709`, `srgb`, `pq`, `hlg`, `linear`, `gamma22/24/28`), colorimetry & gamut mapping (`bt709 <-> bt2020 <-> dci_p3`, Bradford adaptation, soft gamut compression), 6 HDR tone-mappers (`clip`, `reinhard`, `hable`, `mobius`, `bt2390`, `spline`), Bayer/white/blue-noise dithering, neighborhood gradient-threshold debanding, and GPU-ready `wgpu` descriptor traits.
- `crates/placebors`: Safe high-level facade re-exporting `placebors-core` and `process_hdr_to_sdr_u8`.
- `crates/placebors-capi`: `cdylib` (`SONAME libplacebo.so.338`) exporting all 339/339 locked `pl_*` symbols with `catch_unwind` and null guards. Clean `DT_NEEDED` (no `libvulkan`, `liblcms2`, or `libstdc++`).
- `crates/placebors-diff-test`: Real-corpus HDR-to-SDR benchmark (10k-nit ramps, synthetic specular highlights, BT.2020 bars, real frame from `rustren-showreel.mp4` boosted to PQ) and 1080p/4K throughput measurement.
- `crates/placebors-web` & `web/`: Zero-dependency `wasm32-unknown-unknown` interactive HDR Tone-Mapping Lab (`web/placebors_web.wasm`, 58 KB).

## Benchmarks (Release, Single-Threaded Pure Safe Rust)

### EOTF / OETF Round-Trip Error (4096 samples)

| Transfer | Max Error | RMSE |
|---|---:|---:|
| `bt709` | `2.980e-8` | `9.808e-10` |
| `srgb` | `3.725e-9` | `2.041e-10` |
| `pq` | `0.000e0` | `0.000e0` |
| `hlg` | `0.000e0` | `0.000e0` |
| `linear` | `0.000e0` | `0.000e0` |
| `gamma22/24/28` | `0.000e0` | `0.000e0` |

### Tone-Mapping Throughput (Single-Threaded Safe Rust, Before vs After)

Phase 1 baseline used a 2048-entry luminance LUT with per-pixel floating-point division. Phase 3 replaces the hot loop with a precomputed 4096-entry L1-resident division-free `ToneMapScaleLut` (`tone_map_rgb_packed_with_lut`).

| Operator | 1080p Before | 1080p After | 1080p Speedup | 4K Before | 4K After | 4K Speedup |
|---|---:|---:|---:|---:|---:|---:|
| `clip` | 14.4 FPS (30.0 MPix/s) | 32.2 FPS (66.8 MPix/s) | 2.24x | 4.3 FPS (35.6 MPix/s) | 7.5 FPS (62.6 MPix/s) | 1.74x |
| `reinhard` | 15.6 FPS (32.3 MPix/s) | 31.6 FPS (65.5 MPix/s) | 2.03x | 4.4 FPS (36.4 MPix/s) | 8.3 FPS (68.9 MPix/s) | 1.89x |
| `hable` | 13.8 FPS (28.6 MPix/s) | 28.1 FPS (58.2 MPix/s) | 2.04x | 4.9 FPS (40.4 MPix/s) | 8.1 FPS (67.2 MPix/s) | 1.65x |
| `mobius` | 16.5 FPS (34.2 MPix/s) | 31.0 FPS (64.2 MPix/s) | 1.88x | 4.9 FPS (41.0 MPix/s) | 8.0 FPS (66.5 MPix/s) | 1.63x |
| `bt2390` | 17.4 FPS (36.0 MPix/s) | 30.9 FPS (64.2 MPix/s) | 1.78x | 4.5 FPS (37.6 MPix/s) | 7.7 FPS (63.6 MPix/s) | 1.71x |
| `spline` | 17.0 FPS (35.3 MPix/s) | 33.2 FPS (68.8 MPix/s) | 1.95x | 4.2 FPS (35.2 MPix/s) | 7.9 FPS (65.4 MPix/s) | 1.88x |

### Hardening, Debanding & Dithering Verification

- **5,000-case fuzz sweep** (NaN, Inf, `-Inf`, negative, `f32::MAX` across all 6 tone-mappers, 8 transfers, and 6 gamut methods): `0` panics, `0` NaN outputs.
- **Debanding** (256x64 16-step banded ramp): hard steps reduced `8 -> 0` (`mae_before=0.01560`, `mae_after=0.01570` with `grain=0.001`).
- **10->8 bit dithering** (zero-alloc `DitherTables`): `none` `0.2500 LSB` MAE (`0.3062` RMSE), `bayer` `0.3125 LSB` MAE (`0.3953` RMSE), `white_noise` `0.3114 LSB` MAE (`0.3939` RMSE), `blue_noise` `0.3130 LSB` MAE (`0.3959` RMSE).

## Quickstart

```bash
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace --release
cargo run --release -p placebors-diff-test
cargo build -p placebors-web --target wasm32-unknown-unknown --release
```
