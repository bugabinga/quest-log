use std::collections::BTreeMap;

use chrono::{Datelike, Days, NaiveDate};
use maud::{Markup, html};

use crate::handlers::stats::WeekHistory;
use crate::models::{HighscoreStats, QuestStats};
use crate::ui::base::{PageData, base_page};
use crate::ui::week_meter::week_meter;

pub(crate) fn weekly_highscore_page(
    stats: &HighscoreStats,
    current_stats: &QuestStats,
    current_week: NaiveDate,
    weeks: &BTreeMap<NaiveDate, WeekHistory>,
) -> Markup {
    let body_content = html! {
        h1 class="rainbow-text" { "🏆 Highscore 🏆" }
        (week_meter(current_stats))
        h2 { "📜 Weekly Quest History" }
        div class="history-weeks" {
            @for (&start, week) in weeks.iter().rev() {
                (history_week(start, start == current_week, week))
            }
        }
        div class="highscore-stats" {
            (stat_card("⚔️", stats.total_exp, "Total EXP"))
            (stat_card("✅", stats.quests_completed, "Quests Completed"))
            (stat_card("🎁", stats.rewards_claimed, "Rewards Claimed"))
            (stat_card("👑", stats.weekly_champions, "Weekly Champions"))
        }
    };

    base_page(&PageData {
        title: "Highscore".to_string(),
        body_content,
        weekday: None,
        signals: None,
        computed: None,
        show_nav: true,
        active_route: Some("/highscore".to_string()),
        extra_scripts: Some(html! { link rel="stylesheet" href="/history.css"; }.into_string()),
    })
}

fn history_week(start: NaiveDate, is_current: bool, week: &WeekHistory) -> Markup {
    let end = start + Days::new(6);
    let quests = week.days.values().flatten();
    let earned: i64 = quests
        .clone()
        .filter_map(|quest| quest.exp.map(i64::from))
        .sum();
    let estimated = quests.clone().any(|quest| quest.estimated);
    let unknown = quests.clone().any(|quest| quest.exp.is_none());
    html! {
        details class="history-week" {
            summary {
                span class="history-week-label" {
                    @if is_current { strong { "This week" } }
                    span {
                        (start.format(if start.year() == end.year() { "%-d %b" } else { "%-d %b %Y" }))
                        " – " (end.format("%-d %b %Y"))
                    }
                }
                @if !is_current || estimated || unknown {
                    span class="history-score" {
                        @if !is_current {
                            strong {
                                (earned)
                                @if let Some(capacity) = week.capacity { " / " (capacity) }
                                " EXP"
                            }
                            @if week.capacity.is_none() { small { "Capacity not recorded" } }
                            @if let Some(goal) = week.goal { small { "Goal " (goal) " EXP" } }
                            @else { small { "Goal not recorded" } }
                        }
                        @if estimated { small { "Includes estimates" } }
                        @if unknown { small { "Some EXP unknown" } }
                    }
                }
                @if !is_current && !unknown && let Some(capacity) = week.capacity.filter(|&capacity| capacity > 0) {
                    progress class="history-progress" aria-label="Weekly EXP" value=(earned.clamp(0, i64::from(capacity))) max=(capacity) {}
                }
            }
            @if week.days.is_empty() {
                p class="history-empty" { "No quests completed yet." }
            } @else {
                table class="history-table" {
                    thead { tr { th scope="col" { "Day" } th scope="col" { "Quests" } } }
                    tbody {
                        @for (date, quests) in &week.days {
                            tr class="history-day" {
                                td { time datetime=(date) { (format_date(*date)) } }
                                td { (quests.len()) }
                            }
                            tr class="history-day-quests" {
                                td colspan="2" {
                                    ul class="history-quests" {
                                        @for quest in quests {
                                            li {
                                                span { (quest.title.as_deref().unwrap_or("Quest title unavailable")) }
                                                span class="history-quest-exp" {
                                                    @if let Some(exp) = quest.exp { (exp) " EXP" }
                                                    @else { "EXP unknown" }
                                                    @if quest.estimated { small { "Estimate" } }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                @if estimated {
                    p class="history-note" { "Older titles and EXP were copied from the quests when history tracking began." }
                }
            }
        }
    }
}

fn stat_card(icon: &str, value: i32, label: &str) -> Markup {
    html! {
        div class="stat-card" {
            span class="stat-icon" { (icon) }
            span class="stat-value" { (value) }
            span class="stat-label" { (label) }
        }
    }
}

fn format_date(date: NaiveDate) -> String {
    date.format("%-d %b %Y").to_string()
}
