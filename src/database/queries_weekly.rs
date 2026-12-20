use chrono::{Datelike, NaiveDate, TimeDelta, Utc};
use sqlx::{Row, SqlitePool};
use std::collections::HashSet;
use std::env;
use std::path::Path;
use tracing::instrument;

use crate::models::{
    ClaimState, CreateQuestRequest, CreateRewardRequest, Quest, QuestCompletion, Reward, Settings,
    ToggleResult, UpdateQuestRequest, UpdateRewardRequest, UpdateSettingsRequest, WeeklyChampion,
    WeeklyRewardDisplay,
};

use super::{Database, SetOrRemove, queries_stats::capped_i32};

impl Database {
    // Statistics and calculations
    #[instrument(name = "🧮 calculate_weekly_exp", skip(self))]
    /// Calculate total experience earned in a week
    ///
    /// # Arguments
    ///
    /// * `week_start` - Start date of the week (inclusive)
    /// * `week_end` - End date of the week (inclusive)
    ///
    /// # Returns
    ///
    /// Total experience earned in the specified week
    ///
    /// # Errors
    ///
    /// Returns an error if the database query fails
    pub async fn calculate_weekly_exp(
        &self,
        week_start: NaiveDate,
        week_end: NaiveDate,
    ) -> Result<i32, sqlx::Error> {
        tracing::trace!(week_start = %week_start, week_end = %week_end, "🧮 Calculating weekly EXP");
        let exp: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(earned_exp), 0) FROM quest_completions
             WHERE completed_date BETWEEN ? AND ?",
        )
        .bind(week_start)
        .bind(week_end)
        .fetch_one(&self.pool)
        .await?;

        Ok(capped_i32(exp))
    }

    /// Record the live goal if tracking hasn't reached this week yet.
    async fn record_week_goal(
        connection: &mut sqlx::SqliteConnection,
        week_start: NaiveDate,
    ) -> Result<i32, sqlx::Error> {
        sqlx::query(super::queries_core::ENSURE_WEEK_GOAL_SQL)
            .bind(week_start)
            .execute(&mut *connection)
            .await?;

        sqlx::query_scalar("SELECT exp_goal FROM weekly_goals WHERE week_start <= ? ORDER BY week_start DESC LIMIT 1")
            .bind(week_start)
            .fetch_one(connection)
            .await
    }

    /// Observed weekly capacities strictly before the displayed week.
    ///
    /// # Errors
    /// Returns database errors.
    pub async fn get_week_capacities(
        &self,
        before: NaiveDate,
    ) -> Result<Vec<(NaiveDate, i32)>, sqlx::Error> {
        sqlx::query_as("SELECT week_start, capacity FROM weekly_capacities WHERE week_start < ?")
            .bind(before)
            .fetch_all(&self.pool)
            .await
    }

    /// Daily stats follow navigation; weekly availability always follows today.
    ///
    /// # Errors
    /// Returns database errors.
    pub async fn get_week_stats_on(
        &self,
        selected_date: NaiveDate,
        today: NaiveDate,
        week_start: NaiveDate,
        week_end: NaiveDate,
    ) -> Result<crate::models::QuestStats, sqlx::Error> {
        let weekday = selected_date.weekday().num_days_from_sunday().cast_signed();
        let mut connection = self.pool.acquire().await?;
        // Start with immutable earned EXP, even for retired cards. Price only
        // uncompleted slots at current rates. Each remaining date fits one flex rep.
        let totals = sqlx::query(
            "WITH done AS (
                SELECT quest_id, completed_date, earned_exp FROM quest_completions
                WHERE completed_date BETWEEN ?1 AND ?2
             ), slots AS (
                SELECT q.exp_value, CASE WHEN q.weekly_target IS NULL THEN q.day_of_week END AS fixed_day,
                  CASE WHEN q.weekly_target IS NULL THEN COUNT(d.quest_id) = 0
                       ELSE MAX(0, q.weekly_target - COUNT(d.quest_id)) END AS left_count,
                  CASE WHEN q.weekly_target IS NULL THEN (q.day_of_week + 6) % 7 >= ?3
                       ELSE 7 - ?3 - COUNT(d.quest_id) FILTER (WHERE d.completed_date >= ?4) END AS days_left
                FROM quests q LEFT JOIN done d ON d.quest_id = q.id
                   AND (q.weekly_target IS NOT NULL OR
                        q.day_of_week = CAST(strftime('%w', d.completed_date) AS INTEGER))
                WHERE q.is_active GROUP BY q.id
             )
             SELECT (SELECT COALESCE(SUM(earned_exp), 0) FROM done) AS earned,
                    COALESCE(SUM(exp_value * left_count), 0) AS unearned,
                    COALESCE(SUM(exp_value * MIN(left_count, days_left)), 0) AS available,
                    (SELECT capacity FROM weekly_capacities WHERE week_start = ?1) AS recorded,
                    (SELECT exp_goal FROM weekly_goals WHERE week_start <= ?1
                     ORDER BY week_start DESC LIMIT 1) AS goal,
                    (SELECT COALESCE(SUM(earned_exp), 0) FROM done WHERE completed_date = ?5) AS earned_today,
                    (SELECT COUNT(*) FROM done WHERE completed_date = ?5) AS completed,
                    (SELECT COUNT(*) FROM done d LEFT JOIN quests q ON q.id = d.quest_id AND q.is_active
                      AND (q.weekly_target IS NOT NULL OR q.day_of_week = ?6)
                      WHERE d.completed_date = ?5 AND q.id IS NULL) AS archived,
                    COALESCE(SUM(left_count) FILTER (WHERE fixed_day = ?6), 0) AS remaining,
                    COALESCE(SUM(exp_value * left_count) FILTER (WHERE fixed_day = ?6), 0) AS remaining_exp
             FROM slots"
        ).bind(week_start).bind(week_end).bind((today - week_start).num_days().clamp(0,7))
            .bind(today).bind(selected_date).bind(weekday).fetch_one(&mut *connection).await?;
        let earned: i64 = totals.try_get("earned")?;
        let earned_exp: i64 = totals.try_get("earned_today")?;
        let completed: i64 = totals.try_get("completed")?;
        let capacity = capped_i32(earned.saturating_add(totals.try_get("unearned")?));
        if totals.try_get::<Option<i32>, _>("recorded")? != Some(capacity) {
            sqlx::query("INSERT INTO weekly_capacities (week_start, capacity) VALUES (?, ?)
                         ON CONFLICT(week_start) DO UPDATE SET capacity = excluded.capacity
                         WHERE NOT EXISTS (SELECT 1 FROM weekly_capacities WHERE week_start > excluded.week_start)")
                .bind(week_start).bind(capacity).execute(&mut *connection).await?;
        }
        let goal = match totals.try_get("goal")? {
            Some(goal) => goal,
            None => Self::record_week_goal(&mut connection, week_start).await?,
        };
        Ok(crate::models::QuestStats {
            archived: capped_i32(totals.try_get("archived")?),
            exp_today: capped_i32(earned_exp),
            exp_today_max: capped_i32(earned_exp.saturating_add(totals.try_get("remaining_exp")?)),
            quests_completed: capped_i32(completed),
            quests_total: capped_i32(completed.saturating_add(totals.try_get("remaining")?)),
            week_exp: capped_i32(earned),
            week_exp_max: goal,
            week_capacity: capacity,
            week_available: capped_i32(totals.try_get("available")?),
        })
    }

    // Reward claiming logic
    #[instrument(name = "🎁 get_weekly_reward_status", skip(self))]
    /// Get the status of all rewards for a specific week
    ///
    /// # Arguments
    ///
    /// * `week_start` - Start date of the week (inclusive)
    /// * `today` - Today's date
    ///
    /// # Returns
    ///
    /// Vector of weekly reward display objects showing claim status
    ///
    /// # Errors
    ///
    /// Returns an error if any of the database queries fail
    pub async fn get_weekly_reward_status(
        &self,
        week_start: NaiveDate,
        today: NaiveDate,
    ) -> Result<Vec<WeeklyRewardDisplay>, sqlx::Error> {
        tracing::trace!(week_start = %week_start, today = %today, "🎁 Fetching reward status");
        let week_end = week_start
            .checked_add_signed(TimeDelta::days(6))
            .ok_or_else(|| sqlx::Error::Protocol("Date overflow in week_end".into()))?;
        let weekly_exp = self.calculate_weekly_exp(week_start, week_end).await?;

        let is_sunday = today.weekday().num_days_from_sunday() == 0;
        let can_claim_this_week = today >= week_start && today <= week_end && is_sunday;

        let rewards = self.get_available_rewards().await?;
        let claimed_reward_ids = self
            .get_claimed_reward_ids_for_week(week_start, week_end)
            .await?;

        let mut result = Vec::new();
        for reward in rewards {
            let is_claimed = claimed_reward_ids.contains(&reward.id);
            let has_enough_exp = weekly_exp >= reward.required_exp;

            let state = if is_claimed {
                ClaimState::Claimed
            } else if can_claim_this_week && has_enough_exp {
                ClaimState::Claimable
            } else {
                ClaimState::Locked
            };

            result.push(WeeklyRewardDisplay {
                id: reward.id,
                title: reward.title,
                description: reward.description,
                required_exp: reward.required_exp,
                weekly_exp,
                state,
                can_claim_today: can_claim_this_week,
            });
        }

        Ok(result)
    }

    async fn get_claimed_reward_ids_for_week(
        &self,
        week_start: NaiveDate,
        week_end: NaiveDate,
    ) -> Result<HashSet<i64>, sqlx::Error> {
        let rows = sqlx::query(
            "SELECT DISTINCT reward_id FROM reward_claims
             WHERE claimed_date >= ? AND claimed_date <= ?",
        )
        .bind(week_start)
        .bind(week_end)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.into_iter().map(|row| row.get("reward_id")).collect())
    }

    #[instrument(name = "🏆 claim_reward_for_week", skip(self))]
    /// Claim a reward for a specific week using an explicit request-local date.
    ///
    /// Returns false if the date is not that week's Sunday, EXP is too low, or the reward is already claimed.
    ///
    /// # Errors
    ///
    /// Returns an error if the database query fails.
    ///
    /// # Panics
    ///
    /// Panics if the week end date overflows.
    pub async fn claim_reward_for_week_on(
        &self,
        reward_id: i64,
        week_start: NaiveDate,
        today: NaiveDate,
    ) -> Result<bool, sqlx::Error> {
        let week_end = week_start
            .checked_add_days(chrono::Days::new(6))
            .unwrap_or_else(|| panic!("date overflow"));
        let is_sunday = today.weekday().num_days_from_sunday() == 0;

        if today < week_start || today > week_end || !is_sunday {
            tracing::warn!(reward_id, "Claim attempted outside valid period");
            return Ok(false);
        }

        let reward =
            sqlx::query_as::<_, Reward>("SELECT * FROM rewards WHERE id = ? AND is_active = TRUE")
                .bind(reward_id)
                .fetch_optional(&self.pool)
                .await?;

        let Some(reward) = reward else {
            return Ok(false);
        };

        let weekly_exp = self.calculate_weekly_exp(week_start, week_end).await?;
        if weekly_exp < reward.required_exp {
            tracing::warn!(
                reward_id,
                weekly_exp,
                required = reward.required_exp,
                "Insufficient EXP to claim reward"
            );
            return Ok(false);
        }

        let existing_claim: (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM reward_claims
             WHERE reward_id = ? AND claimed_date >= ? AND claimed_date <= ?",
        )
        .bind(reward_id)
        .bind(week_start)
        .bind(week_end)
        .fetch_one(&self.pool)
        .await?;

        if existing_claim.0 > 0 {
            return Ok(false);
        }

        let claimed_date = today;
        match sqlx::query("INSERT INTO reward_claims (reward_id, claimed_date) VALUES (?, ?)")
            .bind(reward_id)
            .bind(claimed_date)
            .execute(&self.pool)
            .await
        {
            Ok(_) => {}
            Err(sqlx::Error::Database(db_err)) if db_err.is_unique_violation() => {
                return Ok(false);
            }
            Err(e) => return Err(e),
        }

        let rewards = self.get_weekly_reward_status(week_start, today).await?;
        let all_rewards_claimed = rewards
            .iter()
            .filter(|r| r.state == ClaimState::Claimed)
            .count()
            == rewards.len()
            && !rewards.is_empty();

        if all_rewards_claimed {
            // Intentionally ignore result - weekly champion creation is an optional bonus
            drop(self.create_weekly_champion(week_start).await);
        }

        tracing::info!(reward_id, title = %reward.title, "Reward claimed successfully!");
        Ok(true)
    }

    /// Create a new weekly champion record
    ///
    /// # Arguments
    ///
    /// * `week_start` - Start date of the week
    ///
    /// # Returns
    ///
    /// The created weekly champion record
    ///
    /// # Errors
    ///
    /// Returns an error if the database insert fails
    pub async fn create_weekly_champion(
        &self,
        week_start: NaiveDate,
    ) -> Result<WeeklyChampion, sqlx::Error> {
        tracing::info!(week_start = %week_start, "🏆 Creating weekly champion record");
        let now = Utc::now();
        sqlx::query_as::<_, WeeklyChampion>(
            "INSERT INTO weekly_champions (week_start, earned_at) VALUES (?, ?) RETURNING *",
        )
        .bind(week_start)
        .bind(now)
        .fetch_one(&self.pool)
        .await
    }

    /// Claim a reward for a specific week (test-only version without Sunday check)
    ///
    /// # Errors
    ///
    /// Returns `sqlx::Error` if the database query fails.
    #[cfg(test)]
    pub async fn claim_reward(
        &self,
        reward_id: i64,
        week_start: NaiveDate,
    ) -> Result<bool, sqlx::Error> {
        let reward =
            sqlx::query_as::<_, Reward>("SELECT * FROM rewards WHERE id = ? AND is_active = TRUE")
                .bind(reward_id)
                .fetch_optional(&self.pool)
                .await?;

        let Some(reward) = reward else {
            return Ok(false);
        };

        let week_end = week_start
            .checked_add_signed(TimeDelta::days(6))
            .ok_or_else(|| sqlx::Error::Protocol("Date overflow in week_end".into()))?;
        let weekly_exp = self.calculate_weekly_exp(week_start, week_end).await?;

        if weekly_exp < reward.required_exp {
            return Ok(false);
        }

        let existing_claim: (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM reward_claims
             WHERE reward_id = ? AND claimed_date >= ? AND claimed_date <= ?",
        )
        .bind(reward_id)
        .bind(week_start)
        .bind(week_end)
        .fetch_one(&self.pool)
        .await?;

        if existing_claim.0 > 0 {
            return Ok(false);
        }

        let claimed_date = week_start
            .checked_add_signed(TimeDelta::days(6))
            .ok_or_else(|| sqlx::Error::Protocol("Date overflow in claimed_date".into()))?;
        sqlx::query("INSERT INTO reward_claims (reward_id, claimed_date) VALUES (?, ?)")
            .bind(reward_id)
            .bind(claimed_date)
            .execute(&self.pool)
            .await?;

        Ok(true)
    }
}
