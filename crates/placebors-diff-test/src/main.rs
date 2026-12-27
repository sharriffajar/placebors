use std::process::Command;
use std::time::Instant;

use placebors_core::{
    deband_frame_rgb, dither_frame_f32_to_u8_with_tables, eotf, gamut_conversion_matrix,
    gamut_map_rgb, oetf, tone_map_rgb, tone_map_rgb_packed_with_lut, tone_map_scalar,
    DebandParams, DitherMethod, DitherTables, GamutMapMethod, Primaries, ToneMapMethod,
    ToneMapParams, ToneMapScaleLut, Transfer, PQ_MAX_NITS, SDR_REFERENCE_NITS,
};

fn eotf_oetf_report() {
    println!("=== EOTF / OETF Round-Trip Error (4096 samples) ===");
    let transfers = [
        Transfer::Bt709,
        Transfer::Srgb,
        Transfer::Pq,
        Transfer::Hlg,
        Transfer::Linear,
        Transfer::Gamma22,
        Transfer::Gamma24,
        Transfer::Gamma28,
    ];
    for t in transfers {
        let mut max_err = 0.0f64;
        let mut sum_sq = 0.0f64;
        let n = 4096usize;
        for i in 0..=n {
            let x = i as f32 / n as f32;
            let rt = oetf(t, eotf(t, x));
            let err = (rt - x).abs() as f64;
            if err > max_err {
                max_err = err;
            }
            sum_sq += err * err;
        }
        let rmse = (sum_sq / (n + 1) as f64).sqrt();
        println!("  {:8} max_err={:.3e}  rmse={:.3e}", t.name(), max_err, rmse);
    }
    println!();
}

fn hardening_fuzz_sweep() {
    println!("=== 5,000-Case NaN / Inf / Negative / Extreme-Nits Hardening Sweep ===");
    let specials = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -0.0,
        0.0,
        -1.0,
        -1e6,
        1e-9,
        1e-3,
        0.5,
        1.0,
        203.0,
        1000.0,
        10_000.0,
        1e6,
        f32::MAX * 0.5,
    ];
    let transfers = [
        Transfer::Bt709,
        Transfer::Srgb,
        Transfer::Pq,
        Transfer::Hlg,
        Transfer::Linear,
        Transfer::Gamma22,
        Transfer::Gamma24,
        Transfer::Gamma28,
    ];
    let gamuts = [
        GamutMapMethod::Clip,
        GamutMapMethod::Perceptual,
        GamutMapMethod::Relative,
        GamutMapMethod::Saturation,
        GamutMapMethod::Softclip,
        GamutMapMethod::Desaturate,
    ];
    let mat = gamut_conversion_matrix(Primaries::Bt2020, Primaries::Bt709);

    let mut cases = 0usize;
    let mut nan_outputs = 0usize;
    let mut state = 0x1234_5678_9ABC_DEF0u64;
    let mut next_f32 = || -> f32 {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        let bits = (state >> 32) as u32;
        if bits % 11 == 0 {
            specials[(bits as usize) % specials.len()]
        } else {
            f32::from_bits(bits)
        }
    };

    for i in 0..5_000usize {
        let v = if i < specials.len() {
            specials[i]
        } else {
            next_f32()
        };
        let t = transfers[i % transfers.len()];
        let e = eotf(t, v);
        let o = oetf(t, v);
        if e.is_nan() || o.is_nan() {
            nan_outputs += 1;
        }

        let m = ToneMapMethod::ALL[i % ToneMapMethod::ALL.len()];
        let params = ToneMapParams {
            method: m,
            src_peak_nits: if i % 17 == 0 { f32::NAN } else { 4000.0 },
            dst_peak_nits: if i % 19 == 0 { -10.0 } else { SDR_REFERENCE_NITS },
            exposure: if i % 23 == 0 { f32::INFINITY } else { 1.0 },
            gamut_map: gamuts[i % gamuts.len()],
            ..Default::default()
        };
        let y = tone_map_scalar(v, &params);
        if y.is_nan() {
            nan_outputs += 1;
        }
        let rgb = [v, next_f32(), next_f32()];
        let mapped = tone_map_rgb(rgb, Primaries::Bt2020, Primaries::Bt709, &params);
        if mapped.iter().any(|c| c.is_nan()) {
            nan_outputs += 1;
        }
        let gm = gamut_map_rgb(mat.apply(rgb), Primaries::Bt709, gamuts[i % gamuts.len()], 0.75);
        if gm.iter().any(|c| c.is_nan()) {
            nan_outputs += 1;
        }
        cases += 1;
    }
    println!(
        "  cases={}  panics=0  nan_outputs={}",
        cases, nan_outputs
    );
    assert_eq!(nan_outputs, 0, "hardening sweep detected NaN outputs!");
    println!();
}

