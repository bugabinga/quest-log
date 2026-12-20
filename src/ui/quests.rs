use crate::models::QuestStats;
use crate::ui::base::{PageData, base_page};
use crate::ui::fragments::toggle::QuestDisplay;
use maud::{PreEscaped, html};

/// Renders the main quest list page for a given date.
#[must_use]
pub fn quests_page(
    quests: &[QuestDisplay],
    error_message: &str,
    selected_date: &str,
    day_name: &str,
    is_today: bool,
    class_left: &str,
    class_right: &str,
    can_navigate_left: bool,
    can_navigate_right: bool,
    prev_date: &str,
    next_date: &str,
    selected_weekday: u8,
    current_day: u8,
    stats: &QuestStats,
    weekly_quests: &maud::Markup,
) -> maud::Markup {
    let signals = format!(
        "{{expToday: {}, expTodayMax: {}, weekExp: {}, questsCompleted: {}, questsTotal: {}, currentDay: {}, isToday: {}}}",
        stats.exp_today,
        stats.exp_today_max,
        stats.week_exp,
        stats.quests_completed,
        stats.quests_total,
        current_day,
        if is_today { "true" } else { "false" }
    );

    let computed = "({expTodayPercent: () => Math.round(Math.min(100, Math.max(0, $expToday / Math.max($expTodayMax, 1) * 100)))})".to_string();

    let nav_left_onclick = if can_navigate_left {
        Some(PreEscaped(format!(
            "@get('/navigate/{prev_date}', {{ headers: {{ 'X-Navigate-Dir': 'prev' }} }})"
        )))
    } else {
        None
    };

    let nav_right_onclick = if can_navigate_right {
        Some(PreEscaped(format!(
            "@get('/navigate/{next_date}', {{ headers: {{ 'X-Navigate-Dir': 'next' }} }})"
        )))
    } else {
        None
    };

    let today_onclick = if is_today {
        None
    } else {
        Some(PreEscaped("@get('/navigate/today')".to_string()))
    };

    let body_content = html! {
        div data-signals=(PreEscaped(&signals)) data-computed=(PreEscaped(&computed)) {}

        div id="day-change-detector" style="display: none;"
            "data-on-interval__duration.60000ms"="if (new Date().getDay() !== $currentDay) { @get('/navigate/today') }"
            data-on:questlog_simulate_day_change__window="if (new Date().getDay() !== $currentDay) { @get('/navigate/today') }"
        {}

        div class="notifications" {}

        div style="display: none;" {
            div data-on-signal-patch="$questCompleted === true && (triggerSuccessNotification('Quest completed!') || document.getElementById('exp-counter')?.classList.add('exp-pulse') || setTimeout(() => document.getElementById('exp-counter')?.classList.remove('exp-pulse'), 600))" data-on-signal-patch-filter=(r"{include: /^questCompleted$/}") {}
            div data-on-signal-patch="$questCompleted === false && triggerQuestUncompletionNotification()" data-on-signal-patch-filter=(r"{include: /^questCompleted$/}") {}
        }

        h1 class="rainbow-text" { "Quest Log" }

        div class="day-navigation" {
            button class=(class_left) id="nav-left" aria-label="Previous Day"
                data-on:click=[nav_left_onclick] {}
            div class="day-info" id="day-info" {
                h2 class="day-title" { (day_name) }
                p class="day-date" { (selected_date) }
            }
            button class=(class_right) id="nav-right" aria-label="Next Day"
                data-on:click=[nav_right_onclick] {}
        }

        @if !is_today {
            div class="today-button" id="today-btn-container" {
                button class="today-btn" data-on:click=[today_onclick] { "🏰 Return to Today" }
            }
        } @else {
            div class="today-button" id="today-btn-container" style="display: none;" {}
        }

        div class="stats-panel" id="stats-panel" {
            div class="stat-row" {
                span class="stat-label" data-text="$isToday ? 'Today’s EXP:' : 'Day EXP:'" { "Day EXP:" }
                span class="stat-value" id="exp-counter" {
                    span data-text=(PreEscaped("$expToday")) {}
                    " / "
                    span data-text=(PreEscaped("$expTodayMax")) {}
                }
            }
            div class="progress-bar" {
                div class="progress-fill" data-style:width=(PreEscaped("$expTodayPercent + '%'")) {}
            }
            div class="stat-row" {
                span class="stat-label" { "Quests Completed:" }
                span class="stat-value" {
                    span data-text=(PreEscaped("$questsCompleted")) {}
                    " / "
                    span data-text=(PreEscaped("$questsTotal")) {}
                }
            }
        }

        (super::week_meter::week_meter(stats))
        (archived(stats))

        @if !error_message.is_empty() {
            div class="error-message" { (error_message) }
        }

        (super::fragments::quest_list::quest_list(quests, is_today))
        (weekly_quests)
    };

    let page_data = PageData {
        title: day_name.to_string(),
        body_content,
        weekday: Some(selected_weekday),
        signals: Some(signals),
        computed: Some(computed),
        show_nav: true,
        active_route: Some("/".to_string()),
        extra_scripts: None,
    };

    base_page(&page_data)
}

/// Keep retired completions visible when navigating between days.
#[must_use]
pub fn archived(stats: &QuestStats) -> maud::Markup {
    html! {
        div id="archived-completions" {
            @if stats.archived > 0 {
                p {
                    "Completed before the schedule changed: " (stats.archived) ". "
                    a href="/highscore" { "See earned EXP" }
                }
            }
        }
    }
}
