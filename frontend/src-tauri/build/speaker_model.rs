//! Stage the speaker-embedding model used for "Sprecher 1, 2, …" labels
//! (diktat::speakers) into `binaries/speaker/` for Windows bundles.
//!
//! Model: CAM++ (3D-Speaker, Apache-2.0), ONNX export published by the
//! sherpa-onnx project. The download is pinned by size and SHA-256.

use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{Read, Write},
    path::Path,
};

const MODEL_URL: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx";
const MODEL_SHA256: &str = "98daf9bcf1c8abf3db374fec4c27a5eda7c58705bb3f180d057b085a72a88bb5";
const MODEL_SIZE: u64 = 29_596_979;
const MODEL_FILE: &str = "campplus.onnx";

pub fn ensure_speaker_model() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest_dir =
        env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR environment variable not set");
    let dir = Path::new(&manifest_dir).join("binaries").join("speaker");
    let target = dir.join(MODEL_FILE);
    println!("cargo:rerun-if-changed={}", target.display());

    if verify(&target).is_ok() {
        return;
    }
    fs::create_dir_all(&dir).expect("create binaries/speaker");
    let partial = dir.join(format!("{MODEL_FILE}.part"));
    let result = download(&partial).and_then(|()| verify(&partial));
    match result {
        Ok(()) => fs::rename(&partial, &target).expect("stage speaker model"),
        Err(error) => {
            let _ = fs::remove_file(&partial);
            panic!("Speaker model download failed: {error}");
        }
    }
    println!("cargo:warning=Staged speaker model at {}", target.display());
}

fn verify(path: &Path) -> Result<(), String> {
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    let mut size = 0u64;
    loop {
        let n = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        size += n as u64;
        hasher.update(&buffer[..n]);
    }
    let digest = format!("{:x}", hasher.finalize());
    if size != MODEL_SIZE || digest != MODEL_SHA256 {
        return Err(format!("unexpected speaker model (size {size}, sha256 {digest})"));
    }
    Ok(())
}

fn download(destination: &Path) -> Result<(), String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(600))
        .build()
        .map_err(|e| format!("failed to create download client: {e}"))?;
    let response = client
        .get(MODEL_URL)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("failed to download speaker model: {e}"))?;
    let mut file = fs::File::create(destination).map_err(|e| e.to_string())?;
    let copied = std::io::copy(&mut response.take(MODEL_SIZE + 1), &mut file)
        .map_err(|e| format!("failed to save speaker model: {e}"))?;
    file.flush().map_err(|e| e.to_string())?;
    if copied != MODEL_SIZE {
        return Err(format!("speaker model has size {copied}, expected {MODEL_SIZE}"));
    }
    Ok(())
}
