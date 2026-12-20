//! Atomic replacement of the recurring quest schedule.
use std::collections::HashSet;

use chrono::{NaiveDate, TimeDelta};
use serde::{Deserialize, Serialize};
use sqlx::{Sqlite, SqliteConnection, Transaction};

use super::Database;

#[derive(Debug, Deserialize, Serialize)]
struct Details {
    description: Option<String>,
    image: Option<crate::models::FileUpload>,
}

#[derive(Debug, Deserialize, Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Card {
    id: Option<i64>,
    source_id: Option<i64>,
    #[sqlx(skip)]
    #[serde(skip_serializing_if = "Option::is_none")]
    details: Option<Details>,
    title: String,
    day: i32,
    weekly_target: Option<i32>,
    exp: i32,
    weight: i32,
    pinned: bool,
}

#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct Schedule {
    budget: i32,
    quests: Vec<Card>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Board {
    revision: i64,
    monday: NaiveDate,
    next_monday: NaiveDate,
    pending: bool,
    goal: i32,
    #[serde(flatten)]
    schedule: Schedule,
}

#[derive(Deserialize)]
pub(crate) struct Version {
    revision: i64,
    monday: NaiveDate,
}

#[derive(Deserialize)]
pub(crate) struct Save {
    #[serde(flatten)]
    pub(crate) version: Version,
    #[serde(default)]
    immediate: bool,
    #[serde(flatten)]
    schedule: Schedule,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum PlanError {
    #[error("The week or plan changed. Reload before editing.")]
    Stale,
    #[error("{0}")]
    Invalid(&'static str),
    #[error("Could not read or save the week plan.")]
    Database(#[from] sqlx::Error),
    #[error("Could not read or save the scheduled plan.")]
    Data(#[from] serde_json::Error),
}

impl Schedule {
    async fn validate(&mut self, db: &mut SqliteConnection) -> Result<(), PlanError> {
        if self.quests.len() > 500 || !(0..=1_000_000).contains(&self.budget) {
            return Err(PlanError::Invalid(
                "Use at most 500 quests and a budget of 0–1,000,000 EXP.",
            ));
        }
        let live: HashSet<i64> = sqlx::query_scalar("SELECT id FROM quests WHERE is_active")
            .fetch_all(db)
            .await?
            .into_iter()
            .collect();
        let mut seen = HashSet::new();
        for card in &mut self.quests {
            if let Some(details) = &card.details {
                if card.id.is_some() || card.source_id.is_some() {
                    return Err(PlanError::Invalid(
                        "Only new quests accept initial details.",
                    ));
                }
                if let Some(image) = &details.image {
                    image.decode().map_err(PlanError::Invalid)?;
                }
            }
            card.title = card.title.trim().to_owned();
            if card.title.is_empty() || card.title.chars().count() > 200 {
                return Err(PlanError::Invalid("Use 1–200 characters per quest title."));
            }
            if !(0..=6).contains(&card.day)
                || !(0..=1_000_000).contains(&card.exp)
                || !(1..=3).contains(&card.weight)
            {
                return Err(PlanError::Invalid("Invalid day, EXP or effort."));
            }
            if card
                .weekly_target
                .is_some_and(|target| !(1..=7).contains(&target))
            {
                return Err(PlanError::Invalid(
                    "Use a weekly target of 1–7 completions.",
                ));
            }
            if card
                .id
                .is_some_and(|id| !seen.insert(id) || card.source_id.is_some())
            {
                return Err(PlanError::Invalid("Duplicate or ambiguous quest."));
            }
            if card
                .id
                .or(card.source_id)
                .is_some_and(|id| !live.contains(&id))
            {
                return Err(PlanError::Stale);
            }
        }
        Ok(())
    }

    async fn apply(&self, db: &mut SqliteConnection) -> Result<(), sqlx::Error> {
        // Clear the pending marker inside the same transaction, before touching live rows.
        sqlx::query("UPDATE week_plan SET budget = ?, pending = NULL, starts = NULL, revision = revision + 1")
            .bind(self.budget).execute(&mut *db).await?;
        let mut remove = sqlx::query_scalar::<_, i64>("SELECT id FROM quests WHERE is_active")
            .fetch_all(&mut *db)
            .await?
            .into_iter()
            .collect::<HashSet<_>>();
        for (index, card) in self.quests.iter().enumerate() {
            let position =
                i64::try_from(index).map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
            if let Some(id) = card.id {
                remove.remove(&id);
                sqlx::query("UPDATE quests SET title = ?, day_of_week = ?, weekly_target = ?, exp_value = ?, weight = ?, pinned = ?, sort_order = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?")
                    .bind(&card.title).bind(card.day).bind(card.weekly_target).bind(card.exp).bind(card.weight).bind(card.pinned).bind(position).bind(id)
                    .execute(&mut *db).await?;
            } else {
                // Copies inherit stored details; brand new cards may supply their own.
                let details = card.details.as_ref();
                let description = details.and_then(|d| d.description.as_deref());
                let (image, mime) = details
                    .and_then(|d| d.image.as_ref())
                    .map(crate::models::FileUpload::decode)
                    .transpose()
                    .map_err(|why| sqlx::Error::Protocol(why.into()))?
                    .unzip();
                sqlx::query("INSERT INTO quests(title, day_of_week, weekly_target, exp_value, weight, pinned, sort_order, description, image_data, image_content_type)
                    SELECT ?, ?, ?, ?, ?, ?, ?, COALESCE(q.description, ?), COALESCE(q.image_data, ?), COALESCE(q.image_content_type, ?)
                    FROM (SELECT 1) LEFT JOIN quests q ON q.id = ?")
                    .bind(&card.title).bind(card.day).bind(card.weekly_target).bind(card.exp).bind(card.weight).bind(card.pinned).bind(position).bind(description).bind(image).bind(mime).bind(card.source_id)
                    .execute(&mut *db).await?;
            }
        }
        for id in remove {
            sqlx::query("DELETE FROM quests WHERE id = ?")
                .bind(id)
                .execute(&mut *db)
                .await?;
        }
        Ok(())
    }
}

async fn read_board(
    db: &mut SqliteConnection,
    monday: NaiveDate,
    current: bool,
) -> Result<Board, PlanError> {
    let (revision, budget, pending, goal): (i64, Option<i32>, Option<String>, i32) =
        sqlx::query_as(
            "SELECT revision, budget, pending, weekly_exp_goal FROM week_plan CROSS JOIN settings",
        )
        .fetch_one(&mut *db)
        .await?;
    let schedule = if let Some(json) = pending.as_ref().filter(|_| !current) {
        serde_json::from_str(json)?
    } else {
        let quests = sqlx::query_as::<_, Card>("SELECT id, NULL AS source_id, title, day_of_week AS day, weekly_target, exp_value AS exp, weight, pinned FROM quests WHERE is_active ORDER BY CASE WHEN weekly_target IS NULL THEN (day_of_week + 6) % 7 ELSE 7 END, sort_order, created_at, id")
            .fetch_all(&mut *db).await?;
        let budget = budget.unwrap_or_else(|| {
            quests.iter().fold(0_i32, |n, q| {
                n.saturating_add(q.exp.saturating_mul(q.weekly_target.unwrap_or(1)))
            })
        });
        Schedule { budget, quests }
    };
    Ok(Board {
        revision,
        monday,
        next_monday: monday + TimeDelta::weeks(1),
        pending: pending.is_some(),
        goal,
        schedule,
    })
}

impl Database {
    pub(crate) async fn board(&self, monday: NaiveDate, current: bool) -> Result<Board, PlanError> {
        let mut tx = self.pool.begin().await?;
        let board = read_board(&mut tx, monday, current).await?;
        tx.commit().await?;
        Ok(board)
    }

    async fn begin_plan(
        &self,
        monday: NaiveDate,
        version: &Version,
    ) -> Result<Transaction<'static, Sqlite>, PlanError> {
        if monday != version.monday {
            return Err(PlanError::Stale);
        }
        let mut tx = self.pool.begin().await?;
        let change = sqlx::query("UPDATE week_plan SET revision = revision + 1 WHERE revision = ?")
            .bind(version.revision)
            .execute(&mut *tx)
            .await?;
        if change.rows_affected() != 1 {
            return Err(PlanError::Stale);
        }
        Ok(tx)
    }

    pub(crate) async fn save_plan(
        &self,
        monday: NaiveDate,
        mut save: Save,
    ) -> Result<Board, PlanError> {
        let mut tx = self.begin_plan(monday, &save.version).await?;
        save.schedule.validate(&mut tx).await?;
        if save.immediate {
            save.schedule.apply(&mut tx).await?;
        } else {
            sqlx::query("UPDATE week_plan SET starts = ?, pending = ?")
                .bind(monday + TimeDelta::weeks(1))
                .bind(serde_json::to_string(&save.schedule)?)
                .execute(&mut *tx)
                .await?;
        }
        let board = read_board(&mut tx, monday, false).await?;
        tx.commit().await?;
        Ok(board)
    }

    pub(crate) async fn discard_plan(
        &self,
        monday: NaiveDate,
        version: &Version,
    ) -> Result<Board, PlanError> {
        let mut tx = self.begin_plan(monday, version).await?;
        sqlx::query("UPDATE week_plan SET starts = NULL, pending = NULL")
            .execute(&mut *tx)
            .await?;
        let board = read_board(&mut tx, monday, true).await?;
        tx.commit().await?;
        Ok(board)
    }

    pub(crate) async fn activate_plan(&self, monday: NaiveDate) -> Result<(), PlanError> {
        let due: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM week_plan WHERE starts <= ?)")
                .bind(monday)
                .fetch_one(&self.pool)
                .await?;
        if !due {
            return Ok(());
        }
        let mut tx = self.pool.begin().await?;
        // Claim once under the write lock even if multiple requests cross Monday together.
        let pending: Option<String> = sqlx::query_scalar(
            "UPDATE week_plan SET revision = revision + 1 WHERE starts <= ? RETURNING pending",
        )
        .bind(monday)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(json) = pending {
            let schedule: Schedule = serde_json::from_str(&json)?;
            schedule.apply(&mut tx).await?;
        }
        tx.commit().await?;
        Ok(())
    }
}