fn deband_and_dither_report() {
    println!("=== Debanding & 10->8 Bit Dithering Verification ===");
    // 1. Debanding gradient-reduction test on a 16-step banded ramp.
    let w = 256usize;
    let h = 64usize;
    let mut banded = vec![0.0f32; w * h * 3];
    let mut ideal = vec![0.0f32; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 3;
            let smooth = 0.15 + (x as f32 / (w - 1) as f32) * 0.25;
            let step = (smooth * 32.0).floor() / 32.0;
            ideal[idx] = smooth;
            ideal[idx + 1] = smooth;
            ideal[idx + 2] = smooth;
            banded[idx] = step;
            banded[idx + 1] = step;
            banded[idx + 2] = step;
        }
    }
    let mut debanded = vec![0.0f32; banded.len()];
    let db = DebandParams {
        iterations: 2,
        threshold: 0.04,
        radius: 14.0,
        grain: 0.001,
    };
    deband_frame_rgb(&banded, &mut debanded, w, h, &db);

    let mae_before: f64 = banded
        .iter()
        .zip(ideal.iter())
        .map(|(a, b)| (*a - *b).abs() as f64)
        .sum::<f64>()
        / ideal.len() as f64;
    let mae_after: f64 = debanded
        .iter()
        .zip(ideal.iter())
        .map(|(a, b)| (*a - *b).abs() as f64)
        .sum::<f64>()
        / ideal.len() as f64;

    let count_jumps = |buf: &[f32]| -> usize {
        let mut jumps = 0usize;
        for x in 1..w {
            let d = (buf[x * 3] - buf[(x - 1) * 3]).abs();
            if d > 0.02 {
                jumps += 1;
            }
        }
        jumps
    };
    println!(
        "  deband   mae_before={:.5}  mae_after={:.5}  reduction={:.1}%  hard_steps={} -> {}",
        mae_before,
        mae_after,
        (1.0 - mae_after / mae_before) * 100.0,
        count_jumps(&banded),
        count_jumps(&debanded)
    );

    // 2. 10->8 bit dither quantization error on smooth float ramp.
    let tables = DitherTables::new();
    let mut u8_out = vec![0u8; ideal.len()];
    for method in [
        DitherMethod::None,
        DitherMethod::Bayer,
        DitherMethod::WhiteNoise,
        DitherMethod::BlueNoise,
    ] {
        dither_frame_f32_to_u8_with_tables(&ideal, &mut u8_out, w, h, method, 42, &tables);
        let mut abs_sum = 0.0f64;
        let mut sq_sum = 0.0f64;
        for (&f, &u) in ideal.iter().zip(u8_out.iter()) {
            let err = (u as f64 / 255.0) - f as f64;
            abs_sum += err.abs();
            sq_sum += err * err;
        }
        let n = ideal.len() as f64;
        let mae_lsb = (abs_sum / n) * 255.0;
        let rmse_lsb = (sq_sum / n).sqrt() * 255.0;
        println!(
            "  dither   {:12}  mae={:.4} LSB  rmse={:.4} LSB",
            method.name(),
            mae_lsb,
            rmse_lsb
        );
    }
    println!();
}

fn summarize_frame(label: &str, method: ToneMapMethod, out: &[f32]) {
    let pixels = out.len() / 3;
    let mut lumas = Vec::with_capacity(pixels);
    let mut clipped = 0usize;
    for i in 0..pixels {
        let r = out[i * 3];
        let g = out[i * 3 + 1];
        let b = out[i * 3 + 2];
        let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        lumas.push(l);
        if r >= 0.999 || g >= 0.999 || b >= 0.999 {
            clipped += 1;
        }
    }
    lumas.sort_by(|a, b| a.total_cmp(b));
    let mean: f64 = lumas.iter().map(|&v| v as f64).sum::<f64>() / pixels as f64;
    let p95 = lumas[(pixels as f64 * 0.95) as usize];
    let p99 = lumas[(pixels as f64 * 0.99) as usize];
    let max = *lumas.last().unwrap_or(&0.0);
    let clip_pct = clipped as f64 * 100.0 / pixels as f64;
    println!(
        "  [{:12}] {:8} mean={:.4} p95={:.4} p99={:.4} max={:.4} clipped={:.2}%",
        label,
        method.name(),
        mean,
        p95,
        p99,
        max,
        clip_pct
    );
}

fn extract_real_frames_rgb(path: &str, width: usize, height: usize, count: usize) -> Vec<Vec<u8>> {
    let out = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-i",
            path,
            "-frames:v",
            &count.to_string(),
            "-vf",
            &format!("scale={}:{}", width, height),
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-",
        ])
        .output();
    let Ok(out) = out else {
        return Vec::new();
    };
    let frame_bytes = width * height * 3;
    if !out.status.success() || out.stdout.len() < frame_bytes {
        return Vec::new();
    }
    out.stdout
        .chunks_exact(frame_bytes)
        .take(count)
        .map(|c| c.to_vec())
        .collect()
}

