//! Audio and transcript retention for Diktino.
//!
//! - Delete a meeting's audio after its transcript has been persisted to the DB
//!   (only when `deleteAudioAfterTranscription` is true).
//! - Delete leftover temporary / partial audio on start and exit.
//! - Delete meetings (DB rows + meeting folder) older than `transcriptRetentionDays`.
//!
//! Safety rules: we only ever delete inside folders that look like meeting folders
//! created by this app (they contain `metadata.json` or `transcripts.json`), and
//! never the user's original file selected for import.

use super::config;
use crate::database::repositories::meeting::MeetingsRepository;
use chrono::{Duration as ChronoDuration, Utc};
use sqlx::SqlitePool;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, Runtime};

pub const AUDIO_EXTENSIONS: &[&str] = &[
    "mp4", "m4a", "wav", "mp3", "flac", "ogg", "mkv", "webm", "wma", "aac", "opus",
];
const CHECKPOINTS_DIR: &str = ".checkpoints";
const DECODE_TEMP_PREFIXES: &[&str] = &[".diktat_decode_", ".meetily_decode_"];

fn is_audio_file(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| AUDIO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
            .unwrap_or(false)
}

/// A folder is treated as an app-created meeting folder only if it has our marker files.
pub fn is_meeting_folder(folder: &Path) -> bool {
    folder.is_dir()
        && (folder.join("metadata.json").is_file() || folder.join("transcripts.json").is_file())
}

/// Delete audio files (top level) and the partial-audio checkpoint dir of one meeting folder.
/// Returns the number of removed entries.
pub fn delete_audio_in_meeting_folder(folder: &Path) -> usize {
    if !is_meeting_folder(folder) {
        log::warn!("diktat: skipping audio deletion, not a meeting folder");
        return 0;
    }
    let mut removed = 0;
    if let Ok(entries) = std::fs::read_dir(folder) {
        for entry in entries.flatten() {
            let path = entry.path();
            if is_audio_file(&path) {
                match std::fs::remove_file(&path) {
                    Ok(()) => removed += 1,
                    Err(e) => log::warn!("diktat: could not delete audio file: {}", e),
                }
            }
        }
    }
    let checkpoints = folder.join(CHECKPOINTS_DIR);
    if checkpoints.is_dir() {
        match std::fs::remove_dir_all(&checkpoints) {
            Ok(()) => removed += 1,
            Err(e) => log::warn!("diktat: could not delete checkpoints: {}", e),
        }
    }
    removed
}

/// Call after a transcript has been committed to the database.
/// Deletes the meeting's audio when the config asks for it. Never fails the caller.
pub async fn on_transcript_persisted(folder_path: Option<String>) {
    if !config::current().delete_audio_after_transcription {
        return;
    }
    let Some(folder) = folder_path.filter(|p| !p.trim().is_empty()) else {
        return;
    };
    let folder = PathBuf::from(folder);
    match tokio::task::spawn_blocking(move || delete_audio_in_meeting_folder(&folder)).await {
        Ok(n) => log::info!("diktat: deleted {} audio item(s) after transcription", n),
        Err(e) => log::warn!("diktat: audio deletion task failed: {}", e),
    }
}

/// The live transcription of a meeting produced no text: transcribe the saved
/// recording once more in the background (batch VAD + local engine, like an
/// imported file), then apply the normal audio deletion. Emits the usual
/// `retranscription-complete` / `retranscription-error` events.
pub fn fallback_transcription<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    meeting_id: String,
    folder: String,
    provider: Option<String>,
    model: Option<String>,
) {
    tauri::async_runtime::spawn(async move {
        log::info!("diktat: live transcript empty, transcribing the saved recording");
        let language = crate::get_language_preference_internal();
        match crate::audio::retranscription::start_retranscription(
            app,
            meeting_id,
            folder.clone(),
            language,
            model,
            provider,
        )
        .await
        {
            Ok(r) => log::info!("diktat: fallback transcription produced {} segment(s)", r.segments_count),
            Err(e) => log::warn!("diktat: fallback transcription failed: {}", e),
        }
        on_transcript_persisted(Some(folder)).await;
    });
}

/// A live meeting transcript was saved: label the speakers from the recording
/// in the background ("Sprecher 1", "Sprecher 2", …), then apply the normal
/// audio deletion. The UI is told via `speakers-updated`.
pub fn label_speakers_then_cleanup<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    meeting_id: String,
    folder_path: Option<String>,
) {
    tauri::async_runtime::spawn(async move {
        super::speakers::label_meeting_speakers_logged(&app, &meeting_id, None).await;
        on_transcript_persisted(folder_path).await;
    });
}

/// Same as [`on_transcript_persisted`], resolving the folder from the meeting id.
pub async fn on_meeting_transcript_persisted(pool: &SqlitePool, meeting_id: &str) {
    if !config::current().delete_audio_after_transcription {
        return;
    }
    let folder: Option<String> =
        match sqlx::query_scalar::<_, Option<String>>("SELECT folder_path FROM meetings WHERE id = ?")
            .bind(meeting_id)
            .fetch_optional(pool)
            .await
        {
            Ok(row) => row.flatten(),
            Err(e) => {
                log::warn!("diktat: could not look up meeting folder: {}", e);
                None
            }
        };
    on_transcript_persisted(folder).await;
}

