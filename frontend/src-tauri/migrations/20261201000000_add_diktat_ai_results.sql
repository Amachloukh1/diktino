-- Diktino: last AI-generated Zusammenfassung / Protokoll per meeting.
-- Stored as (possibly user-edited) Markdown. Deleted together with the meeting.
CREATE TABLE IF NOT EXISTS diktat_ai_results (
    meeting_id TEXT NOT NULL,
    task TEXT NOT NULL,
    markdown TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (meeting_id, task),
    FOREIGN KEY (meeting_id) REFERENCES meetings(id) ON DELETE CASCADE
);
