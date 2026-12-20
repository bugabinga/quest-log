use maud::{Markup, html};

use crate::models::QuestStats;

/// Renders the current week's EXP capacity, availability, and goal.
#[must_use]
pub fn week_meter(stats: &QuestStats) -> Markup {
    let earned = stats.week_exp;
    let capacity = stats.week_capacity;
    let available = stats.week_available;
    let achievable = i64::from(earned) + i64::from(available);
    let missed = (i64::from(capacity) - achievable).max(0);
    let goal = stats.week_exp_max;
    let reached_goal = goal > 0 && earned >= goal;
    let perfect = capacity > 0 && earned == capacity;

    html! {
        section id="week-meter" class=(if reached_goal || perfect { "week-meter week-meter--gold" } else { "week-meter" })
            aria-labelledby="week-meter-title" {
            header class="week-meter-heading" {
                div {
                    div id="week-meter-title" class="week-meter-title" { "Weekly EXP" }
                    div class="week-meter-score" {
                        strong { (earned) }
                        " / " (capacity) " EXP"
                    }
                }
                div class="week-meter-goal" {
                    @if goal > 0 {
                        span class="week-meter-goal-value" {
                            span class="week-meter-pennant" aria-hidden="true" {}
                            "Goal " (goal) " EXP"
                        }
                    }
                    @if perfect {
                        strong class="week-meter-honor" { "Perfect week" }
                    } @else if reached_goal {
                        strong class="week-meter-honor" { "Goal reached" }
                    }
                }
            }
            div class="week-meter-rail" aria-hidden="true" {
                div class="week-meter-track" style=(format!("grid-template-columns: {}fr {}fr {missed}fr", earned.min(capacity), available.min((capacity - earned).max(0)))) {
                    span class="week-meter-earned" {}
                    span class="week-meter-available" {}
                    span class="week-meter-missed" {}
                }
                @if goal > 0 && goal <= capacity {
                    @let position = f64::from(goal) * 100.0 / f64::from(capacity);
                    span class=(if position > 50.0 { "week-meter-marker week-meter-marker--reverse" } else { "week-meter-marker" })
                        style=(format!("--goal-position: {position:.4}%")) {}
                }
            }
            dl class="week-meter-breakdown" {
                @for (label, amount, class) in [("Earned", i64::from(earned), "week-meter-earned"), ("Still earnable", i64::from(available), "week-meter-available"), ("Missed", missed, "week-meter-missed")] {
                    div {
                        dt { span class=(class) aria-hidden="true" {} (label) }
                        dd { (amount) " EXP" }
                    }
                }
            }
            @if achievable < i64::from(goal) {
                p class="week-meter-limit" { "Goal out of reach · Max achievable: " strong { (achievable) " EXP" } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(earned: i32, available: i32, capacity: i32, goal: i32) -> String {
        week_meter(&QuestStats {
            week_exp: earned,
            week_available: available,
            week_capacity: capacity,
            week_exp_max: goal,
            ..QuestStats::default()
        })
        .into_string()
    }

    #[test]
    fn out_of_reach_goal_can_still_be_inside_the_capacity() {
        let markup = render(40, 20, 100, 80);
        assert!(markup.contains("grid-template-columns: 40fr 20fr 40fr"));
        assert!(markup.contains("--goal-position: 80.0000%"));
        assert!(markup.contains("Max achievable: <strong>60 EXP"));
        assert!(!markup.contains("Goal reached"));
    }

    #[test]
    fn goal_and_perfect_week_are_distinct() {
        let goal = render(80, 20, 100, 60);
        assert!(goal.contains("Goal reached"));
        assert!(goal.contains(r#"class="week-meter week-meter--gold""#));
        assert!(goal.contains(r#"class="week-meter-marker week-meter-marker--reverse""#));
        assert!(!goal.contains("Perfect week"));

        let perfect = render(100, 0, 100, 120);
        assert!(perfect.contains("Perfect week"));
        assert!(perfect.contains("Max achievable: <strong>100 EXP"));
        assert!(!perfect.contains("--goal-position"));
    }

    #[test]
    fn zero_capacity_is_not_a_perfect_week() {
        let markup = render(0, 0, 0, 100);
        assert!(markup.contains("<strong>0</strong> / 0 EXP"));
        assert!(markup.contains("Max achievable: <strong>0 EXP"));
        assert!(!markup.contains("Perfect week"));
        assert!(!markup.contains("--goal-position"));
    }
}
