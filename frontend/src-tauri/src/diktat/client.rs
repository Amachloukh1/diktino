//! AI text tasks (improve a dictation, summary, minutes, revise a document)
//! sent to the AI provider chosen by the user (see [`super::ai`]).
//!
//! Task ids are kept from the original app: `verbessern`, `zusammenfassung`,
//! `protokoll`, `ueberarbeiten`. The prompts are built into the app.

use super::ai;
use crate::i18n::tr;

pub const ALLOWED_TASKS: &[&str] = &["verbessern", "zusammenfassung", "protokoll", "ueberarbeiten"];

/// Upper bound for the text sent to the AI (characters).
const MAX_TEXT_CHARS: usize = 400_000;

const PROMPT_LITERAL: &str = include_str!("../../prompts/improve-literal.md");
const PROMPT_POLISHED: &str = include_str!("../../prompts/improve-polished.md");
const PROMPT_SUMMARY: &str = include_str!("../../prompts/summary.md");
const PROMPT_MINUTES: &str = include_str!("../../prompts/minutes.md");
const PROMPT_REVISE: &str = include_str!("../../prompts/revise.md");
const PROMPT_CONTEXT: &str = include_str!("../../prompts/_context.md");

/// Message shown when the AI cannot be reached (dictation overlay uses it to
/// choose the "offline" style).
pub fn offline_message() -> String {
    ai::offline_message()
}

fn language_name(code: &str) -> String {
    let lang = code.split('-').next().unwrap_or(code).to_lowercase();
    match lang.as_str() {
        "de" => "German",
        "en" => "English",
        "fr" => "French",
        "it" => "Italian",
        "es" => "Spanish",
        "pt" => "Portuguese",
        "nl" => "Dutch",
        "pl" => "Polish",
        "cs" => "Czech",
        "uk" => "Ukrainian",
        "ru" => "Russian",
        "tr" => "Turkish",
        "ar" => "Arabic",
        _ => return code.to_string(),
    }
    .to_string()
}

/// System prompt and temperature for a task.
pub fn system_prompt(task: &str, language: &str, mode: Option<&str>) -> Option<(String, f32)> {
    let (base, temperature, with_context) = match task {
        "verbessern" => match mode {
            Some("hochdeutsch") => (PROMPT_POLISHED, 0.1, false),
            _ => (PROMPT_LITERAL, 0.1, false),
        },
        "zusammenfassung" => (PROMPT_SUMMARY, 0.3, true),
        "protokoll" => (PROMPT_MINUTES, 0.2, true),
        "ueberarbeiten" => (PROMPT_REVISE, 0.2, true),
        _ => return None,
    };
    let lang = language_name(language);
    let language_line = if language == "auto" || language.is_empty() {
        "Answer in the same language as the text; never translate it.".to_string()
    } else if task == "verbessern" {
        format!(
            "Language of the text: {lang}. Answer in the same language as the text; never translate it."
        )
    } else {
        format!("Write the answer in {lang}, including all headings.")
    };
    let mut prompt = base.trim().to_string();
    if with_context {
        prompt.push_str("\n\n");
        prompt.push_str(PROMPT_CONTEXT.trim());
    }
    prompt.push_str("\n\n");
    prompt.push_str(&language_line);
    Some((prompt, temperature))
}

/// Run a text task and return the Markdown result.
pub async fn run_task(
    task: &str,
    text: &str,
    language: &str,
    mode: Option<&str>,
) -> Result<String, String> {
    if !ALLOWED_TASKS.contains(&task) {
        return Err(format!("Unknown AI task: {}", task));
    }
    if text.trim().is_empty() {
        return Err(tr("Es ist kein Text vorhanden."));
    }
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err(tr("Der Text ist zu lang für die KI-Funktion."));
    }
    let (system, temperature) = system_prompt(task, language, mode)
        .ok_or_else(|| format!("Unknown AI task: {}", task))?;
    let settings = ai::current();
    let started = std::time::Instant::now();
    let result = ai::chat(&settings, None, &system, text, temperature).await;
    log::info!(
        "ai: task '{}' provider={} ok={} in {:.1}s",
        task,
        settings.provider,
        result.is_ok(),
        started.elapsed().as_secs_f32()
    );
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn rejects_unknown_task_without_network() {
        assert!(run_task("hack", "x", "de", None).await.is_err());
        assert!(run_task("protokoll", "   ", "de", None).await.is_err());
    }

    #[test]
    fn prompts_carry_language_and_mode() {
        let (p, t) = system_prompt("verbessern", "fr", None).unwrap();
        assert!(p.contains("Mode: LITERAL") && p.contains("French"));
        assert!((t - 0.1).abs() < f32::EPSILON);
        let (p, _) = system_prompt("verbessern", "de", Some("hochdeutsch")).unwrap();
        assert!(p.contains("Mode: POLISHED") && p.contains("German"));
        let (p, _) = system_prompt("protokoll", "en", None).unwrap();
        assert!(p.contains("Teilnehmende") && p.contains("in English"));
        assert!(system_prompt("x", "de", None).is_none());
    }

    #[tokio::test]
    async fn not_configured_ai_gives_friendly_error() {
        let err = run_task("zusammenfassung", "Hallo", "de", None).await.unwrap_err();
        assert!(err.contains("KI") || err.contains("AI") || err.contains("IA"));
    }
}
