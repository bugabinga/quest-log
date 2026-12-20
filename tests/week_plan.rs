//! End-to-end schedule writes through the authenticated editor API.
#[cfg(test)]
mod tests {
    use axum::{
        Router,
        body::{Body, to_bytes},
        http::Request,
        routing::get,
    };
    use quest_log::{database::Database, handlers::editor::plan, state::AppState};
    use serde_json::{Value, json};
    use sqlx::SqlitePool;
    use tokio::sync::broadcast;
    use tower::ServiceExt;

    async fn setup() -> (Router, Database) {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        let db = Database::with_pool(pool);
        db.migrate().await.unwrap();
        sqlx::query("INSERT INTO quests(title, day_of_week, exp_value, description, image_data, image_content_type) VALUES ('Read',1,5,'A page',X'ABCD','image/png')")
            .execute(db.pool()).await.unwrap();
        let state = AppState::new(db.clone(), broadcast::channel(8).0);
        state.create_session("parent".to_owned()).await;
        let routes = Router::new().route("/", get(async || "OK")).route(
            "/editor/quests/{id}",
            axum::routing::delete(quest_log::handlers::editor::quests::delete_quest_handler),
        );
        (plan::attach(routes, &state).with_state(state), db)
    }

    async fn call(app: &Router, method: &str, path: &str, data: &Value, expected: u16) -> Value {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "application/json")
            .header("cookie", "editor_session=parent")
            .body(Body::from(data.to_string()))
            .unwrap();
        let res = app.clone().oneshot(request).await.unwrap();
        let status = res.status();
        let body = to_bytes(res.into_body(), 1_000_000).await.unwrap();
        assert_eq!(status, expected, "{}", String::from_utf8_lossy(&body));
        serde_json::from_slice(&body).unwrap()
    }

    #[tokio::test]
    async fn scheduled_plan_is_private_until_due_and_applies_once_after_downtime() {
        let (app, db) = setup().await;
        let url = "/editor/plan";
        for method in ["GET", "PUT", "DELETE"] {
            let req = Request::builder()
                .method(method)
                .uri(url)
                .body(Body::empty())
                .unwrap();
            assert_eq!(app.clone().oneshot(req).await.unwrap().status(), 401);
        }
        let mut plan = call(&app, "GET", url, &Value::Null, 200).await;
        assert_eq!(plan["budget"], 5);
        let original = plan["quests"][0]["id"].as_i64().unwrap();
        let monday = plan["monday"].as_str().unwrap().parse().unwrap();
        db.toggle_quest_completion(original, monday).await.unwrap();
        plan["quests"] = json!([
            {"id":null,"sourceId":original,"title":"Copy","day":2,"exp":11,"weight":3,"pinned":true},
            {"id":null,"sourceId":null,"title":"New","day":2,"exp":6,"weight":1,"pinned":false}
        ]);
        plan["budget"] = json!(17);
        let queued = call(&app, "PUT", url, &plan, 200).await;
        assert_eq!(queued["pending"], true);
        let conflict = call(
            &app,
            "DELETE",
            &format!("/editor/quests/{original}"),
            &Value::Null,
            409,
        )
        .await;
        assert!(conflict["error"].as_str().unwrap().contains("scheduled"));
        assert_eq!(queued["quests"], plan["quests"]);
        let live = call(&app, "GET", "/editor/plan?current=true", &Value::Null, 200).await;
        assert_eq!(live["quests"][0]["title"], "Read");
        call(&app, "DELETE", url, &plan, 409).await;
        sqlx::query("UPDATE week_plan SET starts = '2000-01-03'")
            .execute(db.pool())
            .await
            .unwrap();
        for _ in 0..2 {
            let req = Request::builder().uri("/").body(Body::empty()).unwrap();
            assert_eq!(app.clone().oneshot(req).await.unwrap().status(), 200);
        }
        let active = db.get_quests_for_day(2).await.unwrap();
        assert_eq!(active.len(), 2);
        assert_eq!(active[0].title, "Copy");
        assert_eq!(active[0].description.as_deref(), Some("A page"));
        assert_eq!(active[0].image_data.as_deref(), Some(&[0xAB, 0xCD][..]));
        assert_eq!(active[1].title, "New");
        assert!(db.get_quest_by_id(original).await.unwrap().is_none());
        assert_eq!(db.calculate_weekly_exp(monday, monday).await.unwrap(), 5);
        let activated = call(&app, "GET", url, &Value::Null, 200).await;
        assert_eq!(activated["pending"], false);
        assert_eq!(activated["quests"][0]["pinned"], true);
        assert_eq!(activated["quests"][0]["weight"], 3);
        assert_eq!(activated["budget"], 17);
        call(&app, "PUT", url, &queued, 409).await;
    }

    #[tokio::test]
    async fn unreadable_due_plan_leaves_live_board_accessible_and_can_be_discarded() {
        let (app, db) = setup().await;
        sqlx::query("UPDATE week_plan SET pending = 'bad', starts = '2000-01-03'")
            .execute(db.pool())
            .await
            .unwrap();
        let req = Request::builder().uri("/").body(Body::empty()).unwrap();
        assert_eq!(app.clone().oneshot(req).await.unwrap().status(), 200);
        let live = call(&app, "GET", "/editor/plan?current=true", &Value::Null, 200).await;
        assert_eq!(live["quests"][0]["title"], "Read");
        assert_eq!(live["pending"], true);
        let active = call(&app, "DELETE", "/editor/plan", &live, 200).await;
        assert_eq!(active["pending"], false);
    }

    #[tokio::test]
    async fn validation_conflicts_and_discard_preserve_the_live_board() {
        let (app, db) = setup().await;
        let url = "/editor/plan";
        let mut plan = call(&app, "GET", url, &Value::Null, 200).await;
        let mut invalid = plan.clone();
        invalid["immediate"] = json!(true);
        invalid["quests"][0]["weight"] = json!(0);
        call(&app, "PUT", url, &invalid, 400).await;
        invalid["quests"] = json!([plan["quests"][0], plan["quests"][0]]);
        call(&app, "PUT", url, &invalid, 400).await;
        invalid["monday"] = json!("2001-01-01");
        call(&app, "PUT", url, &invalid, 409).await;
        assert_eq!(call(&app, "GET", url, &Value::Null, 200).await, plan);
        plan["quests"][0]["day"] = json!(3);
        let pending = call(&app, "PUT", url, &plan, 200).await;
        let mut original = call(&app, "DELETE", url, &pending, 200).await;
        assert_eq!(original["quests"][0]["day"], 1);
        original["immediate"] = json!(true);
        original["quests"][0]["day"] = json!(0);
        let moved = call(&app, "PUT", url, &original, 200).await;
        assert_eq!(moved["quests"], original["quests"]);
        assert_eq!(moved["pending"], false);
        sqlx::query("UPDATE quests SET title = 'Details edit'")
            .execute(db.pool())
            .await
            .unwrap();
        call(&app, "PUT", url, &moved, 409).await;
    }
}
