//! Diktino: persisted results of the server text tasks
//! (`zusammenfassung`, `protokoll`) per meeting.

use chrono::Utc;
use serde::Serialize;
use sqlx::SqlitePool;

/// Tasks whose last result is stored with the meeting.
pub const STORED_TASKS: &[&str] = &["zusammenfassung", "protokoll", "anmerkungen", "transkript"];

/// Upper bound for a stored result (the server answer plus user edits).
pub const MAX_MARKDOWN_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct DiktatAiResult {
    pub task: String,
    pub markdown: String,
    pub created_at: String,
    pub updated_at: String,
}

pub struct DiktatAiResultsRepository;

impl DiktatAiResultsRepository {
    pub fn is_stored_task(task: &str) -> bool {
        STORED_TASKS.contains(&task)
    }

    /// All stored results for a meeting (at most one per task).
    pub async fn get_for_meeting(
        pool: &SqlitePool,
        meeting_id: &str,
    ) -> Result<Vec<DiktatAiResult>, sqlx::Error> {
        sqlx::query_as::<_, DiktatAiResult>(
            "SELECT task, markdown, created_at, updated_at FROM diktat_ai_results WHERE meeting_id = ? ORDER BY task",
        )
        .bind(meeting_id)
        .fetch_all(pool)
        .await
    }

    /// Insert or replace the result for `(meeting_id, task)`.
    /// Returns `Ok(false)` if the meeting does not exist.
    pub async fn upsert(
        pool: &SqlitePool,
        meeting_id: &str,
        task: &str,
        markdown: &str,
    ) -> Result<bool, sqlx::Error> {
        let mut transaction = pool.begin().await?;
        let meeting_exists = sqlx::query("SELECT 1 FROM meetings WHERE id = ?")
            .bind(meeting_id)
            .fetch_optional(&mut *transaction)
            .await?
            .is_some();
        if !meeting_exists {
            transaction.rollback().await?;
            return Ok(false);
        }
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            r#"
            INSERT INTO diktat_ai_results (meeting_id, task, markdown, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?)
            ON CONFLICT(meeting_id, task) DO UPDATE SET
                markdown = excluded.markdown,
                updated_at = excluded.updated_at
            "#,
        )
        .bind(meeting_id)
        .bind(task)
        .bind(markdown)
        .bind(&now)
        .bind(&now)
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(true)
    }

    /// Remove the stored result for one task.
    pub async fn delete(pool: &SqlitePool, meeting_id: &str, task: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM diktat_ai_results WHERE meeting_id = ? AND task = ?")
            .bind(meeting_id)
            .bind(task)
            .execute(pool)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::repositories::meeting::MeetingsRepository;

    async fn test_pool() -> SqlitePool {
        // One connection: every `sqlite::memory:` connection is its own database.
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        let now = Utc::now().to_rfc3339();
        sqlx::query("INSERT INTO meetings (id, title, created_at, updated_at) VALUES ('m1', 'Test', ?, ?)")
            .bind(&now)
            .bind(&now)
            .execute(&pool)
            .await
            .unwrap();
        pool
    }

    #[tokio::test]
    async fn upsert_replaces_and_meeting_delete_removes_results() {
        let pool = test_pool().await;
        assert!(DiktatAiResultsRepository::upsert(&pool, "m1", "protokoll", "# A").await.unwrap());
        assert!(DiktatAiResultsRepository::upsert(&pool, "m1", "protokoll", "# B").await.unwrap());
        assert!(DiktatAiResultsRepository::upsert(&pool, "m1", "zusammenfassung", "Z").await.unwrap());
        assert!(!DiktatAiResultsRepository::upsert(&pool, "missing", "protokoll", "x").await.unwrap());

        let results = DiktatAiResultsRepository::get_for_meeting(&pool, "m1").await.unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].task, "protokoll");
        assert_eq!(results[0].markdown, "# B");

        DiktatAiResultsRepository::delete(&pool, "m1", "zusammenfassung").await.unwrap();
        assert_eq!(DiktatAiResultsRepository::get_for_meeting(&pool, "m1").await.unwrap().len(), 1);

        assert!(MeetingsRepository::delete_meeting(&pool, "m1").await.unwrap());
        let left: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM diktat_ai_results")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left.0, 0);
    }

    #[test]
    fn only_summary_protokoll_and_notes_are_stored() {
        assert!(DiktatAiResultsRepository::is_stored_task("protokoll"));
        assert!(DiktatAiResultsRepository::is_stored_task("zusammenfassung"));
        assert!(DiktatAiResultsRepository::is_stored_task("anmerkungen"));
        assert!(DiktatAiResultsRepository::is_stored_task("transkript"));
        assert!(!DiktatAiResultsRepository::is_stored_task("verbessern"));
    }
}
