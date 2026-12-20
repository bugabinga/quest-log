use chrono::NaiveDate;
use maud::{Markup, html};

use crate::database::FlexibleQuest;

pub(crate) fn weekly_quests(
    quests: &[FlexibleQuest],
    selected_date: NaiveDate,
    is_today: bool,
) -> Markup {
    html! {
        section id="weekly-quests" aria-labelledby="weekly-quests-heading" hidden[quests.is_empty()] {
            h2 id="weekly-quests-heading" { "Weekly quests" }
            p class="weekly-quest-hint" { "Choose your days. Each quest counts once per day. Resets Monday." }
            (weekly_quest_rows(quests, selected_date, is_today))
        }
    }
}

pub(crate) fn weekly_quest_rows(
    quests: &[FlexibleQuest],
    selected_date: NaiveDate,
    is_today: bool,
) -> Markup {
    // Background morphs from today's toggle must not put action buttons on another date.
    let mode = if is_today { "today" } else { "readonly" };
    html! {
        div id=(format!("weekly-quest-rows-{selected_date}-{mode}")) {
            @for quest in quests {
                @let mastered = quest.weekly_count >= i64::from(quest.weekly_target);
                div class=(if mastered { "quest-item weekly-quest weekly-quest--mastered" } else { "quest-item weekly-quest" })
                    id=(format!("weekly-quest-{}", quest.id)) {
                    @let image = quest.has_image.then(|| format!("/quests/{}/image", quest.id));
                    @let description = if mastered { "" } else { quest.description.as_deref().unwrap_or_default() };
                    (super::toggle::entry(&quest.title, description, image.as_deref(), quest.exp_value, &html! {
                        span class="weekly-quest-count" {
                            span class="quest-runes" aria-hidden="true" {
                                @for n in 0..quest.weekly_target {
                                    i class=(if i64::from(n) < quest.weekly_count { "lit" } else { "" }) {}
                                }
                            }
                            (quest.weekly_count) " / " (quest.weekly_target) " this week"
                        }
                    }))
                    div class="quest-actions" {
                        @if mastered {
                            span class="quest-verdict" { "Mastered" }
                        }
                        @if is_today && (quest.completed_on_selected_date || !mastered) {
                            @let onclick = format!("@post('/quests/toggle', {{ payload: {{ quest_id: {}, quest_date: '{selected_date}', client_id: $client_id }} }})", quest.id);
                            (super::toggle::action(&onclick, quest.completed_on_selected_date, &quest.title))
                        } @else if quest.completed_on_selected_date {
                            span { "Done this day" }
                        }
                    }
                }
            }
        }
    }
}