async fn recordings_root<R: Runtime>(app: &AppHandle<R>) -> PathBuf {
    match crate::audio::recording_preferences::load_recording_preferences(app).await {
        Ok(prefs) => prefs.save_folder,
        Err(_) => crate::audio::recording_preferences::get_default_recordings_folder(),
    }
}

fn cleanup_decode_temp_files() -> usize {
    let mut removed = 0;
    if let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if DECODE_TEMP_PREFIXES.iter().any(|p| name.starts_with(p)) {
                let path = entry.path();
                let res = if path.is_dir() {
                    std::fs::remove_dir_all(&path)
                } else {
                    std::fs::remove_file(&path)
                };
                if res.is_ok() {
                    removed += 1;
                }
            }
        }
    }
    removed
}

fn cleanup_checkpoints_under(root: &Path) -> usize {
    let mut removed = 0;
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            let folder = entry.path();
            let checkpoints = folder.join(CHECKPOINTS_DIR);
            if is_meeting_folder(&folder) && checkpoints.is_dir() {
                if std::fs::remove_dir_all(&checkpoints).is_ok() {
                    removed += 1;
                }
            }
        }
    }
    removed
}

/// Delete leftover temporary / partial audio in the app's own locations.
/// Must not be called while a recording is running (checked here).
pub async fn cleanup_temp_audio<R: Runtime>(app: &AppHandle<R>) {
    if crate::audio::recording_commands::is_recording().await {
        log::info!("diktat: recording active, skipping temp audio cleanup");
        return;
    }
    let cfg = config::current();
    let root = recordings_root(app).await;
    let delete_checkpoints = cfg.delete_audio_after_transcription;
    let result = tokio::task::spawn_blocking(move || {
        let temp = cleanup_decode_temp_files();
        // Partial checkpoints are only kept for crash recovery when the
        // organisation has chosen to keep audio at all.
        let cps = if delete_checkpoints {
            cleanup_checkpoints_under(&root)
        } else {
            0
        };
        (temp, cps)
    })
    .await;
    match result {
        Ok((temp, cps)) => log::info!(
            "diktat: temp audio cleanup removed {} decode temp file(s), {} checkpoint dir(s)",
            temp,
            cps
        ),
        Err(e) => log::warn!("diktat: temp audio cleanup failed: {}", e),
    }
}

/// Delete meetings older than `transcriptRetentionDays` (DB rows + meeting folders).
pub async fn apply_transcript_retention<R: Runtime>(app: &AppHandle<R>) {
    let days = config::current().transcript_retention_days;
    if days == 0 {
        log::info!("diktat: transcript retention disabled");
        return;
    }
    let Some(state) = app.try_state::<crate::state::AppState>() else {
        log::info!("diktat: database not ready, skipping transcript retention");
        return;
    };
    let pool = state.db_manager.pool().clone();
    let cutoff = Utc::now() - ChronoDuration::days(i64::from(days));

    let meetings = match MeetingsRepository::get_meetings(&pool).await {
        Ok(m) => m,
        Err(e) => {
            log::warn!("diktat: could not list meetings for retention: {}", e);
            return;
        }
    };

    let mut deleted = 0usize;
    for meeting in meetings.into_iter().filter(|m| m.created_at.0 < cutoff) {
        if let Some(folder) = meeting.folder_path.as_deref().map(PathBuf::from) {
            if is_meeting_folder(&folder) {
                let f = folder.clone();
                let res = tokio::task::spawn_blocking(move || std::fs::remove_dir_all(&f)).await;
                if !matches!(res, Ok(Ok(()))) {
                    log::warn!("diktat: could not delete an expired meeting folder");
                }
            }
        }
        match MeetingsRepository::delete_meeting(&pool, &meeting.id).await {
            Ok(true) => deleted += 1,
            Ok(false) => {}
            Err(e) => log::warn!("diktat: could not delete expired meeting: {}", e),
        }
    }
    log::info!(
        "diktat: transcript retention ({} days) deleted {} meeting(s)",
        days,
        deleted
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deletes_audio_and_checkpoints_only_in_meeting_folders() {
        let dir = tempfile::tempdir().unwrap();
        let meeting = dir.path().join("m1");
        std::fs::create_dir_all(meeting.join(CHECKPOINTS_DIR)).unwrap();
        std::fs::write(meeting.join("metadata.json"), "{}").unwrap();
        std::fs::write(meeting.join("transcripts.json"), "{}").unwrap();
        std::fs::write(meeting.join("audio.mp4"), b"x").unwrap();
        std::fs::write(meeting.join(CHECKPOINTS_DIR).join("audio_chunk_000.mp4"), b"x").unwrap();

        assert_eq!(delete_audio_in_meeting_folder(&meeting), 2);
        assert!(!meeting.join("audio.mp4").exists());
        assert!(!meeting.join(CHECKPOINTS_DIR).exists());
        assert!(meeting.join("transcripts.json").exists());

        // A random folder without marker files is left alone.
        let other = dir.path().join("music");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("song.mp3"), b"x").unwrap();
        assert_eq!(delete_audio_in_meeting_folder(&other), 0);
        assert!(other.join("song.mp3").exists());
    }
}
