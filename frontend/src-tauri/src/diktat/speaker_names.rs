//! Names for speaker groups from what is said in the meeting itself.
//!
//! Only per meeting, nothing is stored across meetings. Recognised phrases:
//! - self introduction ("mein Name ist Kai", "ich bin Frau Weber"): the
//!   current voice gets the name;
//! - handing over ("ich gebe das Wort an Herrn Kai", "Bitte, Frau Weber"):
//!   the next different voice gets the name;
//! - thanks ("Danke, Herr Kai"): the previous different voice gets the name.
//!
//! When the meeting has a participants list, only names from that list are
//! used (a phrase must mention one of them). Without a list a name needs a
//! title ("Herr", "Frau", "Dr."), except after "mein Name ist" / "ich heiße".
//!
//! A group without a reliable name keeps its "Sprecher N" label.

use regex::Regex;
use std::collections::HashMap;
use std::sync::OnceLock;

/// How many segments ahead/back a handover or thanks may refer to.
const LOOKAROUND: usize = 5;

#[derive(Clone, Copy)]
enum Target {
    Current,
    Next,
    Previous,
}

struct Rule {
    re: Regex,
    target: Target,
    weight: u32,
    /// The name must come with "Herr"/"Frau"/"Dr." to count.
    needs_title: bool,
}

const TITLE: &str = r"(?P<title>(?i:herrn|herr|frau|dr\.))";
const NAME: &str = r"(?P<name>[A-ZÄÖÜ][a-zäöüß]+(?:-[A-ZÄÖÜ][a-zäöüß]+)?(?:\s+[A-ZÄÖÜ][a-zäöüß]+)?)";

fn rules() -> &'static [Rule] {
    static RULES: OnceLock<Vec<Rule>> = OnceLock::new();
    RULES.get_or_init(|| {
        let opt_title = format!(r"(?:{TITLE}\s+)?");
        let title = format!(r"{TITLE}\s+");
        let rule = |pattern: String, target, weight, needs_title| Rule {
            re: Regex::new(&pattern).expect("valid speaker-name regex"),
            target,
            weight,
            needs_title,
        };
        vec![
            rule(
                format!(r"(?i:mein name ist|ich heiße|ich heisse|hier spricht)\s+{opt_title}{NAME}"),
                Target::Current,
                3,
                false,
            ),
            rule(
                format!(r"(?i:ich bin)\s+(?i:der\s+|die\s+)?{title}{NAME}"),
                Target::Current,
                3,
                true,
            ),
            rule(
                format!(
                    r"(?i:das wort|übergebe|übergeben|weiter|gebe|geht)\s+(?i:(?:jetzt|nun|gerne|gern|ich|das wort|weiter)\s+)*(?i:an|zu)\s+(?i:(?:den|die|meinen|meine|unseren|unsere)\s+)?(?i:(?:kollegen|kollegin)\s+)?{opt_title}{NAME}"
                ),
                Target::Next,
                2,
                true,
            ),
            rule(format!(r"(?i:bitte)\s*,?\s+{title}{NAME}"), Target::Next, 2, true),
            rule(
                format!(r"{title}{NAME}\s*,\s*(?i:bitte|sie haben das wort|du hast das wort|ihr beitrag)"),
                Target::Next,
                2,
                true,
            ),
            rule(
                format!(r"(?i:danke schön|danke sehr|dankeschön|danke|vielen dank)\s*,?\s+{title}{NAME}"),
                Target::Previous,
                1,
                true,
            ),
        ]
    })
}

const NOT_A_NAME: &[&str] = &[
    "Sie", "Ihnen", "Euch", "Dich", "Dir", "Ihr", "Ihre", "Alle", "Allen", "Uns", "Ihn", "Sich",
    "Mich", "Mir", "Das", "Die", "Der", "Den", "Dem", "Herr", "Herrn", "Frau", "Team", "Kollegen",
    "Kollegin", "Gruppe", "Sprecher", "Runde", "Thema", "Punkt", "Ende", "Moderation", "Ihrer",
    "Ihren", "Ihrem", "Unser", "Unsere", "Unserer", "Unseren", "Mein", "Meine", "Meiner",
    "Meinen", "Dein", "Deine", "Deiner", "Sein", "Seine", "Seiner", "Liebe", "Lieber", "Oma",
    "Opa", "Mutter", "Vater", "Mama", "Papa", "Tochter", "Sohn", "Leitung", "Chef", "Chefin",
    "Herren", "Damen", "Einen", "Eine", "Einer", "Jetzt", "Nun", "Hier", "Dort", "Ja", "Nein",
];

