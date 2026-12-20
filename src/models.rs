use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

/// Quest model representing a daily quest that players can complete.
#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct Quest {
    /// Timestamp when the quest was created.
    pub created_at: DateTime<Utc>,
    /// Fixed weekday (0=Sunday, 6=Saturday), ignored for flexible quests.
    pub day_of_week: i32,
    /// Flexible completions per week, at most one per day.
    #[sqlx(default)]
    pub weekly_target: Option<i32>,
    /// Optional description providing quest details.
    pub description: Option<String>,
    /// Experience points awarded for completing the quest.
    pub exp_value: i32,
    /// Unique identifier for the quest.
    pub id: i64,
    /// MIME content type of the quest image (if any).
    pub image_content_type: Option<String>,
    /// Binary image data for the quest (if any).
    pub image_data: Option<Vec<u8>>,
    /// Whether the quest is currently active and available.
    pub is_active: bool,
    /// Title of the quest.
    pub title: String,
    /// Timestamp when the quest was last updated.
    pub updated_at: DateTime<Utc>,
}

/// Quest completion tracking - records when a quest was completed on a specific date.
#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct QuestCompletion {
    /// The date when the quest was completed.
    pub completed_date: NaiveDate,
    /// Timestamp when the completion record was created.
    pub created_at: DateTime<Utc>,
    /// Unique identifier for the completion record.
    pub id: i64,
    /// Reference to the completed quest.
    pub quest_id: i64,
}

/// Reward model representing an unlockable reward based on experience points.
#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct Reward {
    /// Timestamp when the reward was created.
    pub created_at: DateTime<Utc>,
    /// Optional description of the reward.
    pub description: Option<String>,
    /// Unique identifier for the reward.
    pub id: i64,
    /// MIME content type of the reward image (if any).
    pub image_content_type: Option<String>,
    /// Binary image data for the reward (if any).
    pub image_data: Option<Vec<u8>>,
    /// Whether the reward is currently active and claimable.
    pub is_active: bool,
    /// Experience points required to claim this reward.
    pub required_exp: i32,
    /// Title of the reward.
    pub title: String,
    /// Timestamp when the reward was last updated.
    pub updated_at: DateTime<Utc>,
}

/// Application settings stored as a single row in the database.
#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct Settings {
    /// Always 1 - single row table identifier.
    pub id: i32,
    /// Timestamp when settings were last updated.
    pub updated_at: DateTime<Utc>,
    /// Weekly experience goal for players.
    pub weekly_exp_goal: i32,
}

/// Request payload for creating a new quest.
#[derive(Debug, Deserialize)]
pub struct CreateQuestRequest {
    /// Day of the week (0=Sunday, 6=Saturday).
    pub day_of_week: i32,
    /// Optional description for the quest.
    pub description: Option<String>,
    /// Optional experience value (defaults to a standard value).
    pub exp_value: Option<i32>,
    /// Title of the quest.
    pub title: String,
}

/// Request payload for updating an existing quest.
#[derive(Debug, Deserialize)]
pub struct UpdateQuestRequest {
    /// Updated day of the week.
    pub day_of_week: Option<i32>,
    /// Updated description.
    pub description: Option<String>,
    /// Updated experience value.
    pub exp_value: Option<i32>,
    /// Updated active status.
    pub is_active: Option<bool>,
    /// Updated title.
    pub title: Option<String>,
}

/// Request payload for creating a new reward.
#[derive(Debug, Deserialize)]
pub struct CreateRewardRequest {
    /// Optional description for the reward.
    pub description: Option<String>,
    /// Experience points required to claim the reward.
    pub required_exp: i32,
    /// Title of the reward.
    pub title: String,
}

/// Request payload for updating an existing reward.
#[derive(Debug, Deserialize)]
pub struct UpdateRewardRequest {
    /// Updated description.
    pub description: Option<String>,
    /// Updated active status.
    pub is_active: Option<bool>,
    /// Updated required experience points.
    pub required_exp: Option<i32>,
    /// Updated title.
    pub title: Option<String>,
}

/// Request payload for updating application settings.
#[derive(Debug, Deserialize)]
pub struct UpdateSettingsRequest {
    /// New weekly experience goal.
    pub weekly_exp_goal: i32,
}

/// Maximum decoded image upload size.
pub const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;

/// Maximum file size for uploads (5MB decoded = ~6.7MB base64 encoded)
pub const MAX_FILE_SIZE: usize = 7_000_000;

/// File upload from Datastar.
/// Format: [{ name: string, contents: string, mime: string }]
/// where contents is raw base64.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct FileUpload {
    /// Original filename.
    pub name: String,
    /// Raw base64 encoded file contents.
    pub contents: String,
    /// MIME type reported by the browser.
    pub mime: String,
}

use base64::Engine;

fn allowed_image_mime(mime: &str) -> bool {
    matches!(
        mime,
        "image/png" | "image/jpeg" | "image/gif" | "image/webp"
    )
}

