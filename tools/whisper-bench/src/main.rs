//! Usage: whisper-bench <model.bin> <audio.wav> [language]
//! Reads 16 kHz mono 16-bit PCM WAV, runs the app's Whisper settings in a few
//! variants and prints how long each one takes. No audio or text is stored.

use std::io::Write;
use std::time::Instant;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

fn read_wav_16k_mono(path: &str) -> Vec<f32> {
    let bytes = std::fs::read(path).expect("read wav");
    assert!(&bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE", "not a WAV file");
    let mut pos = 12;
    let (mut channels, mut rate, mut bits) = (0u16, 0u32, 0u16);
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let len = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let body = &bytes[pos + 8..(pos + 8 + len).min(bytes.len())];
        if id == b"fmt " {
            channels = u16::from_le_bytes(body[2..4].try_into().unwrap());
            rate = u32::from_le_bytes(body[4..8].try_into().unwrap());
            bits = u16::from_le_bytes(body[14..16].try_into().unwrap());
        } else if id == b"data" {
            assert!(channels == 1 && rate == 16000 && bits == 16, "need 16 kHz mono 16-bit, got {channels} ch {rate} Hz {bits} bit");
            return body
                .chunks_exact(2)
                .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
                .collect();
        }
        pos += 8 + len + (len % 2);
    }
    panic!("no data chunk");
}

/// Same as the app (whisper_engine.rs).
fn short_audio_ctx(n_samples: usize) -> Option<i32> {
    let secs = n_samples as f64 / 16000.0;
    if secs >= 25.0 {
        return None;
    }
    let ctx = ((secs * 50.0).ceil() as usize + 128).clamp(384, 1500);
    if ctx >= 1500 { None } else { Some(ctx as i32) }
}

#[derive(Clone, Copy)]
struct Variant {
    name: &'static str,
    beam: bool,
    audio_ctx: bool,
    threads: Option<i32>,
    app_params: bool,
}

const VARIANTS: &[Variant] = &[
    Variant { name: "minimal greedy, 1 thread", beam: false, audio_ctx: false, threads: Some(1), app_params: false },
    Variant { name: "minimal greedy, 2 threads", beam: false, audio_ctx: false, threads: Some(2), app_params: false },
    Variant { name: "minimal greedy, default threads", beam: false, audio_ctx: false, threads: None, app_params: false },
    Variant { name: "minimal greedy, 2 threads, audio_ctx", beam: false, audio_ctx: true, threads: Some(2), app_params: false },
    Variant { name: "app params greedy, 2 threads", beam: false, audio_ctx: false, threads: Some(2), app_params: true },
    Variant { name: "app params beam2, 2 threads", beam: true, audio_ctx: false, threads: Some(2), app_params: true },
    Variant { name: "app params beam2, 2 threads, audio_ctx (beta 11 minus threads)", beam: true, audio_ctx: true, threads: Some(2), app_params: true },
    Variant { name: "beta 11 exact: app params beam2, 4 threads, audio_ctx", beam: true, audio_ctx: true, threads: Some(4), app_params: true },
    Variant { name: "beta 9 exact: app params beam2, default threads", beam: true, audio_ctx: false, threads: None, app_params: true },
];

fn run(ctx: &WhisperContext, audio: &[f32], lang: &str, v: &Variant) -> (f64, String) {
    let mut params = if v.beam {
        // Windows app setting: beam size 2
        FullParams::new(SamplingStrategy::BeamSearch { beam_size: 2, patience: 1.0 })
    } else {
        FullParams::new(SamplingStrategy::Greedy { best_of: 1 })
    };
    params.set_language(Some(lang));
    // Progress lines on stderr get CI timestamps: shows encode vs decode time.
    params.set_print_progress(std::env::var("BENCH_PROGRESS").is_ok());
    params.set_print_realtime(false);
    if v.app_params {
        params.set_translate(false);
        params.set_no_timestamps(true);
        params.set_token_timestamps(true);
        params.set_print_special(false);
        params.set_print_timestamps(false);
        params.set_suppress_blank(true);
        params.set_suppress_non_speech_tokens(true);
        params.set_temperature(0.3);
        params.set_max_initial_ts(1.0);
        params.set_entropy_thold(2.4);
        params.set_logprob_thold(-1.0);
        params.set_no_speech_thold(0.55);
        params.set_max_len(200);
        params.set_single_segment(false);
    }
    if let Some(t) = v.threads {
        params.set_n_threads(t);
    }
    if v.audio_ctx {
        if let Some(c) = short_audio_ctx(audio.len()) {
            params.set_audio_ctx(c);
        }
    }
    let start = Instant::now();
    let mut state = ctx.create_state().expect("state");
    state.full(params, audio).expect("full");
    let n = state.full_n_segments().expect("segments");
    let mut text = String::new();
    for i in 0..n {
        if let Ok(t) = state.full_get_segment_text_lossy(i) {
            text.push_str(t.trim());
            text.push(' ');
        }
    }
    (start.elapsed().as_secs_f64(), text.trim().to_string())
}

