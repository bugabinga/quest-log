use chrono::{Datelike, NaiveDate, TimeDelta, Utc};
use sqlx::{AssertSqlSafe, Row, SqlitePool, sqlite::SqliteConnectOptions};
use tracing::instrument;

use crate::models::{
    ClaimState, CreateQuestRequest, CreateRewardRequest, Quest, QuestCompletion, Reward, Settings,
    ToggleResult, UpdateQuestRequest, UpdateRewardRequest, UpdateSettingsRequest, WeeklyChampion,
    WeeklyRewardDisplay,
};

use crate::time;

use super::{Database, SetOrRemove};

pub(super) const ENSURE_WEEK_GOAL_SQL: &str = "INSERT INTO weekly_goals (week_start, exp_goal)
    SELECT ?1, weekly_exp_goal FROM settings WHERE id = 1
    AND NOT EXISTS (SELECT 1 FROM weekly_goals WHERE week_start <= ?1)";

#[derive(sqlx::FromRow)]
pub(crate) struct FlexibleQuest {
    pub(crate) id: i64,
    pub(crate) title: String,
    pub(crate) description: Option<String>,
    pub(crate) exp_value: i32,
    pub(crate) has_image: bool,
    pub(crate) weekly_target: i32,
    pub(crate) weekly_count: i64,
    pub(crate) completed_on_selected_date: bool,
}

impl Database {
    #[must_use]
    #[allow(dead_code, reason = "test only")]
    #[cfg(feature = "test-utils")]
    /// Creates a new database instance with an existing pool.
    pub fn with_pool(pool: SqlitePool) -> Self {
        Self { pool }
    }

    #[must_use]
    #[allow(dead_code, reason = "test only")]
    #[cfg(feature = "test-utils")]
    /// Returns a reference to the underlying connection pool.
    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    /// Get completions for a specific date.
    ///
    /// # Errors
    ///
    /// Returns `sqlx::Error` if the database query fails.
    #[allow(dead_code, reason = "test only")]
    #[cfg(feature = "test-utils")]
    pub async fn get_completions_for_date(
        &self,
        date: NaiveDate,
    ) -> Result<Vec<QuestCompletion>, sqlx::Error> {
        tracing::trace!(date = %date, "📋 Fetching completions for date");
        sqlx::query_as::<_, QuestCompletion>(
            "SELECT * FROM quest_completions WHERE completed_date = ?",
        )
        .bind(date)
        .fetch_all(&self.pool)
        .await
    }
    /// Open the configured database and apply migrations.
    ///
    /// # Errors
    ///
    /// Returns an error if the database cannot be created, opened, or migrated.
    pub async fn new() -> Result<Self, sqlx::Error> {
        let data_dir = crate::config::data_dir_path()
            .map_err(|error| sqlx::Error::Configuration(error.into()))?;
        let database_path = data_dir.join("quests.db");
        let require_existing = crate::config::require_existing_db();
        let is_new_database = if require_existing {
            if !database_path.is_file() {
                return Err(sqlx::Error::Configuration(
                    format!(
                        "{}=1 requires an existing database file at '{}'",
                        crate::config::ENV_REQUIRE_EXISTING_DB,
                        database_path.display()
                    )
                    .into(),
                ));
            }
            false
        } else {
            !database_path.try_exists()?
        };

        if is_new_database {
            std::fs::create_dir_all(&data_dir).map_err(|error| {
                sqlx::Error::Configuration(
                    format!(
                        "failed to create database directory '{}': {error}",
                        data_dir.display()
                    )
                    .into(),
                )
            })?;
        }

        tracing::info!(db_path = %database_path.display(), "🗄️  Connecting to database...");
        let options = SqliteConnectOptions::new()
            .filename(&database_path)
            .create_if_missing(is_new_database);
        let pool = SqlitePool::connect_with(options).await?;

        let db = Self { pool };

        // Run migrations
        db.migrate().await?;

        // Seed sample data only if this is a new database AND we're in debug mode
        if is_new_database {
            tracing::info!("🌱 Seeding sample data for first-time setup");
            #[cfg(debug_assertions)]
            db.seed_sample_data().await?;
        }

        Ok(db)
    }

    /// Run database migrations
    ///
    /// # Errors
    ///
    /// Returns an error if the migration fails to apply.
    pub async fn migrate(&self) -> Result<(), sqlx::Error> {
        tracing::info!("🔧 Running database migrations...");
        sqlx::migrate!("./migrations").run(&self.pool).await?;
        tracing::info!("✅ Migrations complete! (灬♥ω♥灬)");
        Ok(())
    }

