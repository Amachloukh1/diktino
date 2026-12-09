//! Speaker labels ("Sprecher 1", "Sprecher 2", …) for meeting transcripts.
//!
//! Runs on the CPU after a meeting transcript has been saved and before the
//! recording is deleted:
//!
//! 1. decode the meeting recording to 16 kHz mono,
//! 2. compute one voice embedding per transcript segment (CAM++ from
//!    3D-Speaker, ONNX, Apache-2.0) from 80-dim Kaldi filterbank features,
//! 3. group the embeddings with agglomerative clustering (cosine similarity),
//! 4. number the groups in order of first appearance and store the label in
//!    `transcripts.speaker`.
//!
//! The names are neutral on purpose: nothing about a person is stored, only
//! which segments sound like the same voice. Without the model file (e.g. a
//! dev build) the step is skipped and transcripts stay unlabelled.

use anyhow::{anyhow, Context, Result};
use ndarray::Array3;
use ort::execution_providers::CPUExecutionProvider;
use ort::inputs;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::TensorRef;
use realfft::RealFftPlanner;
use sqlx::SqlitePool;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, Runtime};

pub const MODEL_FILE: &str = "campplus.onnx";
pub const MODEL_DIR: &str = "speaker";
/// Event emitted after labels were written: `{ meeting_id, speakers }`.
pub const SPEAKERS_UPDATED_EVENT: &str = "speakers-updated";

const SAMPLE_RATE: usize = 16_000;
/// Segments shorter than this carry too little voice for a stable embedding;
/// they take the label of the nearest segment in time instead.
const MIN_EMBED_SECONDS: f64 = 1.0;
/// Long segments are cut to their middle part to bound the CPU time.
const MAX_EMBED_SECONDS: f64 = 20.0;
/// Two groups are merged while their centroids are at least this similar.
/// Calibrated on real meeting audio: the same voice scores 0.85 and more on
/// longer speech, while two similar voices in a Zoom call reached 0.5 to 0.6.
pub const MERGE_THRESHOLD: f32 = 0.6;
/// A group with less speech than this is folded into its most similar group
/// (a cough or a single word should not become a new "Sprecher").
const MIN_SPEAKER_SECONDS: f64 = 3.0;

pub fn speaker_label(index: usize) -> String {
    format!("Sprecher {}", index + 1)
}

// ---------------------------------------------------------------------------
// Features: Kaldi-compatible log mel filterbank (80 bins, 25 ms / 10 ms,
// povey window, pre-emphasis 0.97, DC removal, snip_edges, no dither).
// ---------------------------------------------------------------------------

const FRAME_LEN: usize = 400;
const FRAME_SHIFT: usize = 160;
const FFT_LEN: usize = 512;
const NUM_MEL: usize = 80;
const LOW_FREQ: f64 = 20.0;

fn mel_scale(freq: f64) -> f64 {
    1127.0 * (1.0 + freq / 700.0).ln()
}

/// Triangular mel filters over FFT bins 0..FFT_LEN/2 (Kaldi `MelBanks`).
fn mel_banks() -> Vec<(usize, Vec<f32>)> {
    let num_fft_bins = FFT_LEN / 2;
    let nyquist = SAMPLE_RATE as f64 / 2.0;
    let bin_width = SAMPLE_RATE as f64 / FFT_LEN as f64;
    let mel_low = mel_scale(LOW_FREQ);
    let mel_high = mel_scale(nyquist);
    let delta = (mel_high - mel_low) / (NUM_MEL as f64 + 1.0);
    (0..NUM_MEL)
        .map(|b| {
            let left = mel_low + b as f64 * delta;
            let center = left + delta;
            let right = center + delta;
            let mut first = None;
            let mut weights = Vec::new();
            for i in 0..num_fft_bins {
                let mel = mel_scale(bin_width * i as f64);
                if mel > left && mel < right {
                    let w = if mel <= center {
                        (mel - left) / (center - left)
                    } else {
                        (right - mel) / (right - center)
                    };
                    first.get_or_insert(i);
                    weights.push(w as f32);
                }
            }
            (first.unwrap_or(0), weights)
        })
        .collect()
}

/// Log mel filterbank features, one row of `NUM_MEL` values per 10 ms frame.
pub fn fbank(samples: &[f32]) -> Vec<[f32; NUM_MEL]> {
    if samples.len() < FRAME_LEN {
        return Vec::new();
    }
    let num_frames = 1 + (samples.len() - FRAME_LEN) / FRAME_SHIFT;
    let window: Vec<f64> = (0..FRAME_LEN)
        .map(|i| {
            let a = 2.0 * std::f64::consts::PI * i as f64 / (FRAME_LEN as f64 - 1.0);
            (0.5 - 0.5 * a.cos()).powf(0.85)
        })
        .collect();
    let banks = mel_banks();
    let mut planner = RealFftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(FFT_LEN);
    let mut input = fft.make_input_vec();
    let mut spectrum = fft.make_output_vec();
    let mut frame = [0f64; FRAME_LEN];
    let mut power = vec![0f32; FFT_LEN / 2 + 1];
    let eps = f32::EPSILON;

    let mut out = Vec::with_capacity(num_frames);
    for f in 0..num_frames {
        let start = f * FRAME_SHIFT;
        for (dst, src) in frame.iter_mut().zip(&samples[start..start + FRAME_LEN]) {
            *dst = *src as f64;
        }
        let mean = frame.iter().sum::<f64>() / FRAME_LEN as f64;
        frame.iter_mut().for_each(|v| *v -= mean);
        for i in (1..FRAME_LEN).rev() {
            frame[i] -= 0.97 * frame[i - 1];
        }
        frame[0] -= 0.97 * frame[0];
        input.iter_mut().for_each(|v| *v = 0.0);
        for i in 0..FRAME_LEN {
            input[i] = (frame[i] * window[i]) as f32;
        }
        if fft.process(&mut input, &mut spectrum).is_err() {
            continue;
        }
        for (p, c) in power.iter_mut().zip(&spectrum) {
            *p = c.re * c.re + c.im * c.im;
        }
        let mut row = [0f32; NUM_MEL];
        for (m, (first, weights)) in banks.iter().enumerate() {
            let energy: f32 = weights
                .iter()
                .enumerate()
                .map(|(k, w)| w * power[first + k])
                .sum();
            row[m] = energy.max(eps).ln();
        }
        out.push(row);
    }
    out
}

// ---------------------------------------------------------------------------
// Embedding model
// ---------------------------------------------------------------------------

pub struct SpeakerEmbedder {
    session: Session,
}

