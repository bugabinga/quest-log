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
    pub(super) async fn ensure_week_goal(&self, week_start: NaiveDate) -> Result<i32, sqlx::Error> {
        const GOAL: &str = "SELECT exp_goal FROM weekly_goals WHERE week_start <= ? ORDER BY week_start DESC LIMIT 1";
        if let Some(exp_goal) = sqlx::query_scalar(GOAL)
            .bind(week_start)
            .fetch_optional(&self.pool)
            .await?
        {
            return Ok(exp_goal);
        }

        sqlx::query(
            "INSERT INTO weekly_goals (week_start, exp_goal)
             SELECT ?, weekly_exp_goal FROM settings WHERE id = 1
             AND NOT EXISTS (SELECT 1 FROM weekly_goals WHERE week_start <= ?)",
        )
        .bind(week_start)
        .bind(week_start)
        .execute(&self.pool)
        .await?;

        sqlx::query_scalar(GOAL)
            .bind(week_start)
            .fetch_one(&self.pool)
            .await
    }

    #[instrument(name = "📊 get_week_stats", skip(self))]
    /// Get statistics for a week
    ///
    /// # Arguments
    ///
    /// * `selected_date` - Date whose daily statistics to return
    /// * `week_start` - Start date of the week (inclusive)
    /// * `week_end` - End date of the week (inclusive)
    ///
    /// # Returns
    ///
    /// Weekly statistics including completed quests and experience
    ///
    /// # Errors
    ///
    /// Returns an error if any of the database queries fail
    pub async fn get_week_stats(
        &self,
        selected_date: NaiveDate,
        week_start: NaiveDate,
        week_end: NaiveDate,
    ) -> Result<crate::models::QuestStats, sqlx::Error> {
        tracing::debug!(selected_date = %selected_date, week_start = %week_start, week_end = %week_end, "📊 Getting week stats");
        let day_of_week = selected_date.weekday().num_days_from_sunday().cast_signed();

        let (earned_exp, completed, remaining_exp, remaining): (i64, i64, i64, i64) =
            sqlx::query_as(
                "SELECT earned.exp, earned.count, remaining.exp, remaining.count
                 FROM (
                     SELECT COALESCE(SUM(earned_exp), 0) AS exp, COUNT(*) AS count
                     FROM quest_completions WHERE completed_date = ?1
                 ) AS earned
                 CROSS JOIN (
                     SELECT COALESCE(SUM(q.exp_value), 0) AS exp, COUNT(*) AS count
                     FROM quests q WHERE q.day_of_week = ?2 AND q.is_active = TRUE
                     AND NOT EXISTS (
                         SELECT 1 FROM quest_completions c
                         WHERE c.quest_id = q.id AND c.completed_date = ?1
                     )
                 ) AS remaining",
            )
            .bind(selected_date)
            .bind(day_of_week)
            .fetch_one(&self.pool)
            .await?;

        let week_exp = self.calculate_weekly_exp(week_start, week_end).await?;
        let week_exp_max = self.ensure_week_goal(week_start).await?;

        Ok(crate::models::QuestStats {
            exp_today: capped_i32(earned_exp),
            exp_today_max: capped_i32(earned_exp.saturating_add(remaining_exp)),
            quests_completed: capped_i32(completed),
            quests_total: capped_i32(completed.saturating_add(remaining)),
            week_exp,
            week_exp_max,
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
