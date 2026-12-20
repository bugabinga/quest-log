//! Highscore/Stats handlers for the Quest Log

use std::collections::BTreeMap;

use axum::{extract::State, http::HeaderMap, response::Html, response::IntoResponse};
use chrono::{Days, NaiveDate};

use crate::extractors::Timezone;
use crate::handlers::AppError;
use crate::state::AppState;
use crate::{time, ui};

pub(crate) struct CompletedQuest {
    pub(crate) title: Option<String>,
    pub(crate) exp: Option<i32>,
    pub(crate) estimated: bool,
}

#[derive(Default)]
pub(crate) struct WeekHistory {
    pub(crate) goal: Option<i32>,
    pub(crate) days: BTreeMap<NaiveDate, Vec<CompletedQuest>>,
}

/// Get highscore statistics
///
/// # Errors
///
/// Returns an error if database queries fail
pub async fn highscore(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, AppError> {
    let db = &state.db;
    let tz = Timezone::from_headers(&headers);
    let server_tz = std::env::var("TZ").ok();
    let today = time::today_with_timezone(tz.as_deref().or(server_tz.as_deref()));
    let (current_week, week_end) = time::get_week_bounds(today);
    let goals = db
        .get_goal_history(current_week)
        .await
        .map_err(AppError::Database)?;
    let completions = db
        .get_completion_history(week_end)
        .await
        .map_err(AppError::Database)?;
    let aggregates = db.get_highscore_stats().await.map_err(AppError::Database)?;

    let mut weeks = BTreeMap::<NaiveDate, WeekHistory>::new();
    weeks.entry(current_week).or_default();
    for (date, title, exp, estimated) in completions {
        let (start, _) = time::get_week_bounds(date);
        weeks
            .entry(start)
            .or_default()
            .days
            .entry(date)
            .or_default()
            .push(CompletedQuest {
                title,
                exp,
                estimated,
            });
    }

    // Goal changes are newest first. Show empty tracked weeks too, carrying forward
    // the goal until it changes, but never invent a goal before tracking began.
    let mut week = current_week;
    for (start, goal) in goals {
        while week >= start {
            weeks.entry(week).or_default().goal = Some(goal);
            week = week - Days::new(7);
        }
    }

    let html = ui::highscore::weekly_highscore_page(&aggregates, current_week, &weeks);
    Ok(Html(html.into_string()).into_response())
}

#[cfg(test)]
#[path = "weekly_history_tests.rs"]
mod weekly_history_tests;