impl SpeakerEmbedder {
    pub fn load(model_path: &Path) -> Result<Self> {
        crate::ensure_onnx_runtime_available()?;
        let session = Session::builder()?
            .with_optimization_level(GraphOptimizationLevel::Level3)?
            .with_execution_providers(vec![CPUExecutionProvider::default().build()])?
            // Leave CPU for dictation that may run at the same time.
            .with_intra_threads(2)?
            .commit_from_file(model_path)
            .with_context(|| format!("loading speaker model {}", model_path.display()))?;
        Ok(Self { session })
    }

    /// L2-normalised voice embedding of 16 kHz mono audio, or `None` if the
    /// audio is too short for a single feature frame.
    pub fn embed(&mut self, samples: &[f32]) -> Result<Option<Vec<f32>>> {
        let feats = fbank(samples);
        if feats.is_empty() {
            return Ok(None);
        }
        let frames = feats.len();
        let mut mean = [0f32; NUM_MEL];
        for row in &feats {
            for (m, v) in mean.iter_mut().zip(row) {
                *m += v;
            }
        }
        mean.iter_mut().for_each(|m| *m /= frames as f32);
        let mut x = Array3::<f32>::zeros((1, frames, NUM_MEL));
        for (t, row) in feats.iter().enumerate() {
            for m in 0..NUM_MEL {
                x[[0, t, m]] = row[m] - mean[m];
            }
        }
        let outputs = self.session.run(inputs!["x" => TensorRef::from_array_view(x.view())?])?;
        let (_, data) = outputs[0].try_extract_tensor::<f32>()?;
        let mut e = data.to_vec();
        normalize(&mut e);
        Ok(Some(e))
    }
}

