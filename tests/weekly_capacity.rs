//! Weekly progress must not depend on which day the player is browsing.
#[cfg(test)]
mod tests {
    use chrono::{Days, NaiveDate};
    use quest_log::database::Database;
    use sqlx::sqlite::SqlitePoolOptions;

    #[tokio::test]
    async fn capacity_preserves_earned_values_and_limits_flex_to_remaining_dates() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        let db = Database::with_pool(pool);
        db.migrate().await.unwrap();
        let mon = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let sun = mon + Days::new(6);
        let empty = db.get_week_stats_on(mon, mon, mon, sun).await.unwrap();
        assert_eq!((empty.week_capacity, empty.week_available), (0, 0));
        sqlx::query(
            "INSERT INTO quests(id,title,day_of_week,exp_value,weekly_target) VALUES
          (1,'Monday',1,12,NULL),(2,'Sunday',0,17,NULL),(3,'Read',0,5,3),(4,'Wednesday',3,20,NULL)",
        )
        .execute(db.pool())
        .await
        .unwrap();
        let first = db.get_week_stats_on(sun, mon, mon, sun).await.unwrap();
        assert_eq!(
            (
                first.week_capacity,
                first.week_available,
                first.exp_today_max
            ),
            (64, 64, 17)
        );
        db.toggle_quest_completion(1, mon).await.unwrap();
        db.toggle_quest_completion(3, mon).await.unwrap();
        sqlx::query("DELETE FROM quests WHERE id = 1")
            .execute(db.pool())
            .await
            .unwrap();
        let last = db.get_week_stats_on(mon, sun, mon, sun).await.unwrap();
        assert_eq!(
            (last.week_exp, last.week_capacity, last.week_available),
            (17, 64, 22)
        );
        assert_eq!(
            (last.archived, last.quests_completed, last.quests_total),
            (1, 2, 2)
        );
        db.toggle_quest_completion(3, sun).await.unwrap();
        let done = db.get_week_stats_on(sun, sun, mon, sun).await.unwrap();
        assert_eq!(
            (done.week_exp, done.week_capacity, done.week_available),
            (22, 64, 17)
        );
        assert_eq!(
            (done.exp_today, done.exp_today_max, done.archived),
            (5, 22, 0)
        );
        db.toggle_quest_completion(3, sun).await.unwrap();
        let undone = db.get_week_stats_on(sun, sun, mon, sun).await.unwrap();
        assert_eq!((undone.week_exp, undone.week_available), (17, 22));
        assert_eq!(
            db.get_week_capacities(mon + Days::new(7)).await.unwrap(),
            vec![(mon, 64)]
        );
    }
}
