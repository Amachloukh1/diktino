//! AI provider chosen by the user (personal version).
//!
//! Every provider is called through the OpenAI-compatible
//! `POST {baseUrl}/chat/completions` API: Google Gemini (AI Studio key, free
//! tier), OpenAI, DeepSeek, OpenRouter, Mistral, Groq, local Ollama / LM Studio
//! or any other compatible server. The non-secret settings are stored in
//! `ai-settings.json` in the app config dir; the API key is stored in the
//! operating system's credential store (Windows Credential Manager, macOS
//! Keychain, Secret Service on Linux), with a file fallback when no credential
//! store is available.

use crate::i18n::{tr, trf};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};
use std::time::Duration;
use tauri::{AppHandle, Manager, Runtime};

const SETTINGS_FILE: &str = "ai-settings.json";
const KEY_FALLBACK_FILE: &str = "ai-key.json";
const KEYRING_SERVICE: &str = "diktino-ai";

/// A provider preset shown in the settings.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderPreset {
    pub id: &'static str,
    pub name: &'static str,
    pub base_url: &'static str,
    pub default_model: &'static str,
    pub needs_key: bool,
    pub key_url: &'static str,
    pub local: bool,
}

pub const PRESETS: &[ProviderPreset] = &[
    ProviderPreset {
        id: "gemini",
        name: "Google Gemini",
        base_url: "https://generativelanguage.googleapis.com/v1beta/openai",
        default_model: "gemini-3.8-flash",
        needs_key: true,
        key_url: "https://aistudio.google.com/apikey",
        local: false,
    },
    ProviderPreset {
        id: "openai",
        name: "OpenAI",
        base_url: "https://api.openai.com/v1",
        default_model: "gpt-5-mini",
        needs_key: true,
        key_url: "https://platform.openai.com/api-keys",
        local: false,
    },
    ProviderPreset {
        id: "deepseek",
        name: "DeepSeek",
        base_url: "https://api.deepseek.com",
        default_model: "deepseek-flash",
        needs_key: true,
        key_url: "https://platform.deepseek.com/api_keys",
        local: false,
    },
    ProviderPreset {
        id: "openrouter",
        name: "OpenRouter",
        base_url: "https://openrouter.ai/api/v1",
        default_model: "",
        needs_key: true,
        key_url: "https://openrouter.ai/keys",
        local: false,
    },
    ProviderPreset {
        id: "mistral",
        name: "Mistral AI",
        base_url: "https://api.mistral.ai/v1",
        default_model: "mistral-small-latest",
        needs_key: true,
        key_url: "https://console.mistral.ai/api-keys",
        local: false,
    },
    ProviderPreset {
        id: "groq",
        name: "Groq",
        base_url: "https://api.groq.com/openai/v1",
        default_model: "",
        needs_key: true,
        key_url: "https://console.groq.com/keys",
        local: false,
    },
    ProviderPreset {
        id: "ollama",
        name: "Ollama",
        base_url: "http://localhost:11434/v1",
        default_model: "",
        needs_key: false,
        key_url: "https://ollama.com/download",
        local: true,
    },
    ProviderPreset {
        id: "lmstudio",
        name: "LM Studio",
        base_url: "http://localhost:1234/v1",
        default_model: "",
        needs_key: false,
        key_url: "https://lmstudio.ai",
        local: true,
    },
    ProviderPreset {
        id: "custom",
        name: "OpenAI-compatible",
        base_url: "",
        default_model: "",
        needs_key: false,
        key_url: "",
        local: false,
    },
];

pub fn preset(id: &str) -> Option<&'static ProviderPreset> {
    PRESETS.iter().find(|p| p.id == id)
}

/// Non-secret AI settings. `provider == "none"` disables all AI functions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AiSettings {
    pub provider: String,
    pub base_url: String,
    pub model: String,
    /// 0.0–2.0; `None` uses the task default.
    pub temperature: Option<f32>,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            provider: "none".into(),
            base_url: String::new(),
            model: String::new(),
            temperature: None,
        }
    }
}

impl AiSettings {
    pub fn enabled(&self) -> bool {
        self.provider != "none" && !self.base_url.trim().is_empty() && !self.model.trim().is_empty()
    }

