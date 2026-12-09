-- Diktino: participants list and speaker groups per meeting.
-- Only per meeting; nothing about voices is stored across meetings.
ALTER TABLE transcripts ADD COLUMN speaker_group INTEGER;

CREATE TABLE IF NOT EXISTS diktat_meeting_participants (
    meeting_id TEXT PRIMARY KEY NOT NULL,
    names TEXT NOT NULL DEFAULT '[]',
    FOREIGN KEY (meeting_id) REFERENCES meetings(id) ON DELETE CASCADE
);

-- Names typed by hand for one speaker group; they win over detected names.
CREATE TABLE IF NOT EXISTS diktat_speaker_names (
    meeting_id TEXT NOT NULL,
    grp INTEGER NOT NULL,
    name TEXT NOT NULL,
    PRIMARY KEY (meeting_id, grp),
    FOREIGN KEY (meeting_id) REFERENCES meetings(id) ON DELETE CASCADE
);
