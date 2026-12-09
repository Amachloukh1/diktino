//! Optional app configuration file (`config.json`).
//!
//! Lookup order at startup:
//! 1. `config.json` next to the executable (portable use)
//! 2. `config.json` in the app config dir
//! 3. Built-in defaults
//!
//! Every key is optional:
//! ```json
//! {
//!   "modelDownloadBaseUrl": "https://my-mirror.example/models",
//!   "deleteAudioAfterTranscription": true,
//!   "transcriptRetentionDays": 0
//! }
//! ```
//! Without a mirror, speech models are downloaded from their official sources.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use tauri::{AppHandle, Manager, Runtime};

pub const CONFIG_FILE_NAME: &str = "config.json";
/// 0 = keep transcripts until the user deletes them.
pub const DEFAULT_RETENTION_DAYS: u32 = 0;
/// Official origin of the Whisper GGML models.
pub const UPSTREAM_WHISPER_BASE_URL: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main";

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawConfig {
    model_download_base_url: Option<String>,
    delete_audio_after_transcription: Option<bool>,
    transcript_retention_days: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiktatConfig {
    /// Optional own mirror for model downloads, without trailing slash.
    /// Layout: `{base}/whisper/ggml-{model}.bin`, `{base}/parakeet/{model}/…`.
    pub model_download_base_url: Option<String>,
    pub delete_audio_after_transcription: bool,
    /// 0 disables automatic transcript deletion.
    pub transcript_retention_days: u32,
    /// Where the config was loaded from (for diagnostics only).
    pub source: String,
}

impl Default for DiktatConfig {
    fn default() -> Self {
        Self::from_raw(RawConfig::default(), "defaults".to_string())
    }
}

fn normalize_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        Some(trimmed.to_string())
    } else {
        None
    }
}

impl DiktatConfig {
    fn from_raw(raw: RawConfig, source: String) -> Self {
        Self {
            model_download_base_url: raw.model_download_base_url.as_deref().and_then(normalize_url),
            delete_audio_after_transcription: raw.delete_audio_after_transcription.unwrap_or(true),
            transcript_retention_days: raw
                .transcript_retention_days
                .unwrap_or(DEFAULT_RETENTION_DAYS),
            source,
        }
    }

    /// Download candidates for a Whisper model: own mirror (if set), then upstream.
    pub fn whisper_model_urls(&self, model_name: &str) -> Vec<String> {
        let mut urls = Vec::new();
        if let Some(base) = &self.model_download_base_url {
            urls.push(format!("{}/whisper/ggml-{}.bin", base, model_name));
        }
        urls.push(format!("{}/ggml-{}.bin", UPSTREAM_WHISPER_BASE_URL, model_name));
        urls
    }

    /// Download base URL candidates for a Parakeet model: own mirror (if set), then upstream.
    pub fn parakeet_model_base_urls(&self, model_name: &str, upstream_base_url: &str) -> Vec<String> {
        let mut urls = Vec::new();
        if let Some(base) = &self.model_download_base_url {
            urls.push(format!("{}/parakeet/{}", base, model_name));
        }
        let upstream = upstream_base_url.trim().trim_end_matches('/');
        if !upstream.is_empty() {
            urls.push(upstream.to_string());
        }
        urls
    }
}

static CONFIG: OnceLock<DiktatConfig> = OnceLock::new();

fn read_config_file(path: &Path) -> Option<DiktatConfig> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => {
            log::warn!("config: could not read {}: {}", path.display(), e);
            return None;
        }
    };
    // Tolerate a UTF-8 BOM (Notepad on Windows).
    let text = text.trim_start_matches('\u{feff}');
    match serde_json::from_str::<RawConfig>(text) {
        Ok(raw) => Some(DiktatConfig::from_raw(raw, path.display().to_string())),
        Err(e) => {
            log::error!("config: invalid {} ({}), ignoring it", path.display(), e);
            None
        }
    }
}

fn candidate_paths<R: Runtime>(app: &AppHandle<R>) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            paths.push(dir.join(CONFIG_FILE_NAME));
        }
    }
    if let Ok(dir) = app.path().app_config_dir() {
        paths.push(dir.join(CONFIG_FILE_NAME));
    }
    paths
}

/// Load the configuration. Call once during app setup.
pub fn init<R: Runtime>(app: &AppHandle<R>) {
    let config = candidate_paths(app)
        .iter()
        .find_map(|p| read_config_file(p))
        .unwrap_or_default();
    log::info!(
        "config: source={}, model_mirror={}, delete_audio={}, retention_days={}",
        config.source,
        config.model_download_base_url.is_some(),
        config.delete_audio_after_transcription,
        config.transcript_retention_days
    );
    let _ = CONFIG.set(config);
}

/// Current configuration (defaults if `init` has not run yet, e.g. in tests).
pub fn current() -> DiktatConfig {
    CONFIG.get().cloned().unwrap_or_default()
}

/// No credentials are ever sent with model downloads; kept so callers stay simple.
pub fn auth_header_map_for(_url: &str) -> reqwest::header::HeaderMap {
    reqwest::header::HeaderMap::new()
}

pub const USER_AGENT: &str = concat!("Diktino/", env!("CARGO_PKG_VERSION"));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_use_upstream_models_only() {
        let c = DiktatConfig::default();
        assert!(c.model_download_base_url.is_none());
        assert!(c.delete_audio_after_transcription);
        assert_eq!(c.transcript_retention_days, 0);
        assert_eq!(
            c.whisper_model_urls("small"),
            vec!["https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.bin"]
        );
        assert_eq!(
            c.parakeet_model_base_urls("p", "https://upstream.invalid/p/"),
            vec!["https://upstream.invalid/p".to_string()]
        );
    }

    #[test]
    fn mirror_comes_first() {
        let raw: RawConfig = serde_json::from_str(
            r#"{"modelDownloadBaseUrl":"https://mirror.invalid/m/","transcriptRetentionDays":30}"#,
        )
        .unwrap();
        let c = DiktatConfig::from_raw(raw, "test".into());
        assert_eq!(c.transcript_retention_days, 30);
        let urls = c.whisper_model_urls("tiny");
        assert_eq!(urls[0], "https://mirror.invalid/m/whisper/ggml-tiny.bin");
        assert_eq!(urls.len(), 2);
        assert_eq!(
            c.parakeet_model_base_urls("p", "https://up.invalid/p")[0],
            "https://mirror.invalid/m/parakeet/p"
        );
    }
}