    fn normalized(mut self) -> Result<Self, String> {
        self.provider = self.provider.trim().to_string();
        if self.provider.is_empty() {
            self.provider = "none".into();
        }
        if self.provider != "none" && preset(&self.provider).is_none() {
            return Err(tr("Unbekannter KI-Anbieter."));
        }
        self.base_url = self.base_url.trim().trim_end_matches('/').to_string();
        self.model = self.model.trim().to_string();
        if self.provider != "none" {
            if !(self.base_url.starts_with("https://") || self.base_url.starts_with("http://")) {
                return Err(tr("Die Adresse muss mit http:// oder https:// beginnen."));
            }
            if self.model.is_empty() {
                return Err(tr("Bitte ein Modell angeben."));
            }
        }
        self.temperature = self.temperature.map(|t| t.clamp(0.0, 2.0));
        Ok(self)
    }
}

// ---------------------------------------------------------------------------
// Storage
// ---------------------------------------------------------------------------

static CONFIG_DIR: OnceLock<PathBuf> = OnceLock::new();

fn settings_cell() -> &'static RwLock<AiSettings> {
    static S: OnceLock<RwLock<AiSettings>> = OnceLock::new();
    S.get_or_init(|| RwLock::new(AiSettings::default()))
}

pub fn current() -> AiSettings {
    settings_cell().read().map(|s| s.clone()).unwrap_or_default()
}

pub fn init<R: Runtime>(app: &AppHandle<R>) {
    let Ok(dir) = app.path().app_config_dir() else {
        log::warn!("ai: no app config dir, AI settings are not persisted");
        return;
    };
    let _ = CONFIG_DIR.set(dir.clone());
    let loaded = std::fs::read_to_string(dir.join(SETTINGS_FILE))
        .ok()
        .and_then(|t| serde_json::from_str::<AiSettings>(t.trim_start_matches('\u{feff}')).ok())
        .and_then(|s| s.normalized().ok())
        .unwrap_or_default();
    log::info!(
        "ai: provider={}, endpoint={}, model_set={}",
        loaded.provider,
        crate::utils::url_origin_for_log(&loaded.base_url),
        !loaded.model.is_empty()
    );
    if let Ok(mut s) = settings_cell().write() {
        *s = loaded;
    }
}

fn save_settings(settings: &AiSettings) -> Result<(), String> {
    let dir = CONFIG_DIR.get().ok_or_else(|| tr("Die Einstellungen konnten nicht gespeichert werden."))?;
    std::fs::create_dir_all(dir)
        .and_then(|_| {
            std::fs::write(
                dir.join(SETTINGS_FILE),
                serde_json::to_string_pretty(settings).unwrap_or_default(),
            )
        })
        .map_err(|e| {
            log::error!("ai: could not save settings: {}", e);
            tr("Die Einstellungen konnten nicht gespeichert werden.")
        })?;
    if let Ok(mut s) = settings_cell().write() {
        *s = settings.clone();
    }
    Ok(())
}

fn keyring_entry(provider: &str) -> Option<keyring::Entry> {
    keyring::Entry::new(KEYRING_SERVICE, provider).ok()
}

fn fallback_path() -> Option<PathBuf> {
    CONFIG_DIR.get().map(|d| d.join(KEY_FALLBACK_FILE))
}