    /// Seed the database with sample data (debug mode only)
    #[cfg(debug_assertions)]
    async fn seed_sample_data(&self) -> Result<(), sqlx::Error> {
        // Sample quests for each day of the week
        let sample_quests = vec![
            (
                "Morning exercise",
                Some("Get your body moving for the day"),
                15,
                1,
            ), // Monday
            ("Read for 30 minutes", Some("Expand your knowledge"), 20, 1), // Monday
            (
                "Help with chores",
                Some("Contribute to household tasks"),
                10,
                2,
            ), // Tuesday
            (
                "Practice instrument",
                Some("Improve your musical skills"),
                25,
                2,
            ), // Tuesday
            (
                "Learn something new",
                Some("Discover a new topic or skill"),
                30,
                3,
            ), // Wednesday
            ("Call a friend", Some("Maintain social connections"), 5, 3),  // Wednesday
            (
                "Organize workspace",
                Some("Create a productive environment"),
                15,
                4,
            ), // Thursday
            ("Healthy meal prep", Some("Plan nutritious meals"), 20, 4),   // Thursday
            (
                "Meditation session",
                Some("Center your mind and spirit"),
                10,
                5,
            ), // Friday
            (
                "Review weekly goals",
                Some("Assess progress and plan ahead"),
                15,
                5,
            ), // Friday
            ("Weekend project", Some("Work on a personal project"), 40, 6), // Saturday
            (
                "Family time",
                Some("Spend quality time with loved ones"),
                25,
                0,
            ), // Sunday
        ];

        for (title, description, exp_value, day_of_week) in sample_quests {
            let req = CreateQuestRequest {
                day_of_week,
                description: description.map(ToString::to_string),
                exp_value: Some(exp_value),
                title: title.to_string(),
            };
            self.create_quest(req).await?;
        }

        // Sample rewards with different EXP requirements
        let sample_rewards = vec![
            (
                "Small treat",
                Some("Enjoy a favorite snack or small indulgence"),
                50,
            ),
            (
                "Movie night",
                Some("Watch a movie or show you've been wanting to see"),
                100,
            ),
            ("Weekend outing", Some("Plan a fun activity or trip"), 200),
        ];

        for (title, description, required_exp) in sample_rewards {
            let req = CreateRewardRequest {
                description: description.map(ToString::to_string),
                required_exp,
                title: title.to_string(),
            };
            self.create_reward(req).await?;
        }

        Ok(())
    }

    // Quest operations
    #[instrument(name = "📋 get_quests_for_day", skip(self))]
    /// Get active fixed quests for a specific day of the week
    ///
    /// # Arguments
    ///
    /// * `day_of_week` - Day of week (0-6, where 0 is Sunday)
    ///
    /// # Returns
    ///
    /// Vector of active quests for the specified day
    ///
    /// # Errors
    ///
    /// Returns an error if the database query fails
    pub async fn get_quests_for_day(&self, day_of_week: i32) -> Result<Vec<Quest>, sqlx::Error> {
        tracing::trace!(day_of_week, "📋 Fetching quests for day");
        let quests = sqlx::query_as::<_, Quest>(
            "SELECT * FROM quests
             WHERE day_of_week = ? AND is_active = TRUE AND weekly_target IS NULL
             ORDER BY sort_order, created_at, id",
        )
        .bind(day_of_week)
        .fetch_all(&self.pool)
        .await?;

        tracing::trace!(
            count = quests.len(),
            day_of_week,
            "📋 Loaded {} quests",
            quests.len()
        );
        Ok(quests)
    }

    pub(crate) async fn get_flexible_quests(
        &self,
        selected_date: NaiveDate,
        week_start: NaiveDate,
        week_end: NaiveDate,
    ) -> Result<Vec<FlexibleQuest>, sqlx::Error> {
        sqlx::query_as(
            "SELECT q.id, q.title, q.description, q.exp_value, q.weekly_target,
                q.image_data IS NOT NULL AS has_image,
                (SELECT COUNT(*) FROM quest_completions c
                 WHERE c.quest_id = q.id AND c.completed_date BETWEEN ?2 AND ?3) AS weekly_count,
                EXISTS (SELECT 1 FROM quest_completions c
                        WHERE c.quest_id = q.id AND c.completed_date = ?1) AS completed_on_selected_date
             FROM quests q
             WHERE q.is_active = TRUE AND q.weekly_target IS NOT NULL
             ORDER BY q.sort_order, q.created_at, q.id",
        )
        .bind(selected_date)
        .bind(week_start)
        .bind(week_end)
        .fetch_all(&self.pool)
        .await
    }