fn normalize(v: &mut [f32]) {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0.0 {
        v.iter_mut().for_each(|x| *x /= n);
    }
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

// ---------------------------------------------------------------------------
// Clustering
// ---------------------------------------------------------------------------

/// Agglomerative clustering on cosine similarity of group centroids.
/// `weights` is the speech duration of each embedding (seconds).
/// Returns a group index per embedding; groups are numbered by first
/// appearance, so the first voice heard becomes group 0.
pub fn cluster(embeddings: &[Vec<f32>], weights: &[f64], threshold: f32) -> Vec<usize> {
    let n = embeddings.len();
    if n == 0 {
        return Vec::new();
    }
    // Duration-weighted centroid sums; `members[g]` lists the items of group g.
    let mut sums: Vec<Vec<f32>> = embeddings
        .iter()
        .zip(weights)
        .map(|(e, w)| e.iter().map(|x| x * (*w as f32).max(0.1)).collect())
        .collect();
    let mut members: Vec<Vec<usize>> = (0..n).map(|i| vec![i]).collect();
    let mut alive = vec![true; n];
    let unit = |s: &Vec<f32>| {
        let mut u = s.clone();
        normalize(&mut u);
        u
    };
    let mut centroids: Vec<Vec<f32>> = sums.iter().map(unit).collect();
    let mut sim = vec![vec![f32::NEG_INFINITY; n]; n];
    for i in 0..n {
        for j in (i + 1)..n {
            let s = dot(&centroids[i], &centroids[j]);
            sim[i][j] = s;
            sim[j][i] = s;
        }
    }

    let merge = |i: usize,
                 j: usize,
                 sums: &mut Vec<Vec<f32>>,
                 members: &mut Vec<Vec<usize>>,
                 alive: &mut Vec<bool>,
                 centroids: &mut Vec<Vec<f32>>,
                 sim: &mut Vec<Vec<f32>>| {
        let (keep, gone) = (i.min(j), i.max(j));
        let moved = std::mem::take(&mut members[gone]);
        members[keep].extend(moved);
        let add = std::mem::take(&mut sums[gone]);
        for (a, b) in sums[keep].iter_mut().zip(add) {
            *a += b;
        }
        alive[gone] = false;
        centroids[keep] = unit(&sums[keep]);
        for k in 0..sim.len() {
            sim[gone][k] = f32::NEG_INFINITY;
            sim[k][gone] = f32::NEG_INFINITY;
        }
        for k in 0..sim.len() {
            if k != keep && alive[k] {
                let s = dot(&centroids[keep], &centroids[k]);
                sim[keep][k] = s;
                sim[k][keep] = s;
            }
        }
    };

    loop {
        let mut best = (f32::NEG_INFINITY, 0, 0);
        for i in 0..n {
            if !alive[i] {
                continue;
            }
            for j in (i + 1)..n {
                if alive[j] && sim[i][j] > best.0 {
                    best = (sim[i][j], i, j);
                }
            }
        }
        if best.0 < threshold {
            break;
        }
        merge(best.1, best.2, &mut sums, &mut members, &mut alive, &mut centroids, &mut sim);
    }

    // Fold groups with very little speech into their most similar group.
    loop {
        let alive_groups: Vec<usize> = (0..n).filter(|&g| alive[g]).collect();
        if alive_groups.len() < 2 {
            break;
        }
        let duration = |g: usize| members[g].iter().map(|&i| weights[i]).sum::<f64>();
        let Some(&small) = alive_groups
            .iter()
            .filter(|&&g| duration(g) < MIN_SPEAKER_SECONDS)
            .min_by(|&&a, &&b| duration(a).total_cmp(&duration(b)))
        else {
            break;
        };
        let target = alive_groups
            .iter()
            .copied()
            .filter(|&g| g != small)
            .max_by(|&a, &b| sim[small][a].total_cmp(&sim[small][b]))
            .expect("at least two groups");
        merge(small, target, &mut sums, &mut members, &mut alive, &mut centroids, &mut sim);
    }

    let mut group_of = vec![0usize; n];
    for (g, m) in members.iter().enumerate() {
        for &i in m {
            group_of[i] = g;
        }
    }
    // Renumber by first appearance.
    let mut order: Vec<usize> = Vec::new();
    let mut labels = vec![0usize; n];
    for i in 0..n {
        let g = group_of[i];
        let pos = order.iter().position(|&o| o == g).unwrap_or_else(|| {
            order.push(g);
            order.len() - 1
        });
        labels[i] = pos;
    }
    labels
}

/// A transcript row as needed for labelling.
#[derive(Debug, Clone)]
pub struct SegmentSpan {
    pub id: String,
    pub start: f64,
    pub end: f64,
    /// Transcript text (used to find spoken names).
    pub text: String,
}

/// Labels per segment: embedded segments get their group, the others the
/// group of the nearest embedded segment in time. `None` only when no segment
/// could be embedded at all.
pub fn assign_labels(spans: &[SegmentSpan], embedded: &[(usize, usize)]) -> Vec<Option<usize>> {
    let mut labels = vec![None; spans.len()];
    for &(idx, group) in embedded {
        labels[idx] = Some(group);
    }
    if embedded.is_empty() {
        return labels;
    }
    let mid = |s: &SegmentSpan| (s.start + s.end) / 2.0;
    for i in 0..spans.len() {
        if labels[i].is_some() {
            continue;
        }
        let m = mid(&spans[i]);
        let nearest = embedded
            .iter()
            .min_by(|a, b| {
                (mid(&spans[a.0]) - m)
                    .abs()
                    .total_cmp(&(mid(&spans[b.0]) - m).abs())
            })
            .map(|&(_, g)| g);
        labels[i] = nearest;
    }
    labels
}

/// Compute a speaker label (group index) for every span.
pub fn label_spans(
    embedder: &mut SpeakerEmbedder,
    audio: &[f32],
    spans: &[SegmentSpan],
) -> Result<Vec<Option<usize>>> {
    let total = audio.len();
    let mut embeddings = Vec::new();
    let mut weights = Vec::new();
    let mut index = Vec::new();
    for (i, s) in spans.iter().enumerate() {
        let dur = s.end - s.start;
        if !(dur >= MIN_EMBED_SECONDS) {
            continue;
        }
        let (mut a, mut b) = (s.start, s.end);
        if dur > MAX_EMBED_SECONDS {
            let mid = (a + b) / 2.0;
            a = mid - MAX_EMBED_SECONDS / 2.0;
            b = mid + MAX_EMBED_SECONDS / 2.0;
        }
        let a = ((a.max(0.0) * SAMPLE_RATE as f64) as usize).min(total);
        let b = ((b * SAMPLE_RATE as f64) as usize).min(total);
        if b <= a || b - a < (MIN_EMBED_SECONDS * SAMPLE_RATE as f64 * 0.8) as usize {
            continue;
        }
        if let Some(e) = embedder.embed(&audio[a..b])? {
            embeddings.push(e);
            weights.push((b - a) as f64 / SAMPLE_RATE as f64);
            index.push(i);
        }
    }
    let groups = cluster(&embeddings, &weights, MERGE_THRESHOLD);
    let embedded: Vec<(usize, usize)> = index.into_iter().zip(groups).collect();
    Ok(assign_labels(spans, &embedded))
}

// ---------------------------------------------------------------------------
// Speaker changes inside long speech segments (batch import / retranscription)
// ---------------------------------------------------------------------------

/// Window length and hop for locating a change of voice inside a segment.
const WINDOW_SECONDS: f64 = 1.5;
const HOP_SECONDS: f64 = 0.5;
/// Only segments at least this long are searched for a change of voice.
const MIN_SPLIT_SEGMENT_SECONDS: f64 = 4.0;
/// A new voice must hold for this many windows (≈ 2.5 s) to count.
const MIN_RUN_WINDOWS: usize = 3;
/// No piece shorter than this is cut off.
const MIN_PIECE_SECONDS: f64 = 1.0;

/// Window labels → indices of the windows where a new, stable voice starts.
/// Runs shorter than `min_run` windows are treated as noise and absorbed.
pub fn change_windows(labels: &[usize], min_run: usize) -> Vec<usize> {
    let mut runs: Vec<(usize, usize, usize)> = Vec::new(); // (label, start, len)
    for (i, &l) in labels.iter().enumerate() {
        match runs.last_mut() {
            Some(run) if run.0 == l => run.2 += 1,
            _ => runs.push((l, i, 1)),
        }
    }
    // Absorb short runs into the previous run (or the next one at the start).
    let mut stable: Vec<(usize, usize, usize)> = Vec::new();
    for (k, run) in runs.iter().enumerate() {
        if run.2 >= min_run {
            match stable.last_mut() {
                Some(prev) if prev.0 == run.0 => prev.2 += run.2,
                _ => stable.push(*run),
            }
        } else if let Some(prev) = stable.last_mut() {
            prev.2 += run.2;
        } else if let Some(next) = runs[k + 1..].iter().find(|r| r.2 >= min_run) {
            // Leading noise: belongs to the first stable run.
            stable.push((next.0, run.1, run.2));
        }
    }
    // Merge neighbours that ended up with the same label.
    let mut merged: Vec<(usize, usize, usize)> = Vec::new();
    for run in stable {
        match merged.last_mut() {
            Some(prev) if prev.0 == run.0 => prev.2 += run.2,
            _ => merged.push(run),
        }
    }
    merged.iter().skip(1).map(|r| r.1).collect()
}

/// Move a cut to the quietest 20 ms within ±0.3 s, so no word is cut.
fn snap_to_quiet(samples: &[f32], cut: usize) -> usize {
    let frame = SAMPLE_RATE / 50;
    let reach = (0.3 * SAMPLE_RATE as f64) as usize;
    let lo = cut.saturating_sub(reach);
    let hi = (cut + reach).min(samples.len().saturating_sub(frame));
    let mut best = (f32::INFINITY, cut);
    let mut pos = lo;
    while pos < hi {
        let e: f32 = samples[pos..pos + frame].iter().map(|x| x * x).sum();
        if e < best.0 {
            best = (e, pos + frame / 2);
        }
        pos += frame / 2;
    }
    best.1
}

fn centroids(embeddings: &[Vec<f32>], weights: &[f64], groups: &[usize]) -> Vec<Vec<f32>> {
    let count = groups.iter().max().map(|m| m + 1).unwrap_or(0);
    let dim = embeddings.first().map(|e| e.len()).unwrap_or(0);
    let mut sums = vec![vec![0f32; dim]; count];
    for ((e, w), &g) in embeddings.iter().zip(weights).zip(groups) {
        for (s, x) in sums[g].iter_mut().zip(e) {
            *s += x * *w as f32;
        }
    }
    sums.iter_mut().for_each(|s| normalize(s));
    sums
}

/// Sample offsets (within `samples`) where the voice changes.
fn cuts_in_segment(
    embedder: &mut SpeakerEmbedder,
    samples: &[f32],
    centroids: &[Vec<f32>],
) -> Result<Vec<usize>> {
    let win = (WINDOW_SECONDS * SAMPLE_RATE as f64) as usize;
    let hop = (HOP_SECONDS * SAMPLE_RATE as f64) as usize;
    let mut labels = Vec::new();
    let mut start = 0;
    while start + win <= samples.len() {
        if let Some(e) = embedder.embed(&samples[start..start + win])? {
            let best = centroids
                .iter()
                .enumerate()
                .max_by(|a, b| dot(&e, a.1).total_cmp(&dot(&e, b.1)))
                .map(|(g, _)| g)
                .unwrap_or(0);
            labels.push(best);
        }
        start += hop;
    }
    let min_piece = (MIN_PIECE_SECONDS * SAMPLE_RATE as f64) as usize;
    let mut cuts: Vec<usize> = Vec::new();
    for w in change_windows(&labels, MIN_RUN_WINDOWS) {
        // The change lies about a third into the first window of the new voice.
        let cut = snap_to_quiet(samples, w * hop + win / 3);
        let prev = cuts.last().copied().unwrap_or(0);
        if cut >= prev + min_piece && cut + min_piece <= samples.len() {
            cuts.push(cut);
        }
    }
    Ok(cuts)
}

/// Split speech segments where the voice changes inside them, so every
/// transcript row belongs to one speaker. Voices are first grouped on whole
/// segments; long segments are then scanned window by window.
pub fn split_segments_by_speaker(
    embedder: &mut SpeakerEmbedder,
    segments: &[crate::audio::vad::SpeechSegment],
) -> Result<(Vec<crate::audio::vad::SpeechSegment>, usize)> {
    let max_len = (MAX_EMBED_SECONDS * SAMPLE_RATE as f64) as usize;
    let mut embeddings = Vec::new();
    let mut weights = Vec::new();
    for seg in segments {
        let n = seg.samples.len();
        if (n as f64) < MIN_EMBED_SECONDS * SAMPLE_RATE as f64 {
            continue;
        }
        let (a, b) = if n > max_len { ((n - max_len) / 2, (n + max_len) / 2) } else { (0, n) };
        if let Some(e) = embedder.embed(&seg.samples[a..b])? {
            embeddings.push(e);
            weights.push((b - a) as f64 / SAMPLE_RATE as f64);
        }
    }
    let groups = cluster(&embeddings, &weights, MERGE_THRESHOLD);
    let cents = centroids(&embeddings, &weights, &groups);
    if cents.len() < 2 {
        return Ok((segments.to_vec(), 0));
    }
    let mut out = Vec::with_capacity(segments.len());
    let mut splits = 0;
    for seg in segments {
        if (seg.samples.len() as f64) < MIN_SPLIT_SEGMENT_SECONDS * SAMPLE_RATE as f64 {
            out.push(seg.clone());
            continue;
        }
        let cuts = cuts_in_segment(embedder, &seg.samples, &cents)?;
        let mut from = 0;
        for cut in cuts.iter().copied().chain(std::iter::once(seg.samples.len())) {
            let ms = |s: usize| seg.start_timestamp_ms + s as f64 * 1000.0 / SAMPLE_RATE as f64;
            out.push(crate::audio::vad::SpeechSegment {
                samples: seg.samples[from..cut].to_vec(),
                start_timestamp_ms: ms(from),
                end_timestamp_ms: if cut == seg.samples.len() { seg.end_timestamp_ms } else { ms(cut) },
                confidence: seg.confidence,
            });
            from = cut;
        }
        splits += cuts.len();
    }
    Ok((out, splits))
}

/// App wrapper for [`split_segments_by_speaker`]: without the model or on any
/// error the segments are returned unchanged.
pub async fn split_at_speaker_changes<R: Runtime>(
    app: &AppHandle<R>,
    segments: Vec<crate::audio::vad::SpeechSegment>,
) -> Vec<crate::audio::vad::SpeechSegment> {
    let Some(model) = find_model(app) else {
        return segments;
    };
    let started = std::time::Instant::now();
    let result = tokio::task::spawn_blocking(move || {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            SpeakerEmbedder::load(&model).and_then(|mut e| split_segments_by_speaker(&mut e, &segments))
        }))
        .unwrap_or_else(|_| Err(anyhow!("speaker change detection panicked")));
        (segments, outcome)
    })
    .await;
    match result {
        Ok((_, Ok((split, cuts)))) => {
            log::info!(
                "diktat: {} speaker change(s) inside segments, {} segment(s) now ({:.1}s)",
                cuts,
                split.len(),
                started.elapsed().as_secs_f32()
            );
            split
        }
        Ok((segments, Err(e))) => {
            log::warn!("diktat: speaker change detection failed: {:#}", e);
            segments
        }
        Err(e) => {
            // Not reachable (panics are caught above); keep the import going.
            log::warn!("diktat: speaker change task failed: {}", e);
            Vec::new()
        }
    }
}