fn read_fallback() -> serde_json::Map<String, serde_json::Value> {
    fallback_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn write_fallback(map: &serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
    let path = fallback_path().ok_or_else(|| tr("Der API-Schlüssel konnte nicht gespeichert werden."))?;
    if map.is_empty() {
        let _ = std::fs::remove_file(&path);
        return Ok(());
    }
    std::fs::write(&path, serde_json::to_string(map).unwrap_or_default())
        .map_err(|_| tr("Der API-Schlüssel konnte nicht gespeichert werden."))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// API key for a provider, or `None`.
pub fn api_key(provider: &str) -> Option<String> {
    if let Some(entry) = keyring_entry(provider) {
        match entry.get_password() {
            Ok(k) if !k.trim().is_empty() => return Some(k),
            Ok(_) | Err(keyring::Error::NoEntry) => {}
            Err(e) => log::warn!("ai: credential store not readable ({}), using file fallback", e),
        }
    }
    read_fallback()
        .get(provider)
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .filter(|k| !k.trim().is_empty())
}

/// Store (or with an empty key, delete) the API key of a provider.
pub fn set_api_key(provider: &str, key: &str) -> Result<(), String> {
    let key = key.trim();
    let mut fallback = read_fallback();
    let had_fallback = fallback.remove(provider).is_some();
    if key.is_empty() {
        if let Some(entry) = keyring_entry(provider) {
            let _ = entry.delete_credential();
        }
        return if had_fallback { write_fallback(&fallback) } else { Ok(()) };
    }
    let stored_in_keyring = keyring_entry(provider)
        .map(|e| e.set_password(key))
        .map(|r| match r {
            Ok(()) => true,
            Err(e) => {
                log::warn!("ai: credential store not writable ({}), using file fallback", e);
                false
            }
        })
        .unwrap_or(false)
        // Read back: some Linux setups accept the write but lose the secret.
        && keyring_entry(provider)
            .and_then(|e| e.get_password().ok())
            .as_deref()
            == Some(key);
    if stored_in_keyring {
        if had_fallback {
            write_fallback(&fallback)?;
        }
        return Ok(());
    }
    fallback.insert(provider.to_string(), serde_json::Value::String(key.to_string()));
    write_fallback(&fallback)
}

// ---------------------------------------------------------------------------
// HTTP client
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct ChatMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: Vec<ChatMessage<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    stream: bool,
}

#[derive(Deserialize)]
struct ChatResponse {
    choices: Vec<ChatChoice>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: Option<ChatResponseMessage>,
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct ChatResponseMessage {
    content: Option<String>,
}

pub fn not_configured_message() -> String {
    tr("Es ist keine KI eingerichtet. Diktat und Transkription funktionieren trotzdem. Unter Einstellungen → KI können Sie einen Anbieter wählen.")
}

pub fn offline_message() -> String {
    tr("Die KI ist nicht erreichbar. Bitte Internetverbindung bzw. den lokalen KI-Server prüfen. Diktat und Transkription funktionieren weiter.")
}

fn status_message(status: u16, body: &str) -> String {
    let detail = extract_error_detail(body);
    let base = match status {
        400 => tr("Die KI hat die Anfrage abgelehnt. Bitte Modellname prüfen."),
        401 | 403 => tr("Der API-Schlüssel wurde abgelehnt. Bitte unter Einstellungen → KI prüfen."),
        404 => tr("Adresse oder Modell nicht gefunden. Bitte unter Einstellungen → KI prüfen."),
        413 => tr("Der Text ist zu lang für die KI-Funktion."),
        429 => tr("Das Limit des KI-Anbieters ist erreicht. Bitte später erneut versuchen."),
        500..=599 => tr("Der KI-Anbieter hat gerade eine Störung. Bitte später erneut versuchen."),
        _ => offline_message(),
    };
    match detail {
        Some(d) => format!("{} ({})", base, d),
        None => base,
    }
}

/// Short provider error text (`{"error":{"message":…}}` or `{"error":"…"}`), never content.
fn extract_error_detail(body: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let msg = v
        .get("error")
        .and_then(|e| e.get("message").and_then(|m| m.as_str()).or_else(|| e.as_str()))
        .or_else(|| v.get("message").and_then(|m| m.as_str()))
        .or_else(|| v.get("detail").and_then(|m| m.as_str()))?;
    let msg: String = msg.trim().chars().take(200).collect();
    (!msg.is_empty()).then_some(msg)
}

/// True for an address on this computer (Ollama, LM Studio …).
fn is_local_url(base_url: &str) -> bool {
    let rest = base_url.split("://").nth(1).unwrap_or(base_url);
    let host_port = rest.split('/').next().unwrap_or("");
    let host = if host_port.starts_with('[') {
        host_port.split(']').next().unwrap_or("").trim_start_matches('[')
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    let host = host.to_ascii_lowercase();
    host == "localhost" || host.ends_with(".localhost") || host.starts_with("127.") || host == "::1"
}

fn build_client(timeout_secs: u64, base_url: &str) -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder()
        .user_agent(super::config::USER_AGENT)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(timeout_secs));
    // A system proxy must never be used for a local AI on this computer.
    if is_local_url(base_url) {
        builder = builder.no_proxy();
    }
    builder.build().map_err(|_| offline_message())
}

fn auth_headers(settings: &AiSettings, key_override: Option<&str>) -> reqwest::header::HeaderMap {
    let mut headers = reqwest::header::HeaderMap::new();
    let key = key_override
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty())
        .or_else(|| api_key(&settings.provider));
    if let Some(key) = key {
        if let Ok(v) = reqwest::header::HeaderValue::from_str(&format!("Bearer {}", key.trim())) {
            headers.insert(reqwest::header::AUTHORIZATION, v);
        }
    }
    if settings.provider == "openrouter" {
        headers.insert("X-Title", reqwest::header::HeaderValue::from_static("Diktino"));
    }
    headers
}

