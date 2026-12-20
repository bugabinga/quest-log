use chrono::NaiveDate;

use crate::models::HighscoreStats;

use super::Database;

type CompletionHistoryRow = (NaiveDate, Option<String>, Option<i32>, bool);

pub(super) fn capped_i32(value: i64) -> i32 {
    match i32::try_from(value) {
        Ok(value) => value,
        Err(_) if value < 0 => i32::MIN,
        Err(_) => i32::MAX,
    }
}

impl Database {
    /// Returns all aggregate values shown on the highscore page.
    ///
    /// # Errors
    ///
    /// Returns an error if the database query fails.
    pub async fn get_highscore_stats(&self) -> Result<HighscoreStats, sqlx::Error> {
        tracing::trace!("🏆 Fetching highscore aggregates");
        let result: (i64, i64, i64, i64) = sqlx::query_as(
            "SELECT
                COALESCE(SUM(earned_exp), 0),
                COUNT(*),
                (SELECT COUNT(*) FROM reward_claims),
                (SELECT COUNT(*) FROM weekly_champions)
             FROM quest_completions",
        )
        .fetch_one(&self.pool)
        .await?;

        Ok(HighscoreStats {
            total_exp: capped_i32(result.0),
            quests_completed: capped_i32(result.1),
            rewards_claimed: capped_i32(result.2),
            weekly_champions: capped_i32(result.3),
        })
    }

    pub(crate) async fn get_goal_history(
        &self,
        current_week: NaiveDate,
    ) -> Result<Vec<(NaiveDate, i32)>, sqlx::Error> {
        self.ensure_week_goal(current_week).await?;
        sqlx::query_as(
            "SELECT week_start, exp_goal FROM weekly_goals WHERE week_start <= ? ORDER BY week_start DESC",
        )
        .bind(current_week)
        .fetch_all(&self.pool)
        .await
    }

    pub(crate) async fn get_completion_history(
        &self,
        latest_date: NaiveDate,
    ) -> Result<Vec<CompletionHistoryRow>, sqlx::Error> {
        sqlx::query_as(
            "SELECT completed_date, quest_title, earned_exp, is_estimate FROM quest_completions
             WHERE completed_date <= ? ORDER BY completed_date, id",
        )
        .bind(latest_date)
        .fetch_all(&self.pool)
        .await
    }
}

#[cfg(test)]
mod tests {
    use chrono::{NaiveDate, TimeDelta};
    use sqlx::SqlitePool;

    use crate::models::CreateQuestRequest;

    use super::Database;

    #[tokio::test]
    async fn history_keeps_more_than_thirty_days_and_respects_end_date() {
        let pool = SqlitePool::connect("sqlite::memory:")
            .await
            .expect("in-memory database should open");
        let db = Database::with_pool(pool);
        db.migrate().await.expect("migrations should succeed");
        let quest = db
            .create_quest(CreateQuestRequest {
                title: "History fixture".to_string(),
                description: None,
                exp_value: Some(10),
                day_of_week: 1,
            })
            .await
            .expect("quest should be created");
        let first_date = NaiveDate::from_ymd_opt(2025, 1, 1).expect("fixture date should be valid");

        for offset in 0..40 {
            let date = first_date
                .checked_add_signed(TimeDelta::days(offset))
                .expect("fixture date should remain valid");
            db.toggle_quest_completion(quest.id, date)
                .await
                .expect("completion should be created");
        }

        let stats = db
            .get_highscore_stats()
            .await
            .expect("aggregates should load");
        assert_eq!(stats.total_exp, 400);
        assert_eq!(stats.quests_completed, 40);
        assert_eq!(stats.rewards_claimed, 0);
        assert_eq!(stats.weekly_champions, 0);

        let cutoff = NaiveDate::from_ymd_opt(2025, 2, 5).expect("valid date");
        let history = db
            .get_completion_history(cutoff)
            .await
            .expect("history should load");
        assert_eq!(history.len(), 36);
        assert_eq!(history[0].0, first_date);
        assert_eq!(
            history[35],
            (cutoff, Some("History fixture".into()), Some(10), false)
        );
    }
}