// ---------------------------------------------------------------------------
// App integration
// ---------------------------------------------------------------------------

/// Where the bundled model lives: next to the app resources (Windows builds),
/// else in the app's model folder, else `DIKTAT_SPEAKER_MODEL`.
pub fn find_model<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(dir) = app.path().resource_dir() {
        candidates.push(dir.join(MODEL_DIR).join(MODEL_FILE));
    }
    if let Ok(dir) = app.path().app_data_dir() {
        candidates.push(dir.join("models").join(MODEL_DIR).join(MODEL_FILE));
    }
    if let Ok(p) = std::env::var("DIKTAT_SPEAKER_MODEL") {
        candidates.push(PathBuf::from(p));
    }
    candidates.into_iter().find(|p| p.is_file())
}

enum AudioSource {
    Decoded(Arc<Vec<f32>>),
    File(PathBuf),
}

async fn load_spans(pool: &SqlitePool, meeting_id: &str) -> Result<Vec<SegmentSpan>> {
    let rows: Vec<(String, Option<f64>, Option<f64>, Option<f64>, String)> = sqlx::query_as(
        "SELECT id, audio_start_time, audio_end_time, duration, transcript FROM transcripts
         WHERE meeting_id = ? ORDER BY audio_start_time ASC",
    )
    .bind(meeting_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, start, end, duration, text)| {
            let start = start?;
            let end = end.or(duration.map(|d| start + d))?;
            (end > start).then_some(SegmentSpan { id, start, end, text })
        })
        .collect())
}