/// One chat completion with a system and a user message.
pub async fn chat(
    settings: &AiSettings,
    key_override: Option<&str>,
    system: &str,
    user: &str,
    temperature: f32,
) -> Result<String, String> {
    if !settings.enabled() {
        return Err(not_configured_message());
    }
    let url = format!("{}/chat/completions", settings.base_url);
    let client = build_client(300, &settings.base_url)?;
    let request = ChatRequest {
        model: &settings.model,
        messages: vec![
            ChatMessage { role: "system", content: system },
            ChatMessage { role: "user", content: user },
        ],
        temperature: Some(settings.temperature.unwrap_or(temperature)),
        stream: false,
    };
    let mut request = request;
    let mut retried_without_temperature = false;
    let (status, body) = loop {
        let response = client
            .post(&url)
            .headers(auth_headers(settings, key_override))
            .json(&request)
            .send()
            .await
            .map_err(|e| {
                // Never log the request body (private content).
                log::warn!(
                    "ai: request failed (provider={}, connect={}, timeout={})",
                    settings.provider,
                    e.is_connect(),
                    e.is_timeout()
                );
                if e.is_timeout() {
                    tr("Die KI hat zu lange nicht geantwortet. Bitte erneut versuchen.")
                } else {
                    offline_message()
                }
            })?;
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        // Some models (e.g. OpenAI reasoning models) only accept the default temperature.
        if status.as_u16() == 400
            && !retried_without_temperature
            && body.to_lowercase().contains("temperature")
        {
            retried_without_temperature = true;
            request.temperature = None;
            continue;
        }
        break (status, body);
    };
    if !status.is_success() {
        log::warn!("ai: provider={} returned HTTP {}", settings.provider, status.as_u16());
        return Err(status_message(status.as_u16(), &body));
    }
    let parsed: ChatResponse = serde_json::from_str(&body).map_err(|_| {
        log::warn!("ai: provider={} returned an unexpected answer", settings.provider);
        tr("Die Antwort der KI war ungültig. Bitte Adresse und Modell prüfen.")
    })?;
    let choice = parsed.choices.into_iter().next();
    let finish = choice.as_ref().and_then(|c| c.finish_reason.clone());
    let text = choice
        .and_then(|c| c.message)
        .and_then(|m| m.content)
        .map(|t| strip_think(&t).trim().to_string())
        .unwrap_or_default();
    if text.is_empty() {
        if finish.as_deref() == Some("content_filter") {
            return Err(tr("Die KI hat diesen Text aus Sicherheitsgründen nicht bearbeitet."));
        }
        return Err(tr("Die KI hat keine Antwort geliefert."));
    }
    Ok(text)
}

/// Remove `<think>…</think>` blocks that some local reasoning models print.
fn strip_think(text: &str) -> String {
    let mut out = text.to_string();
    while let (Some(start), Some(end)) = (out.find("<think>"), out.find("</think>")) {
        if end < start {
            break;
        }
        out.replace_range(start..end + "</think>".len(), "");
    }
    out
}

#[derive(Deserialize)]
struct ModelList {
    data: Vec<ModelEntry>,
}

