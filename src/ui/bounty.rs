use crate::models::{QuestStats, WeeklyRewardDisplay};
use crate::ui::base::{PageData, base_page};
use crate::ui::fragments::weekly_rewards::weekly_rewards;
use crate::ui::week_meter::week_meter;
use maud::html;

/// Renders the bounty board page showing weekly rewards and EXP progress.
#[must_use]
pub fn bounty_page(
    stats: &QuestStats,
    rewards: &[WeeklyRewardDisplay],
    all_rewards_claimed: bool,
) -> maud::Markup {
    let signals = "{weeklyRewardsOpen: true}".to_string();

    let body_content = html! {
        div data-signals=(maud::PreEscaped(&signals)) {}

        div class="notifications" {}
        h1 class="rainbow-text" { "🏴‍☠️ Bounty Board 🏴‍☠️" }

        p class="bounty-intro" { "Ye seekin' adventure, traveler? Check out these Weekly Bounties fer yer chances at glory!" }

        div class="bounty-content" {
            (week_meter(stats))
            (weekly_rewards(rewards, all_rewards_claimed))
        }

        div class="bounty-footer" {
            p { "Complete quests throughout the week to earn EXP and unlock bounties!" }
            p { "All bounties can be claimed on Sunday, the Day of Rest 🏰" }
        }
    };

    let page_data = PageData {
        title: "Bounty Board".to_string(),
        body_content,
        weekday: None,
        signals: Some(signals),
        computed: None,
        show_nav: true,
        active_route: Some("/bounty".to_string()),
        extra_scripts: None,
    };

    base_page(&page_data)
}