fn display_name(title: Option<&str>, name: &str) -> Option<String> {
    let first = name.split_whitespace().next().unwrap_or(name);
    if NOT_A_NAME.contains(&first) {
        return None;
    }
    // "Herr Kai Und" style over-capture: keep only words that are not stop words.
    let words: Vec<&str> = name
        .split_whitespace()
        .take_while(|w| !NOT_A_NAME.contains(w) && !["Und", "Oder", "Bitte"].contains(w))
        .collect();
    let name = words.join(" ");
    let title = title.map(|t| match t.to_lowercase().as_str() {
        "herr" | "herrn" => "Herr".to_string(),
        "frau" => "Frau".to_string(),
        _ => "Dr.".to_string(),
    });
    Some(match title {
        Some(t) => format!("{t} {name}"),
        None => name,
    })
}

fn neighbour(labels: &[Option<usize>], i: usize, target: Target) -> Option<usize> {
    let own = labels[i]?;
    match target {
        Target::Current => Some(own),
        Target::Next => labels
            .iter()
            .skip(i + 1)
            .take(LOOKAROUND)
            .flatten()
            .copied()
            .find(|&g| g != own),
        Target::Previous => labels[i.saturating_sub(LOOKAROUND)..i]
            .iter()
            .rev()
            .flatten()
            .copied()
            .find(|&g| g != own),
    }
}

fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            cur[j + 1] = (prev[j] + usize::from(ca != *cb)).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}

/// Name words of a text, lower case, without titles and short words.
fn name_tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphabetic())
        .map(|w| w.to_lowercase())
        .filter(|w| w.chars().count() >= 3 && !["herr", "herrn", "frau"].contains(&w.as_str()))
        .collect()
}

fn tokens_match(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    // Small spelling differences from the transcription ("Stollberg"/"Stolberg").
    a.chars().count() >= 5 && b.chars().count() >= 5 && levenshtein(a, b) <= 1
}

/// The participant a recognised name refers to, if exactly one fits best.
fn match_participant<'a>(candidate: &str, participants: &'a [String]) -> Option<&'a String> {
    let cand = name_tokens(candidate);
    let mut best: Option<(&String, usize)> = None;
    let mut tie = false;
    for p in participants {
        let score = name_tokens(p)
            .iter()
            .filter(|t| cand.iter().any(|c| tokens_match(c, t)))
            .count();
        if score == 0 {
            continue;
        }
        match best {
            Some((_, s)) if s > score => {}
            Some((_, s)) if s == score => tie = true,
            _ => {
                best = Some((p, score));
                tie = false;
            }
        }
    }
    if tie {
        None
    } else {
        best.map(|(p, _)| p)
    }
}

/// How far before a mention "Danke" may stand to count as thanks.
const THANKS_WINDOW: usize = 40;
/// A mention in the first characters of a segment can be thanks.
const THANKS_START: usize = 120;
/// A mention in the last characters of a segment hands over.
const HANDOVER_END: usize = 200;

/// With a participants list, any mention of a participant is a hint: near
/// the end of a segment it usually calls the next voice ("… Herr Rückert,
/// wie sehen Sie das?"), right after thanks it names the previous voice
/// ("Vielen Dank, lieber Kai"). A voice that mentions a name itself is
/// probably not that person, so its own mentions count against it.
fn mention_votes(
    texts: &[&str],
    labels: &[Option<usize>],
    participants: &[String],
    votes: &mut HashMap<(usize, String), i64>,
) {
    static WORD: OnceLock<Regex> = OnceLock::new();
    let word = WORD.get_or_init(|| Regex::new(r"[A-ZÄÖÜ][a-zäöüß]+").expect("valid word regex"));
    for (i, text) in texts.iter().enumerate() {
        let Some(own) = labels[i] else { continue };
        let mut seen: Vec<&String> = Vec::new();
        for m in word.find_iter(text) {
            let Some(p) = match_participant(m.as_str(), participants) else {
                continue;
            };
            if seen.contains(&p) {
                continue;
            }
            seen.push(p);
            *votes.entry((own, p.clone())).or_default() -= 1;
            let before = &text[..m.start()];
            let window: String = before.chars().rev().take(THANKS_WINDOW).collect::<Vec<_>>().into_iter().rev().collect();
            let after = text[m.end()..].chars().count();
            let target = if before.chars().count() < THANKS_START && window.to_lowercase().contains("dank") {
                Target::Previous
            } else if after < HANDOVER_END {
                Target::Next
            } else {
                continue;
            };
            if let Some(group) = neighbour(labels, i, target) {
                *votes.entry((group, p.clone())).or_default() += 1;
            }
        }
    }
}

