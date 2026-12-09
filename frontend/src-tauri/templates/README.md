# Vorlagen für Zusammenfassungen

Dieser Ordner enthält die mitgelieferten Vorlagen, nach denen Diktino
Zusammenfassungen und Protokolle erstellt. Die Dateien werden beim Build in die App
eingebettet (`src/summary/templates/defaults.rs`) und zusätzlich als Ressource unter
`templates\` installiert (`tauri.conf.json`, `bundle.resources`).

## Mitgelieferte Vorlagen

| ID (Dateiname) | Name | Abschnitte |
| --- | --- | --- |
| `standard_meeting` | Allgemeine Besprechung (Standard) | Zusammenfassung, Ergebnisse und Beschlüsse, Aufgaben, Wichtige Gesprächspunkte |
| `teamsitzung` | Teamsitzung / Dienstbesprechung | Teilnehmende, Tagesordnung, Ergebnisse und Beschlüsse, Aufgaben, Nächster Termin |
| `fallbesprechung` | Fallbesprechung | Anlass, Sachstand, Einschätzungen, Vereinbarte Maßnahmen, Datenschutzhinweis |
| `elterngespraech` | Elterngespräch / Angehörigengespräch | Gesprächsteilnehmende, Anlass, Sicht der Einrichtung, Sicht der Eltern bzw. Angehörigen, Vereinbarungen, Nächster Termin |
| `projektbesprechung` | Projektbesprechung | Teilnehmende, Projektstand, Entscheidungen, Risiken und offene Fragen, Aufgaben, Nächste Schritte |

`standard_meeting` ist die Standardvorlage (Frontend: `useTemplates.ts`, Backend:
`summary/commands.rs`). Die ID nicht umbenennen.

Die Fallbesprechung ist pseudonymisiert angelegt: Die Anweisungen verlangen Initialen
oder Rollen statt vollständiger Namen und geben immer einen Datenschutzhinweis aus.
Das ersetzt keine Prüfung des Protokolls vor der Weitergabe.

## Aufbau einer Vorlage

```json
{
  "name": "Name der Vorlage",
  "description": "Kurze Beschreibung des Einsatzzwecks",
  "sections": [
    {
      "title": "Abschnittsüberschrift",
      "instruction": "Anweisung an das Sprachmodell, was in den Abschnitt gehört",
      "format": "paragraph|list|string",
      "item_format": "Optional: Markdown-Tabellenkopf für Listeneinträge"
    }
  ]
}
```

### Felder

- `name` (Pflicht): Anzeigename
- `description` (Pflicht): kurze Beschreibung
- `sections` (Pflicht, mindestens ein Eintrag):
  - `title` (Pflicht): Abschnittsüberschrift
  - `instruction` (Pflicht): Anweisung an das Sprachmodell
  - `format` (Pflicht): `"paragraph"`, `"list"` oder `"string"`
  - `item_format` (optional): Formatvorgabe für Listeneinträge, z. B. ein Tabellenkopf
  - `example_item_format` (optional): alternative Formatvorgabe

## Eigene Vorlagen

Eigene Vorlagen können im Datenordner des Benutzers abgelegt werden:

- **Windows**: `%APPDATA%\Diktino\templates\`
- **macOS**: `~/Library/Application Support/Diktino/templates/`
- **Linux**: `~/.config/Diktino/templates/`

Reihenfolge beim Laden: eigene Vorlage, dann installierte Vorlage (`templates\` im
Programmordner), dann die eingebettete Vorlage. Eine eigene Datei mit gleichem
Dateinamen ersetzt also die mitgelieferte Vorlage.

## Verwendung im Code

```rust
use crate::summary::templates;

let template = templates::get_template("teamsitzung")?;
let available = templates::list_templates();
let validated = templates::validate_and_parse_template(&json)?;
```

Eine neue mitgelieferte Vorlage muss in `src/summary/templates/defaults.rs` in
`get_builtin_templates()` eingetragen werden.