/// Child mode: whisper-bench --child <idx> <model> <wav> <lang>
fn child(idx: usize, model: &str, wav: &str, lang: &str) {
    let v = VARIANTS[idx];
    let ctx = WhisperContext::new_with_params(model, WhisperContextParameters { use_gpu: false, ..Default::default() })
        .expect("load model");
    let full = read_wav_16k_mono(wav);
    let short: Vec<f32> = full.iter().take(16000 * 7 / 2).copied().collect(); // 3.5 s, like the failed dictation
    let (secs, text) = run(&ctx, &short, lang, &v);
    println!("RESULT audio=3.5s lang={lang} variant=\"{}\" seconds={secs:.1} text=\"{}\"", v.name, text);
    std::io::stdout().flush().ok();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--child") {
        let idx: usize = args[2].parse().unwrap();
        return child(idx, &args[3], &args[4], args.get(5).map(String::as_str).unwrap_or("en"));
    }
    let model = &args[1];
    let wav = &args[2];
    let lang = args.get(3).map(String::as_str).unwrap_or("en");
    let limit: u64 = std::env::var("BENCH_LIMIT_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(120);
    let logical = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    println!("system_info: {}", whisper_rs::print_system_info());
    println!("logical cpus: {logical}, model {model}, limit {limit}s per variant");
    let max_secs: Option<f64> = std::env::var("BENCH_MAX_SECS").ok().and_then(|s| s.parse().ok());
    let mut gate_failed = false;
    let exe = std::env::current_exe().unwrap();
    let only: Option<Vec<usize>> = std::env::var("BENCH_VARIANTS").ok()
        .map(|s| s.split(',').filter_map(|x| x.trim().parse().ok()).collect());
    for idx in 0..VARIANTS.len() {
        if let Some(only) = &only {
            if !only.contains(&idx) { continue; }
        }
        println!("START variant=\"{}\"", VARIANTS[idx].name);
        let t = Instant::now();
        let mut child = std::process::Command::new(&exe)
            .args(["--child", &idx.to_string(), model, wav, lang])
            .stdout(std::process::Stdio::piped())
            .stderr(if std::env::var("BENCH_PROGRESS").is_ok() { std::process::Stdio::inherit() } else { std::process::Stdio::null() })
            .spawn()
            .expect("spawn");
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                let mut out = String::new();
                if let Some(mut so) = child.stdout.take() {
                    use std::io::Read;
                    so.read_to_string(&mut out).ok();
                }
                print!("{out}");
                if !status.success() {
                    println!("FAILED variant=\"{}\" status={status}", VARIANTS[idx].name);
                    gate_failed = true;
                }
                if let Some(max) = max_secs {
                    let secs = out.split("seconds=").nth(1)
                        .and_then(|r| r.split_whitespace().next())
                        .and_then(|v| v.parse::<f64>().ok());
                    match secs {
                        Some(v) if v <= max => println!("GATE OK {v:.1}s <= {max}s"),
                        _ => { println!("GATE FAILED (limit {max}s)"); gate_failed = true; }
                    }
                }
                break;
            }
            if t.elapsed().as_secs() >= limit {
                child.kill().ok();
                child.wait().ok();
                println!("TIMEOUT variant=\"{}\" after {limit}s (incl. model load)", VARIANTS[idx].name);
                gate_failed = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        std::io::stdout().flush().ok();
    }
    if max_secs.is_some() && gate_failed {
        std::process::exit(1);
    }
}