#[derive(Deserialize)]
struct ModelEntry {
    id: String,
}

/// Models offered by the endpoint (`GET {baseUrl}/models`).
pub async fn list_models(settings: &AiSettings, key_override: Option<&str>) -> Result<Vec<String>, String> {
    let url = format!("{}/models", settings.base_url);
    let response = build_client(20, &settings.base_url)?
        .get(&url)
        .headers(auth_headers(settings, key_override))
        .send()
        .await
        .map_err(|_| offline_message())?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(status_message(status.as_u16(), &body));
    }
    let list: ModelList = serde_json::from_str(&body)
        .map_err(|_| tr("Die Modellliste konnte nicht gelesen werden."))?;
    let mut ids: Vec<String> = list
        .data
        .into_iter()
        .map(|m| m.id.trim_start_matches("models/").to_string())
        .filter(|id| { let l = id.to_ascii_lowercase(); !l.contains("embed") && !l.contains("tts") && !l.contains("whisper") })
        .collect();
    ids.sort();
    ids.dedup();
    Ok(ids)
}

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSettingsView {
    settings: AiSettings,
    has_key: bool,
    presets: Vec<ProviderPreset>,
}

#[tauri::command]
pub fn ai_get_settings() -> AiSettingsView {
    let settings = current();
    AiSettingsView {
        has_key: api_key(&settings.provider).is_some(),
        settings,
        presets: PRESETS.to_vec(),
    }
}

#[tauri::command]
pub fn ai_has_key(provider: String) -> bool {
    api_key(&provider).is_some()
}

/// Save the settings. `api_key`: `None` keeps the stored key, `Some("")` deletes it.
#[tauri::command]
pub fn ai_save_settings(settings: AiSettings, api_key: Option<String>) -> Result<AiSettingsView, String> {
    let settings = settings.normalized()?;
    if let Some(key) = api_key {
        if settings.provider != "none" {
            set_api_key(&settings.provider, &key)?;
        }
    }
    save_settings(&settings)?;
    log::info!(
        "ai: settings saved provider={}, endpoint={}",
        settings.provider,
        crate::utils::url_origin_for_log(&settings.base_url)
    );
    Ok(ai_get_settings())
}

/// Try the given settings (not saved) with a tiny request. `api_key` `None`
/// uses the stored key.
#[tauri::command]
pub async fn ai_test_connection(settings: AiSettings, api_key: Option<String>) -> Result<String, String> {
    let settings = settings.normalized()?;
    if settings.provider == "none" {
        return Err(not_configured_message());
    }
    let started = std::time::Instant::now();
    let result = chat(&settings, api_key.as_deref(), "Reply with the single word: OK", "Test", 0.0).await;
    result.map(|_| {
        trf(
            "Verbindung erfolgreich ({0} s).",
            &[&format!("{:.1}", started.elapsed().as_secs_f32())],
        )
    })
}