/// Label the transcript segments of one meeting with "Sprecher N" from its
/// recording (`audio`: already decoded 16 kHz mono samples, else the file in
/// the meeting folder is decoded). Returns the number of distinct speakers
/// written (0 = skipped). Never deletes anything; call it before the audio is
/// removed.
pub async fn label_meeting_speakers<R: Runtime>(
    app: &AppHandle<R>,
    meeting_id: &str,
    audio: Option<Arc<Vec<f32>>>,
) -> Result<usize> {
    let Some(model) = find_model(app) else {
        log::info!("diktat: speaker model not installed, skipping speaker labels");
        return Ok(0);
    };
    let state = app
        .try_state::<crate::state::AppState>()
        .ok_or_else(|| anyhow!("app state not available"))?;
    let pool = state.db_manager.pool().clone();

    let folder: Option<String> =
        sqlx::query_scalar::<_, Option<String>>("SELECT folder_path FROM meetings WHERE id = ?")
            .bind(meeting_id)
            .fetch_optional(&pool)
            .await?
            .flatten();
    let spans = load_spans(&pool, meeting_id).await?;
    if spans.is_empty() {
        return Ok(0);
    }
    let source = match audio {
        Some(samples) => AudioSource::Decoded(samples),
        None => {
            let audio_path = folder
                .filter(|f| !f.trim().is_empty())
                .and_then(|f| crate::audio::retranscription::find_audio_file(Path::new(&f)).ok());
            let Some(audio_path) = audio_path else {
                log::info!("diktat: no recording in meeting folder, skipping speaker labels");
                return Ok(0);
            };
            AudioSource::File(audio_path)
        }
    };

    let started = std::time::Instant::now();
    let span_count = spans.len();
    let (spans, labels) = tokio::task::spawn_blocking(move || -> Result<_> {
        let audio = match source {
            AudioSource::Decoded(samples) => samples,
            AudioSource::File(path) => {
                Arc::new(crate::audio::decoder::decode_audio_file(&path)?.to_whisper_format())
            }
        };
        let mut embedder = SpeakerEmbedder::load(&model)?;
        let labels = label_spans(&mut embedder, &audio, &spans)?;
        Ok((spans, labels))
    })
    .await
    .map_err(|e| anyhow!("speaker task panicked: {}", e))??;

    let speakers = labels.iter().flatten().max().map(|m| m + 1).unwrap_or(0);
    let mut tx = pool.begin().await?;
    // New voice groups: names typed for the old groups no longer fit.
    sqlx::query("DELETE FROM diktat_speaker_names WHERE meeting_id = ?")
        .bind(meeting_id)
        .execute(&mut *tx)
        .await?;
    for (span, label) in spans.iter().zip(&labels) {
        sqlx::query(
            "UPDATE transcripts SET speaker_group = ?, speaker = NULL WHERE id = ? AND meeting_id = ?",
        )
        .bind(label.map(|g| g as i64))
        .bind(&span.id)
        .bind(meeting_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    let named = apply_speaker_names(&pool, meeting_id).await?;
    log::info!(
        "diktat: labelled {} segment(s) with {} speaker(s) ({} named) in {:.1}s",
        span_count,
        speakers,
        named,
        started.elapsed().as_secs_f32()
    );
    let _ = app.emit(
        SPEAKERS_UPDATED_EVENT,
        serde_json::json!({ "meeting_id": meeting_id, "speakers": speakers }),
    );
    Ok(speakers)
}

/// The participants list of a meeting (empty when none was entered).
pub async fn load_participants(pool: &SqlitePool, meeting_id: &str) -> Result<Vec<String>> {
    let raw: Option<String> =
        sqlx::query_scalar("SELECT names FROM diktat_meeting_participants WHERE meeting_id = ?")
            .bind(meeting_id)
            .fetch_optional(pool)
            .await?;
    Ok(raw
        .and_then(|r| serde_json::from_str::<Vec<String>>(&r).ok())
        .unwrap_or_default())
}

/// Meetings labelled before speaker groups were stored only have the label
/// text: turn each distinct label into a group, in order of appearance.
async fn backfill_groups(pool: &SqlitePool, meeting_id: &str) -> Result<()> {
    let missing: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM transcripts WHERE meeting_id = ? AND speaker IS NOT NULL
         AND speaker_group IS NULL",
    )
    .bind(meeting_id)
    .fetch_one(pool)
    .await?;
    if missing == 0 {
        return Ok(());
    }
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT id, speaker FROM transcripts WHERE meeting_id = ? ORDER BY audio_start_time ASC",
    )
    .bind(meeting_id)
    .fetch_all(pool)
    .await?;
    let participants = load_participants(pool, meeting_id).await?;
    let mut order: Vec<String> = Vec::new();
    let mut tx = pool.begin().await?;
    for (id, speaker) in rows {
        let group = speaker.filter(|s| !s.trim().is_empty()).map(|s| {
            order.iter().position(|o| o == &s).unwrap_or_else(|| {
                order.push(s);
                order.len() - 1
            })
        });
        sqlx::query("UPDATE transcripts SET speaker_group = ? WHERE id = ?")
            .bind(group.map(|g| g as i64))
            .bind(&id)
            .execute(&mut *tx)
            .await?;
    }
    // Old labels cannot tell typed from detected names; keep the ones that are
    // on the participants list, the rest is detected again with the new rules.
    for (g, label) in order.iter().enumerate() {
        if !is_auto_label(label) && participants.iter().any(|p| p.eq_ignore_ascii_case(label)) {
            sqlx::query(
                "INSERT OR IGNORE INTO diktat_speaker_names (meeting_id, grp, name) VALUES (?, ?, ?)",
            )
            .bind(meeting_id)
            .bind(g as i64)
            .bind(label)
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

/// "Sprecher N" labels are automatic; anything else was a detected or typed name.
fn is_auto_label(label: &str) -> bool {
    label
        .strip_prefix("Sprecher ")
        .is_some_and(|n| n.parse::<usize>().is_ok())
}

/// Write the display name of every speaker group of a meeting: a name typed
/// by hand, else a name detected in the conversation (only from the
/// participants list when there is one), else "Sprecher N". Returns how many
/// groups got a name.
pub async fn apply_speaker_names(pool: &SqlitePool, meeting_id: &str) -> Result<usize> {
    let rows: Vec<(String, Option<i64>, String)> = sqlx::query_as(
        "SELECT id, speaker_group, transcript FROM transcripts WHERE meeting_id = ?
         ORDER BY audio_start_time ASC",
    )
    .bind(meeting_id)
    .fetch_all(pool)
    .await?;
    if rows.iter().all(|r| r.1.is_none()) {
        return Ok(0);
    }
    let participants = load_participants(pool, meeting_id).await?;
    let manual: HashMap<usize, String> = sqlx::query_as::<_, (i64, String)>(
        "SELECT grp, name FROM diktat_speaker_names WHERE meeting_id = ?",
    )
    .bind(meeting_id)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|(g, n)| (g as usize, n))
    .collect();

    let texts: Vec<&str> = rows.iter().map(|r| r.2.as_str()).collect();
    let labels: Vec<Option<usize>> = rows.iter().map(|r| r.1.map(|g| g as usize)).collect();
    let mut names = super::speaker_names::detect_names(&texts, &labels, &participants);
    // A typed name wins, and a detected name may not repeat it on another voice.
    names.retain(|g, n| !manual.contains_key(g) && !manual.values().any(|m| m == n));
    names.extend(manual.iter().map(|(g, n)| (*g, n.clone())));

    let mut tx = pool.begin().await?;
    for (id, group, _) in &rows {
        let display = group.map(|g| {
            let g = g as usize;
            names.get(&g).cloned().unwrap_or_else(|| speaker_label(g))
        });
        sqlx::query("UPDATE transcripts SET speaker = ? WHERE id = ? AND meeting_id = ?")
            .bind(display)
            .bind(id)
            .bind(meeting_id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(names.len())
}

/// Same as [`label_meeting_speakers`], but only logs failures.
pub async fn label_meeting_speakers_logged<R: Runtime>(
    app: &AppHandle<R>,
    meeting_id: &str,
    audio: Option<Arc<Vec<f32>>>,
) {
    if let Err(e) = label_meeting_speakers(app, meeting_id, audio).await {
        log::warn!("diktat: speaker labels failed: {:#}", e);
    }
}

fn pool_of<R: Runtime>(app: &AppHandle<R>) -> Result<SqlitePool, String> {
    app.try_state::<crate::state::AppState>()
        .map(|s| s.db_manager.pool().clone())
        .ok_or_else(|| crate::i18n::tr("App nicht bereit"))
}

/// Rename one speaker of a meeting everywhere ("Sprecher 2" → "Herr Kai").
#[tauri::command]
pub async fn rename_speaker<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
    from: String,
    to: String,
) -> Result<u64, String> {
    let to: String = to.split_whitespace().collect::<Vec<_>>().join(" ");
    if to.is_empty() || to.chars().count() > 60 {
        return Err(crate::i18n::tr("Bitte einen Namen mit höchstens 60 Zeichen eingeben."));
    }
    let pool = pool_of(&app)?;
    let fail = |e: anyhow::Error| {
        log::warn!("diktat: speaker rename failed: {:#}", e);
        crate::i18n::tr("Der Name konnte nicht gespeichert werden.")
    };
    let changed = async {
        backfill_groups(&pool, &meeting_id).await?;
        let groups: Vec<i64> = sqlx::query_scalar(
            "SELECT DISTINCT speaker_group FROM transcripts
             WHERE meeting_id = ? AND speaker = ? AND speaker_group IS NOT NULL",
        )
        .bind(&meeting_id)
        .bind(&from)
        .fetch_all(&pool)
        .await?;
        if groups.is_empty() {
            return Ok::<u64, anyhow::Error>(
                sqlx::query("UPDATE transcripts SET speaker = ? WHERE meeting_id = ? AND speaker = ?")
                    .bind(&to)
                    .bind(&meeting_id)
                    .bind(&from)
                    .execute(&pool)
                    .await?
                    .rows_affected(),
            );
        }
        let mut tx = pool.begin().await?;
        for g in &groups {
            sqlx::query(
                "INSERT INTO diktat_speaker_names (meeting_id, grp, name) VALUES (?, ?, ?)
                 ON CONFLICT(meeting_id, grp) DO UPDATE SET name = excluded.name",
            )
            .bind(&meeting_id)
            .bind(g)
            .bind(&to)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        apply_speaker_names(&pool, &meeting_id).await?;
        Ok(groups.len() as u64)
    }
    .await
    .map_err(fail)?;
    let _ = app.emit(
        SPEAKERS_UPDATED_EVENT,
        serde_json::json!({ "meeting_id": meeting_id, "renamed": changed }),
    );
    Ok(changed)
}

/// The participants list of a meeting.
#[tauri::command]
pub async fn diktat_get_participants<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
) -> Result<Vec<String>, String> {
    let pool = pool_of(&app)?;
    load_participants(&pool, &meeting_id).await.map_err(|e| {
        log::warn!("diktat: loading participants failed: {:#}", e);
        crate::i18n::tr("Die Teilnehmenden konnten nicht geladen werden.")
    })
}

/// Save the participants list of a meeting and name the speakers again,
/// using only names from the list.
#[tauri::command]
pub async fn diktat_set_participants<R: Runtime>(
    app: AppHandle<R>,
    meeting_id: String,
    names: Vec<String>,
) -> Result<Vec<String>, String> {
    let mut clean: Vec<String> = Vec::new();
    for n in names {
        let n: String = n.split_whitespace().collect::<Vec<_>>().join(" ");
        if n.is_empty() || clean.iter().any(|c| c.eq_ignore_ascii_case(&n)) {
            continue;
        }
        if n.chars().count() > 60 {
            return Err(crate::i18n::tr("Ein Name darf höchstens 60 Zeichen haben."));
        }
        clean.push(n);
    }
    if clean.len() > 50 {
        return Err(crate::i18n::tr("Bitte höchstens 50 Teilnehmende eintragen."));
    }
    let pool = pool_of(&app)?;
    async {
        sqlx::query(
            "INSERT INTO diktat_meeting_participants (meeting_id, names) VALUES (?, ?)
             ON CONFLICT(meeting_id) DO UPDATE SET names = excluded.names",
        )
        .bind(&meeting_id)
        .bind(serde_json::to_string(&clean)?)
        .execute(&pool)
        .await?;
        backfill_groups(&pool, &meeting_id).await?;
        apply_speaker_names(&pool, &meeting_id).await
    }
    .await
    .map_err(|e: anyhow::Error| {
        log::warn!("diktat: saving participants failed: {:#}", e);
        crate::i18n::tr("Die Teilnehmenden konnten nicht gespeichert werden.")
    })?;
    let _ = app.emit(
        SPEAKERS_UPDATED_EVENT,
        serde_json::json!({ "meeting_id": meeting_id }),
    );
    Ok(clean)
}

#[cfg(test)]
mod tests {

    async fn names_pool() -> SqlitePool {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        sqlx::query("INSERT INTO meetings (id, title, created_at, updated_at) VALUES ('m1','T','x','x')")
            .execute(&pool)
            .await
            .unwrap();
        // A meeting labelled by beta 5: labels only, one of them invented.
        let rows = [
            ("a", 0.0, "Ich gebe weiter an Ihrer Oma.", "Sprecher 1"),
            ("b", 5.0, "Ja, ich berichte kurz.", "Ihrer Oma"),
            ("c", 9.0, "Danke, Frau Stollberg.", "Sprecher 1"),
            ("d", 12.0, "Gerne.", "Ihrer Oma"),
        ];
        for (id, start, text, speaker) in rows {
            sqlx::query(
                "INSERT INTO transcripts (id, meeting_id, transcript, timestamp, audio_start_time,
                 audio_end_time, duration, speaker) VALUES (?, 'm1', ?, 'x', ?, ?, 3.0, ?)",
            )
            .bind(id)
            .bind(text)
            .bind(start)
            .bind(start + 3.0)
            .bind(speaker)
            .execute(&pool)
            .await
            .unwrap();
        }
        pool
    }

    async fn speakers_of(pool: &SqlitePool) -> Vec<String> {
        sqlx::query_scalar::<_, Option<String>>(
            "SELECT speaker FROM transcripts ORDER BY audio_start_time",
        )
        .fetch_all(pool)
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.unwrap_or_default())
        .collect()
    }

    #[tokio::test]
    async fn participants_replace_invented_names_and_typed_names_stay() {
        let pool = names_pool().await;
        sqlx::query("INSERT INTO diktat_meeting_participants (meeting_id, names) VALUES ('m1', ?)")
            .bind(r#"["Frau Stolberg-Bauer","Herr Kai"]"#)
            .execute(&pool)
            .await
            .unwrap();
        backfill_groups(&pool, "m1").await.unwrap();
        apply_speaker_names(&pool, "m1").await.unwrap();
        assert_eq!(
            speakers_of(&pool).await,
            ["Sprecher 1", "Frau Stolberg-Bauer", "Sprecher 1", "Frau Stolberg-Bauer"]
        );

        // A name typed by hand wins and survives a new participants list.
        sqlx::query("INSERT INTO diktat_speaker_names (meeting_id, grp, name) VALUES ('m1', 0, 'Herr Kai')")
            .execute(&pool)
            .await
            .unwrap();
        apply_speaker_names(&pool, "m1").await.unwrap();
        assert_eq!(
            speakers_of(&pool).await,
            ["Herr Kai", "Frau Stolberg-Bauer", "Herr Kai", "Frau Stolberg-Bauer"]
        );

        crate::database::repositories::meeting::MeetingsRepository::delete_meeting(&pool, "m1")
            .await
            .unwrap();
        let left: i64 = sqlx::query_scalar(
            "SELECT (SELECT COUNT(*) FROM diktat_speaker_names) + (SELECT COUNT(*) FROM diktat_meeting_participants)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(left, 0);
    }

    #[tokio::test]
    async fn without_participants_invented_names_go_back_to_numbers() {
        let pool = names_pool().await;
        backfill_groups(&pool, "m1").await.unwrap();
        apply_speaker_names(&pool, "m1").await.unwrap();
        assert_eq!(
            speakers_of(&pool).await,
            ["Sprecher 1", "Frau Stollberg", "Sprecher 1", "Frau Stollberg"]
        );
    }
    use super::*;

    fn test_signal(len: usize) -> Vec<f32> {
        (0..len)
            .map(|n| {
                let t = n as f64 / 16_000.0;
                (0.3 * (2.0 * std::f64::consts::PI * 440.0 * t).sin()
                    + 0.1 * (2.0 * std::f64::consts::PI * 1234.0 * t).sin()
                    + 0.05 * (2.0 * std::f64::consts::PI * (100.0 + 2.0 * t * 3000.0) * t).sin())
                    as f32
            })
            .collect()
    }

    #[test]
    fn fbank_matches_kaldi_native_fbank() {
        // Reference values from kaldi-native-fbank 1.23 (dither 0, snip_edges,
        // 80 bins, samples in [-1, 1]) for the same signal.
        let f = fbank(&test_signal(1600));
        assert_eq!(f.len(), 8);
        let expect = [
            (0, [-9.7557, -2.7322, -13.2606, -15.9424]),
            (7, [-11.5724, -5.5955, -13.8313, -15.9424]),
        ];
        for (frame, values) in expect {
            for (k, bin) in [0usize, 10, 40, 79].into_iter().enumerate() {
                let got = f[frame][bin];
                assert!(
                    (got - values[k]).abs() < 0.02,
                    "frame {frame} bin {bin}: got {got}, expected {}",
                    values[k]
                );
            }
        }
    }

    #[test]
    fn fbank_of_short_audio_is_empty() {
        assert!(fbank(&[0.0; 399]).is_empty());
        assert_eq!(fbank(&[0.0; 400]).len(), 1);
    }

    fn unit(v: &[f32]) -> Vec<f32> {
        let mut v = v.to_vec();
        normalize(&mut v);
        v
    }

    #[test]
    fn cluster_groups_similar_voices_in_order_of_appearance() {
        let a = unit(&[1.0, 0.1, 0.0]);
        let a2 = unit(&[0.95, 0.15, 0.05]);
        let b = unit(&[0.0, 1.0, 0.1]);
        let b2 = unit(&[0.1, 0.9, 0.0]);
        let c = unit(&[0.0, 0.1, 1.0]);
        let emb = vec![b.clone(), a.clone(), b2, a2, c, a];
        let labels = cluster(&emb, &[5.0; 6], MERGE_THRESHOLD);
        assert_eq!(labels, vec![0, 1, 0, 1, 2, 1]);
    }

    #[test]
    fn cluster_folds_tiny_groups_into_nearest() {
        let a = unit(&[1.0, 0.0, 0.0]);
        let b = unit(&[0.0, 1.0, 0.0]);
        let cough = unit(&[0.3, 0.0, 1.0]);
        let labels = cluster(&[a.clone(), b, cough, a], &[5.0, 5.0, 1.0, 5.0], MERGE_THRESHOLD);
        assert_eq!(labels, vec![0, 1, 0, 0]);
    }

    #[test]
    fn cluster_handles_empty_and_single() {
        assert!(cluster(&[], &[], MERGE_THRESHOLD).is_empty());
        assert_eq!(cluster(&[unit(&[1.0, 2.0])], &[0.5], MERGE_THRESHOLD), vec![0]);
    }

    #[test]
    fn short_segments_take_the_nearest_label() {
        let span = |id: &str, start: f64, end: f64| SegmentSpan { id: id.into(), start, end, text: String::new() };
        let spans = vec![
            span("a", 0.0, 4.0),
            span("b", 4.1, 4.5),
            span("c", 10.0, 15.0),
            span("d", 14.9, 15.2),
        ];
        let labels = assign_labels(&spans, &[(0, 0), (2, 1)]);
        assert_eq!(labels, vec![Some(0), Some(0), Some(1), Some(1)]);
        assert_eq!(assign_labels(&spans, &[]), vec![None; 4]);
    }

    #[test]
    fn change_windows_finds_stable_voice_changes() {
        // A A A B B B B A A A  → changes at 3 and 7
        assert_eq!(change_windows(&[0, 0, 0, 1, 1, 1, 1, 0, 0, 0], 3), vec![3, 7]);
        // a single odd window is noise
        assert!(change_windows(&[0, 0, 0, 1, 0, 0, 0], 3).is_empty());
        // short leading noise belongs to the first voice
        assert!(change_windows(&[1, 0, 0, 0, 0], 3).is_empty());
        // noise between two runs of the same voice is no change
        assert_eq!(change_windows(&[0, 0, 0, 1, 2, 0, 0, 0, 2, 2, 2], 3), vec![8]);
        assert!(change_windows(&[], 3).is_empty());
    }

    #[test]
    fn snap_moves_cut_into_a_pause() {
        let mut s = vec![0.5f32; 32_000];
        for v in &mut s[17_000..17_400] {
            *v = 0.0;
        }
        let cut = snap_to_quiet(&s, 16_000);
        assert!((17_000..17_400).contains(&cut), "cut at {cut}");
    }

    #[test]
    fn labels_are_numbered_from_one() {
        assert_eq!(speaker_label(0), "Sprecher 1");
        assert_eq!(speaker_label(2), "Sprecher 3");
    }

    /// End-to-end check with the real model on WAV files of known speakers:
    /// `DIKTAT_SPEAKER_MODEL=… DIKTAT_SPEAKER_WAVS="a.wav:0,b.wav:1,…" cargo test -- --ignored speaker_model`
    #[test]
    #[ignore]
    fn speaker_model_separates_voices() {
        let model = std::env::var("DIKTAT_SPEAKER_MODEL").expect("DIKTAT_SPEAKER_MODEL");
        let list = std::env::var("DIKTAT_SPEAKER_WAVS").expect("DIKTAT_SPEAKER_WAVS");
        let mut embedder = SpeakerEmbedder::load(Path::new(&model)).unwrap();
        let mut audio = Vec::new();
        let mut spans = Vec::new();
        let mut truth = Vec::new();
        for (i, item) in list.split(',').enumerate() {
            let (path, who) = item.rsplit_once(':').unwrap();
            let decoded = crate::audio::decoder::decode_audio_file(Path::new(path)).unwrap();
            let samples = decoded.to_whisper_format();
            let start = audio.len() as f64 / 16_000.0;
            audio.extend_from_slice(&samples);
            spans.push(SegmentSpan { id: i.to_string(), start, end: audio.len() as f64 / 16_000.0, text: String::new() });
            audio.extend(std::iter::repeat(0.0).take(8_000));
            truth.push(who.parse::<usize>().unwrap());
        }
        let labels: Vec<usize> = label_spans(&mut embedder, &audio, &spans)
            .unwrap()
            .into_iter()
            .map(|l| l.unwrap())
            .collect();
        eprintln!("truth  {:?}\nlabels {:?}", truth, labels);
        assert_eq!(labels, truth);
    }

    /// Timing/plausibility check on a real recording with given segment times:
    /// `DIKTAT_SPEAKER_MODEL=… DIKTAT_SPEAKER_AUDIO=… DIKTAT_SPEAKER_SPANS=spans.txt`
    /// (one "start end" pair in seconds per line).
    #[test]
    #[ignore]
    fn speaker_model_on_recording() {
        let model = std::env::var("DIKTAT_SPEAKER_MODEL").expect("DIKTAT_SPEAKER_MODEL");
        let audio = std::env::var("DIKTAT_SPEAKER_AUDIO").expect("DIKTAT_SPEAKER_AUDIO");
        let spans = std::fs::read_to_string(std::env::var("DIKTAT_SPEAKER_SPANS").unwrap()).unwrap();
        let spans: Vec<SegmentSpan> = spans
            .lines()
            .enumerate()
            .filter_map(|(i, l)| {
                let mut it = l.split_whitespace().map(|v| v.parse::<f64>().unwrap());
                Some(SegmentSpan { id: i.to_string(), start: it.next()?, end: it.next()?, text: String::new() })
            })
            .collect();
        let t = std::time::Instant::now();
        let samples = crate::audio::decoder::decode_audio_file(Path::new(&audio)).unwrap().to_whisper_format();
        let decoded = t.elapsed();
        let mut embedder = SpeakerEmbedder::load(Path::new(&model)).unwrap();
        let labels = label_spans(&mut embedder, &samples, &spans).unwrap();
        let line: String = labels
            .iter()
            .map(|l| l.map(|g| (b'A' + g as u8) as char).unwrap_or('-'))
            .collect();
        eprintln!("decode {:?}, total {:?}\n{}", decoded, t.elapsed(), line);
    }

    /// Change detection with real voices: each WAV once as its own segment,
    /// then all of them glued into one long segment without pauses.
    /// `DIKTAT_SPEAKER_MODEL=… DIKTAT_SPEAKER_WAVS="a.wav:0,…" cargo test -- --ignored speaker_split`
    #[test]
    #[ignore]
    fn speaker_split_finds_changes() {
        use crate::audio::vad::SpeechSegment;
        let model = std::env::var("DIKTAT_SPEAKER_MODEL").expect("DIKTAT_SPEAKER_MODEL");
        let list = std::env::var("DIKTAT_SPEAKER_WAVS").expect("DIKTAT_SPEAKER_WAVS");
        let mut embedder = SpeakerEmbedder::load(Path::new(&model)).unwrap();
        let mut segments = Vec::new();
        let mut glued = Vec::new();
        let mut truth = Vec::new();
        let mut t = 0.0;
        for item in list.split(',') {
            let (path, _) = item.rsplit_once(':').unwrap();
            let samples = crate::audio::decoder::decode_audio_file(Path::new(path)).unwrap().to_whisper_format();
            let dur = samples.len() as f64 * 1000.0 / 16_000.0;
            segments.push(SpeechSegment { samples: samples.clone(), start_timestamp_ms: t, end_timestamp_ms: t + dur, confidence: 1.0 });
            t += dur + 1000.0;
            if !glued.is_empty() {
                truth.push(glued.len() as f64 / 16.0);
            }
            glued.extend(samples);
        }
        let glued_ms = glued.len() as f64 / 16.0;
        segments.push(SpeechSegment { samples: glued, start_timestamp_ms: t, end_timestamp_ms: t + glued_ms, confidence: 1.0 });
        let (out, cuts) = split_segments_by_speaker(&mut embedder, &segments).unwrap();
        let found: Vec<f64> = out.iter().filter(|s| s.start_timestamp_ms > t).map(|s| s.start_timestamp_ms - t).collect();
        eprintln!("true changes (ms) {:?}\nfound {:?} ({} cuts)", truth, found, cuts);
        assert_eq!(found.len(), truth.len());
        for (f, tr) in found.iter().zip(&truth) {
            assert!((f - tr).abs() < 700.0, "cut at {f} ms, expected {tr} ms");
        }
    }
}
