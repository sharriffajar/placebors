use std::process::Command;
use std::time::Instant;

use placebors_core::{
    eotf, oetf, tone_map_rgb, tone_map_rgb_packed_fast, tone_map_scalar, Primaries, ToneMapMethod,
    ToneMapParams, Transfer, PQ_MAX_NITS, SDR_REFERENCE_NITS,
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

fn extract_real_frame_rgb(path: &str, width: usize, height: usize) -> Option<Vec<u8>> {
    let out = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-i",
            path,
            "-frames:v",
            "1",
            "-vf",
            &format!("scale={}:{}", width, height),
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-",
        ])
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.len() < width * height * 3 {
        return None;
    }
    Some(out.stdout[..width * height * 3].to_vec())
}

fn run_corpus_check() {
    println!("=== Real-Corpus HDR -> SDR Highlight Rolloff ===");
    let n_ramp = 1024;
    let mut ramp = vec![0.0f32; n_ramp * 3];
    for i in 0..n_ramp {
        let nits = (i as f32 / (n_ramp - 1) as f32) * PQ_MAX_NITS;
        ramp[i * 3] = nits;
        ramp[i * 3 + 1] = nits;
        ramp[i * 3 + 2] = nits;
    }

    let mut specular = vec![0.0f32; 1024 * 3];
    for i in 0..1024 {
        let nits = if i % 16 == 0 { 10_000.0 } else { 203.0 };
        specular[i * 3] = nits;
        specular[i * 3 + 1] = nits;
        specular[i * 3 + 2] = nits;
    }

    let bars_rgb: [[f32; 3]; 7] = [
        [1000.0, 0.0, 0.0],
        [0.0, 1000.0, 0.0],
        [0.0, 0.0, 1000.0],
        [0.0, 1000.0, 1000.0],
        [1000.0, 0.0, 1000.0],
        [1000.0, 1000.0, 0.0],
        [1000.0, 1000.0, 1000.0],
    ];

    let video_path = "/root/video/rustren-showreel.mp4";
    let real_frame = extract_real_frame_rgb(video_path, 320, 180).map(|raw| {
        let mut hdr = vec![0.0f32; raw.len()];
        for (i, &b) in raw.iter().enumerate() {
            let lin = eotf(Transfer::Bt709, b as f32 / 255.0);
            // Boost SDR reel frame to synthetic 4000-nit PQ-style HDR highlights.
            hdr[i] = lin * 4000.0;
        }
        hdr
    });

    for method in ToneMapMethod::ALL {
        let params = ToneMapParams {
            method,
            src_peak_nits: 10_000.0,
            dst_peak_nits: SDR_REFERENCE_NITS,
            ..Default::default()
        };
        let mut out = vec![0.0f32; ramp.len()];
        tone_map_rgb_packed_fast(&ramp, &mut out, Primaries::Bt2020, Primaries::Bt709, &params);
        summarize_frame("ramp-10k", method, &out);

        let mut out_spec = vec![0.0f32; specular.len()];
        tone_map_rgb_packed_fast(
            &specular,
            &mut out_spec,
            Primaries::Bt2020,
            Primaries::Bt709,
            &params,
        );
        summarize_frame("spec-10k", method, &out_spec);

        let bar_peak = bars_rgb
            .iter()
            .map(|&rgb| tone_map_rgb(rgb, Primaries::Bt2020, Primaries::Bt709, &params))
            .map(|rgb| rgb[0].max(rgb[1]).max(rgb[2]))
            .fold(0.0f32, f32::max);
        let roll_203 = tone_map_scalar(203.0, &params);
        let roll_1k = tone_map_scalar(1000.0, &params);
        let roll_4k = tone_map_scalar(4000.0, &params);
        println!(
            "  [{:12}] {:8} bt2020_bar_max={:.4}  203n={:.3} 1000n={:.3} 4000n={:.3}",
            "rolloff",
            method.name(),
            bar_peak,
            roll_203,
            roll_1k,
            roll_4k
        );

        if let Some(ref hdr) = real_frame {
            let p4k = ToneMapParams {
                method,
                src_peak_nits: 4000.0,
                dst_peak_nits: SDR_REFERENCE_NITS,
                ..Default::default()
            };
            let mut out_v = vec![0.0f32; hdr.len()];
            tone_map_rgb_packed_fast(hdr, &mut out_v, Primaries::Bt2020, Primaries::Bt709, &p4k);
            summarize_frame("reel-4k-hdr", method, &out_v);
        }
    }
    if real_frame.is_none() {
        println!("  (note: could not extract frame from {})", video_path);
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

    println!("=== Throughput Benchmark: {} ({}x{}, {} iters) ===", label, width, height, iters);
    for method in ToneMapMethod::ALL {
        let params = ToneMapParams {
            method,
            src_peak_nits: 4000.0,
            dst_peak_nits: SDR_REFERENCE_NITS,
            ..Default::default()
        };
        // Warmup
        tone_map_rgb_packed_fast(&src, &mut dst, Primaries::Bt2020, Primaries::Bt709, &params);
        let t0 = Instant::now();
        for _ in 0..iters {
            tone_map_rgb_packed_fast(&src, &mut dst, Primaries::Bt2020, Primaries::Bt709, &params);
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
    println!("placebors-diff-test (flt-placebo, pure-Rust HDR engine)");
    println!();
    eotf_oetf_report();
    run_corpus_check();
    bench_resolution("1080p", 1920, 1080, 10);
    bench_resolution("4K", 3840, 2160, 4);
}