/// Names per speaker group, from phrases in the segment texts. With a
/// non-empty `participants` list only those names are given out.
pub fn detect_names(
    texts: &[&str],
    labels: &[Option<usize>],
    participants: &[String],
) -> HashMap<usize, String> {
    let participants: Vec<String> = participants
        .iter()
        .map(|p| p.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|p| !p.is_empty())
        .collect();
    let mut votes: HashMap<(usize, String), u32> = HashMap::new();
    for (i, text) in texts.iter().enumerate() {
        for rule in rules() {
            for caps in rule.re.captures_iter(text) {
                let title = caps.name("title").map(|m| m.as_str());
                let Some(raw) = caps.name("name").map(|m| m.as_str()) else {
                    continue;
                };
                let name = if participants.is_empty() {
                    if rule.needs_title && title.is_none() {
                        continue;
                    }
                    match display_name(title, raw) {
                        Some(n) => n,
                        None => continue,
                    }
                } else {
                    match match_participant(raw, &participants) {
                        Some(p) => p.clone(),
                        None => continue,
                    }
                };
                if let Some(group) = neighbour(labels, i, rule.target) {
                    *votes.entry((group, name)).or_default() += rule.weight;
                }
            }
        }
    }
    let mut votes: HashMap<(usize, String), i64> =
        votes.into_iter().map(|(k, v)| (k, i64::from(v))).collect();
    if !participants.is_empty() {
        mention_votes(texts, labels, &participants, &mut votes);
    }
    // Strongest name per group; a name goes to one group only.
    let mut ranked: Vec<((usize, String), i64)> =
        votes.into_iter().filter(|(_, v)| *v >= 1).collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut names: HashMap<usize, String> = HashMap::new();
    for ((group, name), _) in ranked {
        if names.contains_key(&group) || names.values().any(|n| n == &name) {
            continue;
        }
        names.insert(group, name);
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handover_names_the_next_voice() {
        let texts = [
            "Guten Morgen, ich gebe das Wort jetzt an Herrn Kai.",
            "Danke schön. Ich berichte über das Projekt.",
            "Weiter im Text.",
        ];
        let labels = [Some(0), Some(1), Some(1)];
        let names = detect_names(&texts, &labels, &[]);
        assert_eq!(names.get(&1).map(String::as_str), Some("Herr Kai"));
        assert!(!names.contains_key(&0));
    }

    #[test]
    fn self_introduction_and_thanks() {
        let texts = [
            "Mein Name ist Anna Weber und ich leite die Sitzung.",
            "Hallo zusammen.",
            "Danke, Frau Weber.",
        ];
        let labels = [Some(0), Some(1), Some(1)];
        let names = detect_names(&texts, &labels, &[]);
        assert_eq!(names.get(&0).map(String::as_str), Some("Anna Weber"));
        assert!(!names.contains_key(&1));
    }

    #[test]
    fn please_with_title_hands_over() {
        let texts = ["Bitte, Frau Schulz.", "Ja, vielen Dank."];
        let names = detect_names(&texts, &[Some(0), Some(1)], &[]);
        assert_eq!(names.get(&1).map(String::as_str), Some("Frau Schulz"));
    }

    #[test]
    fn ordinary_nouns_are_not_names() {
        let texts = [
            "Ich bin Pflegekraft und gebe das an die Gruppe weiter.",
            "Bitte, das Protokoll kommt später.",
            "Danke, Team.",
        ];
        let names = detect_names(&texts, &[Some(0), Some(1), Some(0)], &[]);
        assert!(names.is_empty(), "{names:?}");
    }

    #[test]
    fn one_name_for_one_voice() {
        let texts = [
            "Ich übergebe an Herrn Kai.",
            "Hallo.",
            "Danke, Herr Kai.",
            "Ich übergebe an Herrn Kai.",
            "Gerne.",
        ];
        let labels = [Some(0), Some(1), Some(2), Some(2), Some(1)];
        let names = detect_names(&texts, &labels, &[]);
        assert_eq!(names.get(&1).map(String::as_str), Some("Herr Kai"));
        assert_eq!(names.len(), 1);
    }

    #[test]
    fn possessive_words_are_not_names() {
        let texts = [
            "Das gebe ich weiter an Ihrer Oma, und das Wort geht an unsere Leitung.",
            "Ja, mache ich.",
        ];
        let names = detect_names(&texts, &[Some(0), Some(1)], &[]);
        assert!(names.is_empty(), "{names:?}");
    }

    #[test]
    fn handover_without_title_needs_a_participant_list() {
        let texts = ["Ich gebe das Wort an Kai.", "Danke."];
        let labels = [Some(0), Some(1)];
        assert!(detect_names(&texts, &labels, &[]).is_empty());
        let names = detect_names(&texts, &labels, &["Kai Müller".to_string()]);
        assert_eq!(names.get(&1).map(String::as_str), Some("Kai Müller"));
    }

    #[test]
    fn participant_list_blocks_invented_names() {
        let texts = [
            "Bitte, Frau Oma.",
            "Hallo.",
            "Danke, Frau Stollberg.",
        ];
        let participants = ["Frau Stolberg-Bauer".to_string(), "Herr Kai".to_string()];
        let names = detect_names(&texts, &[Some(0), Some(1), Some(0)], &participants);
        assert_eq!(names.get(&1).map(String::as_str), Some("Frau Stolberg-Bauer"));
        assert_eq!(names.len(), 1, "{names:?}");
    }

    #[test]
    fn ambiguous_participants_are_skipped() {
        let texts = ["Mein Name ist Weber.", "Hallo."];
        let participants = ["Anna Weber".to_string(), "Tom Weber".to_string()];
        let names = detect_names(&texts, &[Some(0), Some(1)], &participants);
        assert!(names.is_empty(), "{names:?}");
    }

    #[test]
    fn moderated_meeting_names_from_mentions() {
        // Shortened from a moderated online meeting: Sprecher 0 moderates.
        let texts = [
            "Guten Morgen. Wir starten mit dem Oberbürgermeister Ulrich Marcot. Lieber Uli, bitte schön.",
            "Vielen Dank, lieber Kai, meine sehr werten Damen und Herren.",
            "Vielen Dank an Ulrich Marcot. Was heißt das eigentlich, Isabel Ottmann?",
            "Ich habe eine Präsentation vorbereitet.",
            "Vielen Dank, Isabel Ottmann. Was hat Sie überzeugt, Frau Stolberg-Bauer?",
            "Ja, Herr Floresia, lieber Uli Marcot, ich freue mich sehr.",
            "Okay, Herr Rückert, wenn Sie das jetzt hören, was sagen Sie?",
            "Ich habe es gesehen, wir sind da sehr offen.",
            "Vielen Dank, Herr Rückert. Und Frau Stolberg-Bauer, darf ich Sie fragen?",
            "Also unbedingt, das ist kein rein städtisches Thema.",
        ];
        let labels = [0, 1, 0, 2, 0, 3, 0, 4, 0, 3].map(Some);
        let participants: Vec<String> = [
            "Kai", "Ulrich Marcot", "Frau Stolberg-Bauer", "Isabel Ottmann", "Herr Rückert",
        ]
        .map(String::from)
        .to_vec();
        let names = detect_names(&texts, &labels, &participants);
        assert_eq!(names.get(&0).map(String::as_str), Some("Kai"), "{names:?}");
        assert_eq!(names.get(&1).map(String::as_str), Some("Ulrich Marcot"));
        assert_eq!(names.get(&2).map(String::as_str), Some("Isabel Ottmann"));
        assert_eq!(names.get(&3).map(String::as_str), Some("Frau Stolberg-Bauer"));
        assert_eq!(names.get(&4).map(String::as_str), Some("Herr Rückert"));
    }

    #[test]
    fn mentions_need_a_participant_list() {
        let texts = ["Was sagen Sie dazu, Kai?", "Gute Frage."];
        assert!(detect_names(&texts, &[Some(0), Some(1)], &[]).is_empty());
    }
}