#[tauri::command]
pub async fn ai_list_models(settings: AiSettings, api_key: Option<String>) -> Result<Vec<String>, String> {
    let mut settings = settings;
    settings.base_url = settings.base_url.trim().trim_end_matches('/').to_string();
    if !(settings.base_url.starts_with("https://") || settings.base_url.starts_with("http://")) {
        return Err(tr("Die Adresse muss mit http:// oder https:// beginnen."));
    }
    list_models(&settings, api_key.as_deref()).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_validation() {
        assert!(!AiSettings::default().enabled());
        let s = AiSettings {
            provider: "ollama".into(),
            base_url: "http://localhost:11434/v1/".into(),
            model: " llama3.2 ".into(),
            temperature: Some(5.0),
        }
        .normalized()
        .unwrap();
        assert_eq!(s.base_url, "http://localhost:11434/v1");
        assert_eq!(s.model, "llama3.2");
        assert_eq!(s.temperature, Some(2.0));
        assert!(s.enabled());
        assert!(AiSettings { provider: "x".into(), ..Default::default() }.normalized().is_err());
        assert!(AiSettings {
            provider: "custom".into(),
            base_url: "ftp://x".into(),
            model: "m".into(),
            temperature: None
        }
        .normalized()
        .is_err());
    }

    #[test]
    fn think_blocks_are_removed() {
        assert_eq!(strip_think("<think>abc</think>\nHallo"), "\nHallo");
        assert_eq!(strip_think("Hallo"), "Hallo");
    }

    #[test]
    fn local_urls_are_recognised() {
        assert!(is_local_url("http://localhost:11434/v1"));
        assert!(is_local_url("http://127.0.0.1:1234/v1"));
        assert!(is_local_url("http://[::1]:8080/v1"));
        assert!(!is_local_url("https://api.openai.com/v1"));
        assert!(!is_local_url("https://localhost.example.com/v1"));
    }

    /// Minimal OpenAI-compatible server on 127.0.0.1 answering `responses` in order.
    async fn mock_server(responses: Vec<(u16, String)>) -> (String, tokio::task::JoinHandle<Vec<String>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let mut requests = Vec::new();
            for (status, body) in responses {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                loop {
                    let n = sock.read(&mut tmp).await.unwrap();
                    if n == 0 { break; }
                    buf.extend_from_slice(&tmp[..n]);
                    let text = String::from_utf8_lossy(&buf).to_string();
                    if let Some(end) = text.find("\r\n\r\n") {
                        let len = text[..end]
                            .lines()
                            .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0)))
                            .unwrap_or(0);
                        if buf.len() >= end + 4 + len { break; }
                    }
                }
                requests.push(String::from_utf8_lossy(&buf).to_string());
                let reply = format!(
                    "HTTP/1.1 {} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    status, body.len(), body
                );
                sock.write_all(reply.as_bytes()).await.unwrap();
                let _ = sock.shutdown().await;
            }
            requests
        });
        (format!("http://{}/v1", addr), handle)
    }

    fn mock_settings(base_url: &str) -> AiSettings {
        AiSettings { provider: "custom".into(), base_url: base_url.into(), model: "test-model".into(), temperature: None }
    }

    #[tokio::test]
    async fn chat_against_openai_compatible_server() {
        let answer = r#"{"choices":[{"message":{"role":"assistant","content":"<think>x</think>Guten Tag."},"finish_reason":"stop"}]}"#;
        let (url, server) = mock_server(vec![
            (400, r#"{"error":{"message":"Unsupported value: 'temperature'"}}"#.into()),
            (200, answer.into()),
        ])
        .await;
        let text = chat(&mock_settings(&url), Some("sk-test"), "SYSTEM", "guten tag", 0.2).await.unwrap();
        assert_eq!(text, "Guten Tag.");
        let requests = server.await.unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests[0].starts_with("POST /v1/chat/completions"));
        assert!(requests[0].to_ascii_lowercase().contains("authorization: bearer sk-test"));
        assert!(requests[0].contains("\"temperature\""));
        assert!(!requests[1].contains("\"temperature\""), "retry must drop the temperature");
        assert!(requests[1].contains("\"model\":\"test-model\""));
    }

    #[tokio::test]
    async fn chat_reports_a_wrong_key() {
        let (url, _server) = mock_server(vec![(401, r#"{"error":{"message":"Invalid API key"}}"#.into())]).await;
        let err = chat(&mock_settings(&url), Some("bad"), "S", "U", 0.2).await.unwrap_err();
        assert!(!err.is_empty());
    }

    #[tokio::test]
    async fn models_are_listed_and_filtered() {
        let body = r#"{"data":[{"id":"models/gemini-x"},{"id":"text-embedding-3"},{"id":"llama3.2"},{"id":"whisper-1"}]}"#;
        let (url, _server) = mock_server(vec![(200, body.into())]).await;
        let models = list_models(&mock_settings(&url), None).await.unwrap();
        assert_eq!(models, vec!["gemini-x".to_string(), "llama3.2".to_string()]);
    }

    #[test]
    fn error_detail_is_short() {
        let body = r#"{"error":{"message":"Invalid API key"}}"#;
        assert_eq!(extract_error_detail(body).as_deref(), Some("Invalid API key"));
        assert_eq!(extract_error_detail("<html>"), None);
    }
}
