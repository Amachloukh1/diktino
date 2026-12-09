/// Embedded default templates using compile-time inclusion
///
/// These templates are bundled into the binary and serve as fallbacks
/// when custom templates are not available.

/// Allgemeine Besprechung (default template)
pub const STANDARD_MEETING: &str = include_str!("../../../templates/standard_meeting.json");

/// Teamsitzung / Dienstbesprechung
pub const TEAMSITZUNG: &str = include_str!("../../../templates/teamsitzung.json");

/// Fallbesprechung (pseudonymised)
pub const FALLBESPRECHUNG: &str = include_str!("../../../templates/fallbesprechung.json");

/// Elterngespräch / Angehörigengespräch
pub const ELTERNGESPRAECH: &str = include_str!("../../../templates/elterngespraech.json");

/// Projektbesprechung
pub const PROJEKTBESPRECHUNG: &str = include_str!("../../../templates/projektbesprechung.json");

/// Registry of all built-in templates
///
/// Maps template identifiers to their embedded JSON content
pub fn get_builtin_templates() -> Vec<(&'static str, &'static str)> {
    vec![
        ("standard_meeting", STANDARD_MEETING),
        ("teamsitzung", TEAMSITZUNG),
        ("fallbesprechung", FALLBESPRECHUNG),
        ("elterngespraech", ELTERNGESPRAECH),
        ("projektbesprechung", PROJEKTBESPRECHUNG),
    ]
}

/// Get a built-in template by identifier
///
/// # Arguments
/// * `id` - Template identifier (e.g., "standard_meeting", "teamsitzung")
///
/// # Returns
/// The template JSON content if found, None otherwise
pub fn get_builtin_template(id: &str) -> Option<&'static str> {
    get_builtin_templates()
        .into_iter()
        .find(|(builtin_id, _)| *builtin_id == id)
        .map(|(_, content)| content)
}

/// List all built-in template identifiers
pub fn list_builtin_template_ids() -> Vec<&'static str> {
    get_builtin_templates().into_iter().map(|(id, _)| id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_builtin_templates_valid_json() {
        for (id, content) in get_builtin_templates() {
            let result = serde_json::from_str::<serde_json::Value>(content);
            assert!(
                result.is_ok(),
                "Built-in template '{}' contains invalid JSON: {:?}",
                id,
                result.err()
            );
        }
    }

    #[test]
    fn test_get_builtin_template() {
        for id in [
            "standard_meeting",
            "teamsitzung",
            "fallbesprechung",
            "elterngespraech",
            "projektbesprechung",
        ] {
            assert!(get_builtin_template(id).is_some(), "missing built-in template '{}'", id);
        }
        assert!(get_builtin_template("daily_standup").is_none());
        assert!(get_builtin_template("nonexistent").is_none());
    }

    #[test]
    fn test_builtin_templates_validate() {
        for (id, content) in get_builtin_templates() {
            let template = crate::summary::templates::validate_and_parse_template(content)
                .unwrap_or_else(|e| panic!("Built-in template '{}' is invalid: {}", id, e));
            assert!(!template.sections.is_empty());
        }
    }
}