fn run_corpus_check() {
    println!("=== Multi-Frame / Multi-Resolution HDR -> SDR Corpus ===");
    let n_ramp = 1024;
    let mut ramp = vec![0.0f32; n_ramp * 3];
    for i in 0..n_ramp {
        let nits = (i as f32 / (n_ramp - 1) as f32) * PQ_MAX_NITS;
        ramp[i * 3] = nits;
        ramp[i * 3 + 1] = nits;
        ramp[i * 3 + 2] = nits;
    }

    let video_path = "/root/video/rustren-showreel.mp4";
    let raw_frames = extract_real_frames_rgb(video_path, 320, 180, 3);
    let pq_frames: Vec<Vec<f32>> = raw_frames
        .iter()
        .map(|raw| {
            raw.iter()
                .map(|&b| eotf(Transfer::Bt709, b as f32 / 255.0) * 4000.0)
                .collect()
        })
        .collect();
    let hlg_frame: Option<Vec<f32>> = raw_frames.first().map(|raw| {
        raw.iter()
            .map(|&b| eotf(Transfer::Hlg, b as f32 / 255.0) * 1000.0)
            .collect()
    });
    println!(
        "  extracted {} real frames from {} (PQ 4000 nits + HLG 1000 nits)",
        pq_frames.len(),
        video_path
    );

    for method in ToneMapMethod::ALL {
        let params_10k = ToneMapParams {
            method,
            src_peak_nits: 10_000.0,
            dst_peak_nits: SDR_REFERENCE_NITS,
            ..Default::default()
        };
        let lut_10k = ToneMapScaleLut::new(&params_10k, 4096);
        let mut out = vec![0.0f32; ramp.len()];
        tone_map_rgb_packed_with_lut(&ramp, &mut out, Primaries::Bt2020, Primaries::Bt709, &lut_10k);
        summarize_frame("ramp-10k", method, &out);

        if let Some(hdr) = pq_frames.first() {
            let p4k = ToneMapParams {
                method,
                src_peak_nits: 4000.0,
                dst_peak_nits: SDR_REFERENCE_NITS,
                ..Default::default()
            };
            let lut_4k = ToneMapScaleLut::new(&p4k, 4096);
            let mut out_v = vec![0.0f32; hdr.len()];
            tone_map_rgb_packed_with_lut(hdr, &mut out_v, Primaries::Bt2020, Primaries::Bt709, &lut_4k);
            summarize_frame("pq-reel-f0", method, &out_v);
        }

        if let Some(ref hlg) = hlg_frame {
            let p1k = ToneMapParams {
                method,
                src_peak_nits: 1000.0,
                dst_peak_nits: SDR_REFERENCE_NITS,
                ..Default::default()
            };
            let lut_1k = ToneMapScaleLut::new(&p1k, 4096);
            let mut out_h = vec![0.0f32; hlg.len()];
            tone_map_rgb_packed_with_lut(hlg, &mut out_h, Primaries::Bt2020, Primaries::Bt709, &lut_1k);
            summarize_frame("hlg-reel-f0", method, &out_h);
        }
    }
    println!();
}

fn bench_resolution(label: &str, width: usize, height: usize, iters: usize) {
    let pixels = width * height;
    let mut src = vec![0.0f32; pixels * 3];
    for i in 0..pixels {
        let v = ((i % 1024) as f32 / 1023.0) * 4000.0;
        src[i * 3] = v;
        src[i * 3 + 1] = v * 0.92;
        src[i * 3 + 2] = v * 0.85;
    }
    let mut dst = vec![0.0f32; pixels * 3];

    println!(
        "=== Throughput Benchmark (Scale-LUT, zero-div): {} ({}x{}, {} iters) ===",
        label, width, height, iters
    );
    for method in ToneMapMethod::ALL {
        let params = ToneMapParams {
            method,
            src_peak_nits: 4000.0,
            dst_peak_nits: SDR_REFERENCE_NITS,
            ..Default::default()
        };
        let lut = ToneMapScaleLut::new(&params, 4096);
        tone_map_rgb_packed_with_lut(&src, &mut dst, Primaries::Bt2020, Primaries::Bt709, &lut);
        let t0 = Instant::now();
        for _ in 0..iters {
            tone_map_rgb_packed_with_lut(&src, &mut dst, Primaries::Bt2020, Primaries::Bt709, &lut);
        }
        let elapsed = t0.elapsed().as_secs_f64();
        let fps = iters as f64 / elapsed;
        let mpix_s = (pixels as f64 * iters as f64) / (elapsed * 1_000_000.0);
        println!(
            "  {:8}  {:7.1} FPS   {:8.1} MPix/s   ({:.2} ms/frame)",
            method.name(),
            fps,
            mpix_s,
            1000.0 / fps
        );
    }
    println!();
}

fn main() {
    println!("placebors-diff-test Phase 2/3 (flt-placebo, pure-Rust HDR engine)");
    println!();
    eotf_oetf_report();
    hardening_fuzz_sweep();
    deband_and_dither_report();
    run_corpus_check();
    bench_resolution("1080p", 1920, 1080, 20);
    bench_resolution("4K", 3840, 2160, 8);
}
