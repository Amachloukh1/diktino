//! App-specific native code (on top of Meetily): configuration, AI provider,
//! AI text tasks, speakers and retention. Kept separate from the upstream
//! Meetily modules so the fork stays easy to rebase.

pub mod ai;
pub mod client;
pub mod config;
pub mod retention;
pub mod speaker_names;
pub mod speakers;

use crate::i18n::tr;
use crate::summary::CustomOpenAIConfig;
use serde::Serialize;
use sqlx::SqlitePool;
use tauri::{AppHandle, Manager, Runtime};

/// Provider id used by the upstream summary pipeline for the user's AI.
pub const SUMMARY_PROVIDER: &str = "custom-openai";

/// The upstream summary pipeline always uses the AI chosen in Settings → AI.
pub fn enforced_summary_provider() -> (String, String) {
    (SUMMARY_PROVIDER.to_string(), ai::current().model)
}

/// Custom-OpenAI config for the AI chosen in Settings → AI.
pub fn summary_openai_config() -> CustomOpenAIConfig {
    let settings = ai::current();
    CustomOpenAIConfig {
        endpoint: settings.base_url.clone(),
        api_key: ai::api_key(&settings.provider),
        model: settings.model.clone(),
        max_tokens: None,
        temperature: None,
        top_p: None,
    }
}

/// Persist the summary provider into the settings table so the UI and all
/// summary code paths see a consistent configuration.
pub async fn sync_summary_settings(pool: &SqlitePool) {
    use crate::database::repositories::setting::SettingsRepository;

    let whisper_model = match SettingsRepository::get_model_config(pool).await {
        Ok(Some(s)) if !s.whisper_model.is_empty() => s.whisper_model,
        _ => "large-v3-turbo".to_string(),
    };
    let (provider, model) = enforced_summary_provider();
    if let Err(e) =
        SettingsRepository::save_model_config(pool, &provider, &model, &whisper_model, None).await
    {
        log::warn!("app: could not store summary provider: {}", e);
        return;
    }
    if let Err(e) = SettingsRepository::save_custom_openai_config(pool, &summary_openai_config()).await
    {
        log::warn!("app: could not store summary endpoint: {}", e);
    }
}

/// Start-up work. Called from `lib.rs` setup after the DB is initialised.
pub fn on_startup<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    tauri::async_runtime::block_on(async move {
        if let Some(state) = app.try_state::<crate::state::AppState>() {
            sync_summary_settings(state.db_manager.pool()).await;
        }
        retention::apply_transcript_retention(&app).await;
        retention::cleanup_temp_audio(&app).await;
    });
}

/// Called on app exit.
pub fn on_exit<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    tauri::async_runtime::block_on(async move {
        retention::cleanup_temp_audio(&app).await;
    });
}

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiktatConfigView {
    model_mirror: bool,
    delete_audio_after_transcription: bool,
    transcript_retention_days: u32,
    ai_provider: String,
    ai_model: String,
    ai_enabled: bool,
}

/// Non-secret view of the configuration for the UI.
#[tauri::command]
pub fn diktat_get_config() -> DiktatConfigView {
    let cfg = config::current();
    let ai = ai::current();
    DiktatConfigView {
        model_mirror: cfg.model_download_base_url.is_some(),
        delete_audio_after_transcription: cfg.delete_audio_after_transcription,
        transcript_retention_days: cfg.transcript_retention_days,
        ai_enabled: ai.enabled(),
        ai_provider: ai.provider,
        ai_model: ai.model,
    }
}

/// Run an AI text task (`verbessern`, `zusammenfassung`, `protokoll`, `ueberarbeiten`).
/// Returns Markdown. Errors are user-facing messages in the interface language.
#[tauri::command]
pub async fn diktat_task(
    task: String,
    text: String,
    language: Option<String>,
    mode: Option<String>,
) -> Result<String, String> {
    let language = language
        .filter(|l| !l.trim().is_empty())
        .unwrap_or_else(crate::i18n::current);
    let mode = mode.filter(|m| m == "woertlich" || m == "hochdeutsch");
    client::run_task(&task, &text, &language, mode.as_deref()).await
}

/// Stored Zusammenfassung / Protokoll results of a meeting (Markdown).
#[tauri::command]
pub async fn diktat_get_ai_results(
    state: tauri::State<'_, crate::state::AppState>,
    meeting_id: String,
) -> Result<Vec<crate::database::repositories::diktat_ai_result::DiktatAiResult>, String> {
    use crate::database::repositories::diktat_ai_result::DiktatAiResultsRepository;
    DiktatAiResultsRepository::get_for_meeting(state.db_manager.pool(), &meeting_id)
        .await
        .map_err(|e| {
            log::error!("diktat: could not load AI results: {}", e);
            tr("Die gespeicherten Texte konnten nicht geladen werden.")
        })
}

