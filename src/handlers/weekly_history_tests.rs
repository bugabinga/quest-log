use std::error::Error;

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
    routing::{get, put},
};
use chrono::{DateTime, NaiveDate, Utc};
use sqlx::{migrate::Migrate, sqlite::SqlitePoolOptions};
use tokio::sync::broadcast;
use tower::ServiceExt;

use crate::{
    database::Database, handlers::editor::settings::update_settings_handler,
    models::CreateQuestRequest, state::AppState, time,
};

use super::highscore;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

async fn history(app: &Router, cookies: &str) -> TestResult<String> {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/highscore")
                .header("cookie", cookies)
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    Ok(String::from_utf8(
        to_bytes(response.into_body(), usize::MAX).await?.to_vec(),
    )?)
}

fn history_app(db: Database) -> Router {
    Router::new()
        .route("/highscore", get(highscore))
        .with_state(AppState::new(db, broadcast::channel(8).0))
}

#[tokio::test]
async fn earned_history_survives_in_place_edits_and_hard_deletes() -> TestResult {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await?;
    let db = Database::with_pool(pool.clone());
    db.migrate().await?;
    let monday: NaiveDate = "2025-01-06".parse()?;
    let sunday = "2025-01-12".parse()?;
    let original = db
        .create_quest(CreateQuestRequest {
            title: "Read <together>".into(),
            description: Some("Private details".into()),
            exp_value: Some(19),
            day_of_week: 1,
        })
        .await?;
    let reopened = db
        .create_quest(CreateQuestRequest {
            title: "Reopened quest".into(),
            description: None,
            exp_value: Some(10),
            day_of_week: 1,
        })
        .await?;
    db.toggle_quest_completion(original.id, monday).await?;
    db.toggle_quest_completion(reopened.id, monday).await?;
    db.toggle_quest_completion(reopened.id, monday).await?;

    sqlx::query(
        "UPDATE quests SET title = 'Replacement', exp_value = 80, day_of_week = 2 WHERE id = ?",
    )
    .bind(original.id)
    .execute(&pool)
    .await?;
    let daily = db.get_week_stats_on(monday, monday, monday, sunday).await?;
    assert_eq!(
        (daily.exp_today, daily.exp_today_max, daily.week_exp),
        (19, 29, 19)
    );
    assert_eq!((daily.quests_completed, daily.quests_total), (1, 2));

    let deleted = sqlx::query("DELETE FROM quests WHERE id = ?")
        .bind(original.id)
        .execute(&pool)
        .await?;
    assert_eq!(deleted.rows_affected(), 1);
    let daily = db.get_week_stats_on(monday, monday, monday, sunday).await?;
    assert_eq!((daily.exp_today, daily.week_exp), (19, 19));
    let lifetime = db.get_highscore_stats().await?;
    assert_eq!((lifetime.total_exp, lifetime.quests_completed), (19, 1));

    time::set_fake_datetime("2025-01-13T12:00:00Z".parse()?);
    let page = history(&history_app(db), "QuestLog-TZ=UTC").await;
    time::reset_today();
    let page = page?;
    assert!(page.contains("Read &lt;together&gt;"));
    let previous = page
        .split("<summary>")
        .nth(2)
        .ok_or("Missing previous week")?;
    assert!(previous.contains("19 / 29 EXP") && previous.contains("Goal 100 EXP"));
    assert!(previous.contains("value=\"19\" max=\"29\""));
    assert_eq!(page.matches("id=\"week-meter\"").count(), 1);
    assert!(
        !page.contains("Replacement")
            && !page.contains("Reopened quest")
            && !page.contains("Private details")
    );
    Ok(())
}

#[tokio::test]
async fn upgrade_estimates_existing_rows_without_guessing_goals_or_missing_snapshots() -> TestResult
{
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await?;
    let migrations = sqlx::migrate!("./migrations");
    {
        let mut connection = pool.acquire().await?;
        connection
            .ensure_migrations_table("_sqlx_migrations")
            .await?;
        for migration in migrations
            .iter()
            .take_while(|migration| migration.version < 3)
        {
            connection.apply("_sqlx_migrations", migration).await?;
        }
        sqlx::raw_sql("INSERT INTO quests (id, title, exp_value, day_of_week) VALUES (10, 'Legacy quest', 34, 1);
            INSERT INTO quest_completions (quest_id, completed_date) VALUES (10, '2025-01-06');
            PRAGMA foreign_keys = OFF;
            INSERT INTO quest_completions (quest_id, completed_date) VALUES (999, '2025-01-07');
            PRAGMA foreign_keys = ON;").execute(&mut *connection).await?;
    }

    let db = Database::with_pool(pool);
    db.migrate().await?;
    assert!(db.delete_quest(10).await?);
    let totals = db.get_highscore_stats().await?;
    assert_eq!((totals.total_exp, totals.quests_completed), (34, 2));
    time::set_fake_datetime("2025-01-13T12:00:00Z".parse()?);
    let page = history(&history_app(db), "QuestLog-TZ=UTC").await;
    time::reset_today();
    let page = page?;
    assert!(
        page.contains("Legacy quest")
            && page.contains("34 EXP")
            && page.contains("Includes estimates")
    );
    assert!(page.contains("Goal not recorded") && page.contains("Capacity not recorded"));
    assert!(!page.contains("class=\"history-progress\""));
    assert!(page.contains("Quest title unavailable") && page.contains("EXP unknown"));
    Ok(())
}

#[tokio::test]
async fn settings_change_uses_browser_monday_and_preserves_previous_goal() -> TestResult {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await?;
    let db = Database::with_pool(pool);
    db.migrate().await?;
    let state = AppState::new(db.clone(), broadcast::channel(8).0);
    state.create_session("history-test".into()).await;
    let app = Router::new()
        .route("/highscore", get(highscore))
        .route("/editor/settings", put(update_settings_handler))
        .with_state(state);

    let utc: DateTime<Utc> = "2025-01-12T16:30:00Z".parse()?;
    time::set_fake_datetime(utc);
    let prior = history(&app, "QuestLog-TZ=UTC").await;
    time::reset_today();
    let prior = prior?;
    assert!(prior.contains("6 Jan – 12 Jan 2025") && prior.contains("Goal 100 EXP"));

    let request = Request::builder()
        .uri("/editor/settings")
        .method("PUT")
        .header("cookie", "editor_session=history-test")
        .header("X-Timezone", "Asia/Tokyo")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from("weekly_exp_goal=160"))?;
    time::set_fake_datetime(utc);
    let response = app.clone().oneshot(request).await;
    let after = history(&app, "QuestLog-TZ=Asia/Tokyo").await;
    time::reset_today();
    assert_eq!(response?.status(), StatusCode::OK);
    let after = after?;
    let mut summaries = after.split("<summary>").skip(1);
    let current = summaries.next().ok_or("Missing current week")?;
    let previous = summaries.next().ok_or("Missing previous week")?;
    assert!(current.contains("This week") && current.contains("13 Jan – 19 Jan 2025"));
    assert!(
        after
            .split("<summary>")
            .next()
            .is_some_and(|meter| meter.contains("Goal 160 EXP"))
    );
    assert!(previous.contains("6 Jan – 12 Jan 2025") && previous.contains("Goal 100 EXP"));

    time::set_fake_datetime("2025-01-27T12:00:00Z".parse()?);
    let later = history(&app, "QuestLog-TZ=UTC").await;
    time::reset_today();
    let later = later?;
    assert!(later.contains("20 Jan – 26 Jan 2025"));
    assert_eq!(later.matches("Goal 160 EXP").count(), 3);
    Ok(())
}
