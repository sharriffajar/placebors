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

### Tone-Mapping Throughput (`chunks_exact(3)` + 2048-entry LUT)

| Operator | 1080p FPS | 1080p MPix/s | 4K FPS | 4K MPix/s |
|---|---:|---:|---:|---:|
| `clip` | 22.6 | 47.0 | 5.8 | 48.1 |
| `reinhard` | 22.3 | 46.3 | 5.7 | 46.9 |
| `hable` | 23.4 | 48.5 | 5.7 | 47.1 |
| `mobius` | 23.8 | 49.3 | 6.1 | 50.4 |
| `bt2390` | 21.0 | 43.6 | 5.6 | 46.1 |
| `spline` | 20.2 | 41.8 | 5.9 | 49.2 |

## Quickstart

```bash
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace --release
cargo run --release -p placebors-diff-test
cargo build -p placebors-web --target wasm32-unknown-unknown --release
```