/// Store (or, with empty `markdown`, remove) the last Zusammenfassung / Protokoll
/// of a meeting. The text may have been edited by the user.
#[tauri::command]
pub async fn diktat_save_ai_result(
    state: tauri::State<'_, crate::state::AppState>,
    meeting_id: String,
    task: String,
    markdown: String,
) -> Result<(), String> {
    use crate::database::repositories::diktat_ai_result::{
        DiktatAiResultsRepository, MAX_MARKDOWN_BYTES,
    };
    if !DiktatAiResultsRepository::is_stored_task(&task) {
        return Err(tr("Dieser Text kann nicht gespeichert werden."));
    }
    if markdown.len() > MAX_MARKDOWN_BYTES {
        return Err(tr("Der Text ist zu lang zum Speichern."));
    }
    let pool = state.db_manager.pool();
    let result = if markdown.trim().is_empty() {
        DiktatAiResultsRepository::delete(pool, &meeting_id, &task)
            .await
            .map(|_| true)
    } else {
        DiktatAiResultsRepository::upsert(pool, &meeting_id, &task, &markdown).await
    };
    match result {
        Ok(true) => Ok(()),
        Ok(false) => Err(tr("Die Besprechung wurde nicht gefunden.")),
        Err(e) => {
            log::error!("diktat: could not store AI result: {}", e);
            Err(tr("Der Text konnte nicht gespeichert werden."))
        }
    }
}

/// File types the export command may write.
const EXPORT_TYPES: &[(&str, &str)] = &[
    ("docx", "Word-Dokument"),
    ("txt", "Textdatei"),
    ("md", "Markdown"),
];
const MAX_EXPORT_BYTES: usize = 20 * 1024 * 1024;

/// Replace characters that are not allowed in Windows/macOS/Linux file names.
fn sanitize_file_stem(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    let mut stem: String = trimmed.chars().take(120).collect();
    if stem.is_empty() {
        stem = "Export".to_string();
    }
    stem
}

/// Ask the user where to save an exported Protokoll / Zusammenfassung and write
/// `data` there. Returns the chosen path, or `None` if the user cancelled.
/// Native so it does not depend on frontend fs/dialog permissions.
#[tauri::command]
pub async fn diktat_save_export<R: Runtime>(
    app: AppHandle<R>,
    suggested_name: String,
    extension: String,
    data: Vec<u8>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;

    let extension = extension.trim().trim_start_matches('.').to_ascii_lowercase();
    let Some((ext, label)) = EXPORT_TYPES.iter().find(|(e, _)| *e == extension) else {
        return Err(tr("Dieses Dateiformat wird nicht unterstützt."));
    };
    if data.len() > MAX_EXPORT_BYTES {
        return Err(tr("Die Datei ist zu groß."));
    }
    let file_name = format!("{}.{}", sanitize_file_stem(&suggested_name), ext);
    let label = tr(label);
    let ext = ext.to_string();

    let app_clone = app.clone();
    let chosen = tokio::task::spawn_blocking(move || {
        let mut dialog = app_clone
            .dialog()
            .file()
            .set_title(tr("Speichern unter"))
            .set_file_name(&file_name)
            .add_filter(&label, &[ext.as_str()]);
        if let Ok(dir) = app_clone.path().document_dir() {
            dialog = dialog.set_directory(dir);
        }
        dialog.blocking_save_file()
    })
    .await
    .map_err(|_| tr("Der Speichern-Dialog konnte nicht geöffnet werden."))?;

    let Some(chosen) = chosen else {
        return Ok(None);
    };
    let mut path = chosen
        .into_path()
        .map_err(|_| tr("Der gewählte Speicherort wird nicht unterstützt."))?;
    if path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()) != Some(extension.clone()) {
        let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
        name.push(format!(".{}", extension));
        path.set_file_name(name);
    }
    tokio::fs::write(&path, &data).await.map_err(|e| {
        log::warn!("diktat: export write failed: {}", e.kind());
        tr("Die Datei konnte nicht gespeichert werden. Bitte wählen Sie einen anderen Ort.")
    })?;
    Ok(Some(path.display().to_string()))
}

#[cfg(test)]
mod tests {
    use super::sanitize_file_stem;

    #[test]
    fn export_file_names_are_sanitized() {
        assert_eq!(sanitize_file_stem("Protokoll: Team/Sitzung 01.12."), "Protokoll_ Team_Sitzung 01.12");
        assert_eq!(sanitize_file_stem("  ..  "), "Export");
        assert_eq!(sanitize_file_stem(&"a".repeat(300)).len(), 120);
    }
}
