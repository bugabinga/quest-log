//! Editor settings handlers

use axum::{
    extract::Form,
    extract::State,
    http::HeaderMap,
    response::IntoResponse,
    response::sse::{Event, Sse},
};
use datastar::patch_signals::PatchSignals;
use futures::Stream;

use crate::extractors::Timezone;
use crate::handlers::AppError;
use crate::models::UpdateSettingsRequest;
use crate::sse_response;
use crate::state::AppState;
use crate::time;

use super::auth::extract_and_validate_session;

/// Get current settings
///
/// # Errors
///
/// Returns an error if database query fails
pub async fn get_settings_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, AppError> {
    extract_and_validate_session(&headers, &state).await?;

    let settings = state.db.get_settings().await.map_err(|e| {
        tracing::error!(error = %e, "Failed to load settings");
        AppError::Database(e)
    })?;

    Ok(axum::Json(settings))
}

/// Update settings
///
/// # Errors
///
/// Returns an error if session validation or database operation fails
pub async fn update_settings_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(request): Form<UpdateSettingsRequest>,
) -> Result<Sse<impl Stream<Item = Result<Event, std::convert::Infallible>>>, AppError> {
    extract_and_validate_session(&headers, &state).await?;

    if request.weekly_exp_goal < 0 {
        return Err(AppError::ValidationError(
            "Weekly EXP goal must be non-negative".into(),
        ));
    }

    let tz = Timezone::from_headers(&headers);
    let settings = if tz.as_deref().is_some() {
        state
            .db
            .update_settings_on(request, time::today_with_timezone(tz.as_deref()))
            .await
    } else {
        state.db.update_settings(request).await
    }
    .map_err(|e| {
        tracing::error!(error = %e, "Failed to update settings");
        AppError::Database(e)
    })?;

    tracing::info!(
        weekly_exp_goal = settings.weekly_exp_goal,
        "Settings updated"
    );

    let signals = serde_json::json!({
        "settingsSaved": true
    });

    let events: Vec<Event> = vec![
        PatchSignals::new(signals.to_string()).into(),
        super::plan::changed(),
    ];

    Ok(sse_response!(events))
}
