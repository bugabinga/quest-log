//! Player-facing weekly quest integration tests.

#[cfg(test)]
mod tests {
    use axum::{
        Router,
        body::{Body, to_bytes},
        http::{Request, StatusCode},
        routing::{get, post},
    };
    use chrono::NaiveDate;
    use quest_log::{database::Database, handlers, models::ToggleResult, state::AppState, time};
    use sqlx::{
        SqlitePool,
        sqlite::{SqliteConnectOptions, SqlitePoolOptions},
    };
    use tokio::sync::broadcast;
    use tower::ServiceExt;

    async fn insert_flex(db: &Database, target: i32) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar(
            "INSERT INTO quests (title, description, day_of_week, exp_value, weekly_target)
             VALUES ('Practice guitar', 'Learn a new chord', 5, 10, ?) RETURNING id",
        )
        .bind(target)
        .fetch_one(db.pool())
        .await
    }

    fn date(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2025, 1, day).unwrap_or_else(|| panic!("Invalid test day: {day}"))
    }

    #[tokio::test]
    async fn concurrent_dates_compete_for_one_weekly_slot() -> Result<(), Box<dyn std::error::Error>>
    {
        let dir = tempfile::tempdir()?;
        let options = SqliteConnectOptions::new()
            .filename(dir.path().join("weekly.db"))
            .create_if_missing(true);
        let first = Database::with_pool(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect_with(options.clone())
                .await?,
        );
        first.migrate().await?;
        let second = Database::with_pool(
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect_with(options)
                .await?,
        );
        let quest = insert_flex(&first, 1).await?;
        let monday = date(6);
        let tuesday = date(7);
        let (a, b) = tokio::join!(
            first.toggle_quest_completion(quest, monday),
            second.toggle_quest_completion(quest, tuesday),
        );
        let (winner, other) = match (a?, b?) {
            (ToggleResult::NewlyCompleted, ToggleResult::NoChange) => (monday, tuesday),
            (ToggleResult::NoChange, ToggleResult::NewlyCompleted) => (tuesday, monday),
            results => panic!("Expected exactly one completion and one NoChange, got {results:?}"),
        };
        let persisted = sqlx::query_scalar::<_, NaiveDate>(
            "SELECT completed_date FROM quest_completions WHERE quest_id = ?",
        )
        .bind(quest)
        .fetch_all(first.pool())
        .await?;
        assert_eq!(persisted, [winner]);
        assert_eq!(
            first.toggle_quest_completion(quest, winner).await?,
            ToggleResult::NewlyUncompleted
        );
        assert_eq!(
            second.toggle_quest_completion(quest, other).await?,
            ToggleResult::NewlyCompleted
        );
        assert!(!first.is_quest_completed_today(quest, winner).await?);
        assert!(first.is_quest_completed_today(quest, other).await?);
        assert_eq!(
            first.toggle_quest_completion(quest, date(13)).await?,
            ToggleResult::NewlyCompleted
        );
        Ok(())
    }

    #[tokio::test]
    async fn unknown_quest_does_not_snapshot_an_untracked_goal() -> Result<(), sqlx::Error> {
        let db = Database::with_pool(SqlitePool::connect("sqlite::memory:").await?);
        db.migrate().await?;
        let before: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM weekly_goals")
            .fetch_one(db.pool())
            .await?;
        assert_eq!(before, 0);
        assert!(matches!(
            db.toggle_quest_completion(i64::MAX, date(8)).await,
            Err(sqlx::Error::RowNotFound)
        ));
        let after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM weekly_goals")
            .fetch_one(db.pool())
            .await?;
        assert_eq!(after, before);
        Ok(())
    }

    async fn request(
        app: &Router,
        req: Request<Body>,
    ) -> Result<String, Box<dyn std::error::Error>> {
        let res = app.clone().oneshot(req).await?;
        assert_eq!(res.status(), StatusCode::OK);
        Ok(String::from_utf8(
            to_bytes(res.into_body(), usize::MAX).await?.to_vec(),
        )?)
    }

    #[tokio::test]
    async fn weekly_quest_progress_and_controls_follow_selected_date()
    -> Result<(), Box<dyn std::error::Error>> {
        let db = Database::with_pool(SqlitePool::connect("sqlite::memory:").await?);
        db.migrate().await?;
        let quest = insert_flex(&db, 2).await?;
        db.toggle_quest_completion(quest, date(6)).await?;
        time::set_today(date(8));
        let (bcast, _rx) = broadcast::channel(8);
        let app = Router::new()
            .route("/", get(handlers::quests::quests))
            .route("/day/{date}", get(handlers::quests::quests_with_date))
            .route("/navigate/{date}", get(handlers::navigate::navigate))
            .route("/quests/toggle", post(handlers::quests::toggle_quest))
            .with_state(AppState::new(db.clone(), bcast));
        let get = |uri: &str| Request::builder().uri(uri).body(Body::empty());
        let toggle = || {
            Request::post("/quests/toggle")
                .header("content-type", "application/json")
                .body(Body::from(format!("{{\"quest_id\":{quest}}}")))
        };

        let initial = request(&app, get("/")?).await?;
        assert!(initial.contains("Weekly quests"));
        assert!(initial.contains("1 / 2 this week"));
        assert!(initial.contains("Complete</span>"));
        assert!(initial.contains("quest_date: '2025-01-08'"));

        let completed = request(&app, toggle()?).await?;
        assert!(completed.contains("datastar-patch-elements"));
        assert!(completed.contains("2 / 2 this week"));
        assert!(completed.contains(r#"class="quest-item weekly-quest weekly-quest--mastered""#));
        assert!(completed.contains("Undo today"));
        assert!(completed.contains("id=\"week-meter\""));
        assert!(!completed.contains("Learn a new chord"));

        // The stored weekday is Friday. It must not place this quest in Friday's daily list.
        let friday = request(&app, get("/day/2025-01-10")?).await?;
        assert_eq!(friday.matches("Practice guitar").count(), 1);
        assert!(!friday.contains(&format!("id=\"quest-{quest}\"")));
        assert!(friday.contains("2 / 2 this week"));
        for day in 6..=12 {
            let day_html = request(&app, get(&format!("/navigate/{}", date(day)))?).await?;
            assert!(day_html.contains("2 / 2 this week"));
            assert!(!day_html.contains("Quest Failed"));
            assert!(!day_html.contains("Complete</span>"));
            assert_eq!(day_html.contains("Undo today"), day == 8);
            assert_eq!(day_html.contains("Done this day"), day == 6);
        }

        time::set_today(date(9));
        let capped = request(&app, toggle()?).await?;
        assert!(capped.contains("2 / 2 this week"));
        assert!(!capped.contains("Undo today"));
        assert!(!capped.contains("Complete</span>"));
        assert!(!db.is_quest_completed_today(quest, date(9)).await?);

        time::set_today(date(8));
        let undone = request(&app, toggle()?).await?;
        assert!(undone.contains("1 / 2 this week"));
        assert!(undone.contains("Complete</span>"));
        assert!(!undone.contains("weekly-quest--mastered"));

        time::set_today(date(9));
        let stale = Request::post("/quests/toggle")
            .header("content-type", "application/json")
            .body(Body::from(format!(
                "{{\"quest_id\":{quest},\"quest_date\":\"2025-01-08\"}}"
            )))?;
        assert_eq!(app.oneshot(stale).await?.status(), StatusCode::BAD_REQUEST);
        assert!(!db.is_quest_completed_today(quest, date(9)).await?);
        time::reset_today();
        Ok(())
    }
}
