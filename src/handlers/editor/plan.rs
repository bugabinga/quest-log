//! Editor API and request-time activation of the household schedule.
use axum::{
    Json, Router,
    extract::{Query, Request, State},
    http::{HeaderMap, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::json;

use super::auth::extract_and_validate_session;
use crate::{
    database::plan::{Board, PlanError, Save, Version},
    state::AppState,
    time,
};

pub(super) fn changed() -> axum::response::sse::Event {
    datastar::execute_script::ExecuteScript::new(
        "document.dispatchEvent(new Event('plan-changed'))",
    )
    .into()
}

// A visitor's timezone header must never move the shared plan into next week.
fn monday() -> NaiveDate {
    time::get_week_bounds(time::today_with_timezone(
        std::env::var("TZ").ok().as_deref(),
    ))
    .0
}

impl IntoResponse for PlanError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::Invalid(_) => StatusCode::BAD_REQUEST,
            Self::Stale => StatusCode::CONFLICT,
            Self::Database(_) | Self::Data(_) => {
                tracing::error!(?self, "Week plan failed");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        (status, Json(json!({"error": self.to_string()}))).into_response()
    }
}

#[derive(Deserialize)]
struct View {
    #[serde(default)]
    current: bool,
}

async fn read(
    State(state): State<AppState>,
    Query(view): Query<View>,
) -> Result<Json<Board>, PlanError> {
    state.db.board(monday(), view.current).await.map(Json)
}

async fn save(
    State(state): State<AppState>,
    Json(body): Json<Save>,
) -> Result<Json<Board>, PlanError> {
    state.db.save_plan(monday(), body).await.map(Json)
}

async fn discard(
    State(state): State<AppState>,
    Json(version): Json<Version>,
) -> Result<Json<Board>, PlanError> {
    state.db.discard_plan(monday(), &version).await.map(Json)
}

async fn authenticated(
    State(state): State<AppState>,
    headers: HeaderMap,
    request: Request,
    next: Next,
) -> Response {
    if extract_and_validate_session(&headers, &state)
        .await
        .is_err()
    {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": "Sign in again to edit the week."})),
        )
            .into_response();
    }
    let mut response = next.run(request).await;
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}

/// Activate overdue plans before dynamic requests, including the first after downtime.
pub fn attach(router: Router<AppState>, state: &AppState) -> Router<AppState> {
    let api = get(read)
        .put(save)
        .delete(discard)
        .layer(middleware::from_fn_with_state(state.clone(), authenticated));
    router
        .route("/editor/plan", api)
        .route_layer(middleware::from_fn_with_state(state.clone(), activate))
}

async fn activate(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Result<Response, PlanError> {
    if request.uri().path() != "/health"
        && let Err(error) = state.db.activate_plan(monday()).await
    {
        // Keep serving the last committed week. Allow inspection and discard,
        // but never overwrite an overdue plan that failed to activate.
        tracing::error!(?error, "Scheduled week not activated");
        if request.uri().path() == "/editor/plan" && request.method() == axum::http::Method::PUT {
            return Err(error);
        }
    }
    Ok(next.run(request).await)
}