    /// Get a quest by its ID
    ///
    /// # Arguments
    ///
    /// * `id` - The quest ID to look up
    ///
    /// # Returns
    ///
    /// The quest if found, None if not found
    ///
    /// # Errors
    ///
    /// Returns an error if the database query fails
    pub async fn get_quest_by_id(&self, id: i64) -> Result<Option<Quest>, sqlx::Error> {
        tracing::trace!(quest_id = id, "🔍 Looking up quest by ID");
        sqlx::query_as::<_, Quest>("SELECT * FROM quests WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
    }

    /// Create a new quest
    ///
    /// # Arguments
    ///
    /// * `req` - The quest creation request containing title, description, `exp_value`, and `day_of_week`
    ///
    /// # Returns
    ///
    /// The created quest
    ///
    /// # Errors
    ///
    /// Returns an error if the database insert fails
    pub async fn create_quest(&self, req: CreateQuestRequest) -> Result<Quest, sqlx::Error> {
        tracing::debug!(title = %req.title, day = req.day_of_week, exp = req.exp_value.unwrap_or(10), "📝 Creating new quest");
        let exp_value = req.exp_value.unwrap_or(10);
        super::reject_negative(exp_value, "exp_value")?;
        let now = Utc::now();
        let quest = sqlx::query_as::<_, Quest>(
            "INSERT INTO quests (title, description, exp_value, day_of_week, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?) RETURNING *"
        )
        .bind(&req.title)
        .bind(&req.description)
        .bind(exp_value)
        .bind(req.day_of_week)
        .bind(now)
        .bind(now)
        .fetch_one(&self.pool)
        .await?;

        tracing::info!(quest_id = quest.id, title = %quest.title, exp = quest.exp_value, "✨ Quest created successfully!");
        Ok(quest)
    }

    /// Update a quest by its ID
    ///
    /// # Arguments
    ///
    /// * `id` - The quest ID to update
    /// * `req` - The update request containing optional fields to update
    ///
    /// # Returns
    ///
    /// The updated quest if found and updated, None if not found
    ///
    /// # Errors
    ///
    /// Returns an error if the database update fails
    pub async fn update_quest(
        &self,
        id: i64,
        req: UpdateQuestRequest,
    ) -> Result<Option<Quest>, sqlx::Error> {
        tracing::debug!(quest_id = id, "🔄 Updating quest");
        let now = Utc::now();

        // For simplicity, let's update only the fields that are provided
        // In a real app, we'd use a more sophisticated approach
        if let Some(title) = &req.title {
            sqlx::query("UPDATE quests SET title = ?, updated_at = ? WHERE id = ?")
                .bind(title)
                .bind(now)
                .bind(id)
                .execute(&self.pool)
                .await?;
        }

        if let Some(description) = &req.description {
            sqlx::query("UPDATE quests SET description = ?, updated_at = ? WHERE id = ?")
                .bind(description)
                .bind(now)
                .bind(id)
                .execute(&self.pool)
                .await?;
        }

        if let Some(exp_value) = req.exp_value {
            super::reject_negative(exp_value, "exp_value")?;
            sqlx::query("UPDATE quests SET exp_value = ?, updated_at = ? WHERE id = ?")
                .bind(exp_value)
                .bind(now)
                .bind(id)
                .execute(&self.pool)
                .await?;
        }

        if let Some(day_of_week) = req.day_of_week {
            sqlx::query("UPDATE quests SET day_of_week = ?, updated_at = ? WHERE id = ?")
                .bind(day_of_week)
                .bind(now)
                .bind(id)
                .execute(&self.pool)
                .await?;
        }

        if let Some(is_active) = req.is_active {
            sqlx::query("UPDATE quests SET is_active = ?, updated_at = ? WHERE id = ?")
                .bind(is_active)
                .bind(now)
                .bind(id)
                .execute(&self.pool)
                .await?;
        }

        // Return the updated quest
        let result = self.get_quest_by_id(id).await?;
        if result.is_some() {
            tracing::info!(quest_id = id, "✅ Quest updated successfully!");
        }
        Ok(result)
    }

    /// Delete a quest by its ID
    ///
    /// # Arguments
    ///
    /// * `id` - The quest ID to delete
    ///
    /// # Returns
    ///
    /// True if the quest was deleted, false if not found
    ///
    /// # Errors
    ///
    /// Returns an error if the database operation fails
    pub async fn delete_quest(&self, id: i64) -> Result<bool, sqlx::Error> {
        tracing::debug!(quest_id = id, "🗑️  Deleting quest");
        let result = sqlx::query("DELETE FROM quests WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;

        let deleted = result.rows_affected() > 0;
        if deleted {
            tracing::info!(quest_id = id, "💨 Quest deleted!");
        }
        Ok(deleted)
    }

    /// Check if a quest is completed today
    ///
    /// # Arguments
    ///
    /// * `quest_id` - The ID of the quest to check
    /// * `today` - The date to check against
    ///
    /// # Returns
    ///
    /// True if the quest is completed today, false otherwise
    ///
    /// # Errors
    ///
    /// Returns an error if the database query fails
    pub async fn is_quest_completed_today(
        &self,
        quest_id: i64,
        today: NaiveDate,
    ) -> Result<bool, sqlx::Error> {
        tracing::trace!(quest_id, date = %today, "✓ Checking if quest completed today");
        let count: (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM quest_completions WHERE quest_id = ? AND completed_date = ?",
        )
        .bind(quest_id)
        .bind(today)
        .fetch_one(&self.pool)
        .await?;

        Ok(count.0 > 0)
    }

    #[instrument(name = "📋 get_quests_completion_status", skip(self, quest_ids))]
    /// Get completion status for multiple quests on a specific date
    ///
    /// # Arguments
    ///
    /// * `quest_ids` - Slice of quest IDs to check
    /// * `date` - The date to check completion status for
    ///
    /// # Returns
    ///
    /// `HashMap` mapping quest IDs to their completion status (true if completed)
    ///
    /// # Errors
    ///
    /// Returns an error if the database query fails
    pub async fn get_quests_completion_status(
        &self,
        quest_ids: &[i64],
        date: NaiveDate,
    ) -> Result<std::collections::HashMap<i64, bool>, sqlx::Error> {
        tracing::trace!(count = quest_ids.len(), date = %date, "📋 Batch completion check");
        if quest_ids.is_empty() {
            return Ok(std::collections::HashMap::new());
        }

        let placeholders: Vec<&str> = quest_ids.iter().map(|_| "?").collect();
        let query = format!(
            "SELECT quest_id FROM quest_completions WHERE quest_id IN ({}) AND completed_date = ?",
            placeholders.join(", ")
        );

        let mut sql_query = sqlx::query(AssertSqlSafe(query));
        for id in quest_ids {
            sql_query = sql_query.bind(id);
        }
        sql_query = sql_query.bind(date);

        let completed_rows = sql_query.fetch_all(&self.pool).await?;

        let completed_set: std::collections::HashSet<i64> = completed_rows
            .into_iter()
            .map(|row| row.get::<i64, _>(0))
            .collect();

        let mut result = std::collections::HashMap::new();
        for id in quest_ids {
            result.insert(*id, completed_set.contains(id));
        }

        Ok(result)
    }

    #[instrument(name = "🎯 toggle_quest_completion", skip(self))]
    /// Toggle the completion status of a quest for a specific date
    ///
    /// # Arguments
    ///
    /// * `quest_id` - The ID of the quest to toggle
    /// * `date` - The date to toggle completion for
    ///
    /// # Returns
    ///
    /// `ToggleResult` indicating whether a completion was added, removed, or
    /// blocked by the quest's weekly target.
    ///
    /// # Errors
    ///
    /// Returns an error if the database operation fails
    pub async fn toggle_quest_completion(
        &self,
        quest_id: i64,
        date: NaiveDate,
    ) -> Result<ToggleResult, sqlx::Error> {
        let (week_start, week_end) = time::get_week_bounds(date);

        // Serialize the entire toggle, including admission against the weekly cap.
        let mut tx = self.pool.begin_with("BEGIN IMMEDIATE").await?;
        let can_complete: bool = sqlx::query_scalar(
            "SELECT weekly_target IS NULL OR weekly_target > (
                 SELECT COUNT(*) FROM quest_completions
                 WHERE quest_id = ?1 AND completed_date BETWEEN ?2 AND ?3)
             FROM quests WHERE id = ?1",
        )
        .bind(quest_id)
        .bind(week_start)
        .bind(week_end)
        .fetch_one(&mut *tx)
        .await?;

        let deleted =
            sqlx::query("DELETE FROM quest_completions WHERE quest_id = ? AND completed_date = ?")
                .bind(quest_id)
                .bind(date)
                .execute(&mut *tx)
                .await?;
        let result = if deleted.rows_affected() > 0 {
            ToggleResult::NewlyUncompleted
        } else if can_complete {
            sqlx::query(
                "INSERT INTO quest_completions (quest_id, completed_date, quest_title, earned_exp)
                 SELECT id, ?, title, exp_value FROM quests WHERE id = ?",
            )
            .bind(date)
            .bind(quest_id)
            .execute(&mut *tx)
            .await?;
            ToggleResult::NewlyCompleted
        } else {
            ToggleResult::NoChange
        };
        if result != ToggleResult::NoChange {
            sqlx::query(ENSURE_WEEK_GOAL_SQL)
                .bind(week_start)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(result)
    }

    // Settings operations
    /// Get the application settings
    ///
    /// # Returns
    ///
    /// The application settings
    ///
    /// # Errors
    ///
    /// Returns an error if the database query fails
    pub async fn get_settings(&self) -> Result<Settings, sqlx::Error> {
        tracing::debug!("⚙️ Fetching settings");
        sqlx::query_as::<_, Settings>("SELECT * FROM settings WHERE id = 1")
            .fetch_one(&self.pool)
            .await
    }

    /// Update application settings
    ///
    /// # Arguments
    ///
    /// * `req` - The settings update request containing fields to update
    ///
    /// # Returns
    ///
    /// The updated settings
    ///
    /// # Errors
    ///
    /// Returns an error if the database update fails
    pub async fn update_settings(
        &self,
        req: UpdateSettingsRequest,
    ) -> Result<Settings, sqlx::Error> {
        let tz = std::env::var("TZ").ok();
        self.update_settings_on(req, time::today_with_timezone(tz.as_deref()))
            .await
    }

    /// Update the setting and set the goal for the request-local week onwards.
    ///
    /// # Errors
    ///
    /// Returns an error if the goal is negative or the database write fails.
    pub async fn update_settings_on(
        &self,
        req: UpdateSettingsRequest,
        today: NaiveDate,
    ) -> Result<Settings, sqlx::Error> {
        if req.weekly_exp_goal < 0 {
            return Err(sqlx::Error::Protocol(
                "weekly_exp_goal must be non-negative".into(),
            ));
        }
        let (week_start, _) = time::get_week_bounds(today);
        let mut tx = self.pool.begin().await?;
        let settings = sqlx::query_as::<_, Settings>(
            "UPDATE settings SET weekly_exp_goal = ?, updated_at = ? WHERE id = 1 RETURNING *",
        )
        .bind(req.weekly_exp_goal)
        .bind(Utc::now())
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO weekly_goals (week_start, exp_goal) VALUES (?, ?)
             ON CONFLICT (week_start) DO UPDATE SET exp_goal = excluded.exp_goal",
        )
        .bind(week_start)
        .bind(settings.weekly_exp_goal)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(settings)
    }

    // Reward operations
    /// Get all active rewards ordered by required experience
    ///
    /// # Returns
    ///
    /// Vector of active rewards sorted by required EXP ascending
    ///
    /// # Errors
    ///
    /// Returns an error if the database query fails
    pub async fn get_available_rewards(&self) -> Result<Vec<Reward>, sqlx::Error> {
        tracing::trace!("🎁 Fetching available rewards");
        sqlx::query_as::<_, Reward>(
            "SELECT * FROM rewards WHERE is_active = TRUE ORDER BY required_exp",
        )
        .fetch_all(&self.pool)
        .await
    }

    /// Create a new reward
    ///
    /// # Arguments
    ///
    /// * `req` - The reward creation request containing title, description, and `required_exp`
    ///
    /// # Returns
    ///
    /// The created reward
    ///
    /// # Errors
    ///
    /// Returns an error if the database insert fails
    pub async fn create_reward(&self, req: CreateRewardRequest) -> Result<Reward, sqlx::Error> {
        tracing::debug!(title = %req.title, exp = req.required_exp, "🎁 Creating new reward");
        if req.required_exp < 0 {
            return Err(sqlx::Error::Protocol(
                "required_exp must be non-negative".into(),
            ));
        }
        let now = Utc::now();
        let reward = sqlx::query_as::<_, Reward>(
            "INSERT INTO rewards (title, description, required_exp, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?) RETURNING *",
        )
        .bind(&req.title)
        .bind(&req.description)
        .bind(req.required_exp)
        .bind(now)
        .bind(now)
        .fetch_one(&self.pool)
        .await?;

        tracing::info!(reward_id = reward.id, title = %reward.title, "✨ Reward created!");
        Ok(reward)
    }

    /// Get all quests (including inactive) for the editor
    ///
    /// # Returns
    ///
    /// Vector of all quests in schedule order
    ///
    /// # Errors
    ///
    /// Returns an error if the database query fails
    pub async fn get_all_quests(&self) -> Result<Vec<Quest>, sqlx::Error> {
        tracing::debug!("📋 Fetching all quests for editor");
        sqlx::query_as::<_, Quest>(
            "SELECT * FROM quests ORDER BY (day_of_week + 6) % 7, sort_order, created_at, id",
        )
        .fetch_all(&self.pool)
        .await
    }

    /// Get all rewards (including inactive) for the editor
    ///
    /// # Returns
    ///
    /// Vector of all rewards ordered by required EXP and creation date
    ///
    /// # Errors
    ///
    /// Returns an error if the database query fails
    pub async fn get_all_rewards(&self) -> Result<Vec<Reward>, sqlx::Error> {
        tracing::debug!("🎁 Fetching all rewards for editor");
        sqlx::query_as::<_, Reward>("SELECT * FROM rewards ORDER BY required_exp, created_at")
            .fetch_all(&self.pool)
            .await
    }

    /// Get a reward by ID
    ///
    /// # Arguments
    ///
    /// * `id` - The reward ID to look up
    ///
    /// # Returns
    ///
    /// The reward if found, None if not found
    ///
    /// # Errors
    ///
    /// Returns an error if the database query fails
    pub async fn get_reward_by_id(&self, id: i64) -> Result<Option<Reward>, sqlx::Error> {
        tracing::trace!(reward_id = id, "🔍 Looking up reward by ID");
        sqlx::query_as::<_, Reward>("SELECT * FROM rewards WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
    }

    /// Update a reward by its ID
    ///
    /// # Arguments
    ///
    /// * `id` - The reward ID to update
    /// * `req` - The update request containing optional fields to update
    ///
    /// # Returns
    ///
    /// The updated reward if found and updated, None if not found
    ///
    /// # Errors
    ///
    /// Returns an error if the database update fails
    pub async fn update_reward(
        &self,
        id: i64,
        req: UpdateRewardRequest,
    ) -> Result<Option<Reward>, sqlx::Error> {
        tracing::debug!(reward_id = id, "🔄 Updating reward");
        let now = Utc::now();

        if let Some(title) = &req.title {
            sqlx::query("UPDATE rewards SET title = ?, updated_at = ? WHERE id = ?")
                .bind(title)
                .bind(now)
                .bind(id)
                .execute(&self.pool)
                .await?;
        }

        if let Some(description) = &req.description {
            sqlx::query("UPDATE rewards SET description = ?, updated_at = ? WHERE id = ?")
                .bind(description)
                .bind(now)
                .bind(id)
                .execute(&self.pool)
                .await?;
        }

        if let Some(required_exp) = req.required_exp {
            if required_exp < 0 {
                return Err(sqlx::Error::Protocol(
                    "required_exp must be non-negative".into(),
                ));
            }
            sqlx::query("UPDATE rewards SET required_exp = ?, updated_at = ? WHERE id = ?")
                .bind(required_exp)
                .bind(now)
                .bind(id)
                .execute(&self.pool)
                .await?;
        }

        if let Some(is_active) = req.is_active {
            sqlx::query("UPDATE rewards SET is_active = ?, updated_at = ? WHERE id = ?")
                .bind(is_active)
                .bind(now)
                .bind(id)
                .execute(&self.pool)
                .await?;
        }

        let result = self.get_reward_by_id(id).await?;
        if result.is_some() {
            tracing::info!(reward_id = id, "✅ Reward updated successfully!");
        }
        Ok(result)
    }

    /// Delete a reward by its ID
    ///
    /// # Arguments
    ///
    /// * `id` - The reward ID to delete
    ///
    /// # Returns
    ///
    /// True if the reward was deleted, false if not found
    ///
    /// # Errors
    ///
    /// Returns an error if the database operation fails
    pub async fn delete_reward(&self, id: i64) -> Result<bool, sqlx::Error> {
        tracing::debug!(reward_id = id, "🗑️  Deleting reward");
        let result = sqlx::query("DELETE FROM rewards WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;

        let deleted = result.rows_affected() > 0;
        if deleted {
            tracing::info!(reward_id = id, "💨 Reward deleted!");
        }
        Ok(deleted)
    }
}