impl FileUpload {
    /// Decode raw base64 image data to bytes.
    ///
    /// # Errors
    ///
    /// Returns an error when the upload is too large, malformed, or not an allowed image.
    pub fn decode(&self) -> Result<(Vec<u8>, String), &'static str> {
        if self.is_too_large() {
            return Err("Image file is too large (max 5MB)");
        }

        if !allowed_image_mime(&self.mime) {
            return Err("Only image uploads are allowed");
        }

        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&self.contents)
            .map_err(|_| "Invalid image upload")?;

        if bytes.len() > MAX_IMAGE_BYTES {
            return Err("Image file is too large (max 5MB)");
        }

        Ok((bytes, self.mime.clone()))
    }

    /// Check if file exceeds size limit
    #[must_use]
    pub fn is_too_large(&self) -> bool {
        self.contents.len() > MAX_FILE_SIZE
    }

    /// Get original filename for logging/audit.
    #[must_use]
    pub fn filename(&self) -> &str {
        &self.name
    }
}

/// Request payload for creating/updating quest via Datastar JSON signals.
#[derive(Debug, Deserialize)]
pub struct QuestJsonRequest {
    /// Quest title from form.
    #[serde(rename = "questTitle")]
    pub title: String,
    /// Quest description from form.
    #[serde(rename = "questDescription")]
    pub description: Option<String>,
    /// Quest EXP value from form.
    #[serde(rename = "questExpValue")]
    pub exp_value: Option<i32>,
    /// Quest day of week from form.
    #[serde(rename = "questDayOfWeek")]
    pub day_of_week: i32,
    /// Quest image upload from form.
    #[serde(rename = "questImage")]
    pub image: Vec<FileUpload>,
}

/// Request payload for creating/updating reward via Datastar JSON signals.
#[derive(Debug, Deserialize)]
pub struct RewardJsonRequest {
    /// Reward title from form.
    #[serde(rename = "rewardTitle")]
    pub title: String,
    /// Reward description from form.
    #[serde(rename = "rewardDescription")]
    pub description: Option<String>,
    /// Reward required EXP from form.
    #[serde(rename = "rewardRequiredExp")]
    pub required_exp: i32,
    /// Reward image upload from form.
    #[serde(rename = "rewardImage")]
    pub image: Vec<FileUpload>,
}

/// Result of toggling a quest completion status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToggleResult {
    /// Quest was previously incomplete and is now completed.
    NewlyCompleted,
    /// Quest was previously completed and is now incomplete.
    NewlyUncompleted,
    /// Quest status did not change (already in requested state).
    NoChange,
}

/// Claim state of a weekly reward.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ClaimState {
    /// Reward can be claimed with current experience.
    Claimable,
    /// Reward has already been claimed.
    Claimed,
    /// Reward cannot be claimed yet (insufficient experience).
    Locked,
}

/// Display model for a weekly reward with current claim status.
#[derive(Debug, Clone, Serialize)]
pub struct WeeklyRewardDisplay {
    /// Whether the reward can be claimed today.
    pub can_claim_today: bool,
    /// Description of the reward.
    pub description: Option<String>,
    /// Unique identifier for the reward.
    pub id: i64,
    /// Experience points required to claim.
    pub required_exp: i32,
    /// Current claim state.
    pub state: ClaimState,
    /// Title of the reward.
    pub title: String,
    /// Player's current weekly experience total.
    pub weekly_exp: i32,
}

/// Aggregate statistics shown on the highscore page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HighscoreStats {
    /// Total experience earned from completed quests.
    pub total_exp: i32,
    /// Total number of quest completions.
    pub quests_completed: i32,
    /// Total number of claimed rewards.
    pub rewards_claimed: i32,
    /// Total number of weekly championships.
    pub weekly_champions: i32,
}

/// Statistics about player quest progress.
#[derive(Debug, Default, Clone, Copy, Serialize)]
pub struct QuestStats {
    /// Daily completions no longer represented by an active card.
    pub archived: i32,
    /// Experience earned today.
    pub exp_today: i32,
    /// Maximum experience available today.
    pub exp_today_max: i32,
    /// Number of quests completed today.
    pub quests_completed: i32,
    /// Total number of active quests.
    pub quests_total: i32,
    /// Experience earned this week.
    pub week_exp: i32,
    /// Weekly reward goal, not the available EXP.
    pub week_exp_max: i32,
    /// Earned, available and missed EXP combined.
    pub week_capacity: i32,
    /// Still earnable from today through Sunday, excluding earned EXP.
    pub week_available: i32,
}

/// Weekly champion - player with highest experience in a given week.
#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct WeeklyChampion {
    /// Timestamp when the champion title was earned.
    pub earned_at: DateTime<Utc>,
    /// Unique identifier for the champion record.
    pub id: i64,
    /// Start date of the week.
    pub week_start: NaiveDate,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_datastar_raw_base64_upload() {
        let upload = FileUpload {
            name: "pixel.png".to_string(),
            contents: "AQID".to_string(),
            mime: "image/png".to_string(),
        };

        assert_eq!(
            upload.decode(),
            Ok((vec![1, 2, 3], "image/png".to_string()))
        );
    }
}
