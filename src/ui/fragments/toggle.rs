use maud::{Markup, PreEscaped, html};

use crate::models::Quest;
use chrono::NaiveDate;

/// Display representation of a quest for rendering.
#[derive(Debug, Clone)]
pub struct QuestDisplay {
    /// Quest database ID.
    pub id: i64,
    /// Quest title.
    pub title: String,
    /// Quest description.
    pub description: String,
    /// Experience points value.
    pub exp_value: i32,
    /// URL serving the quest image, if any.
    pub image_url: Option<String>,
    /// Whether quest was completed today.
    pub completed_today: bool,
    /// Whether the quest date is in the past.
    pub is_past: bool,
    /// Whether the quest date is in the future.
    pub is_future: bool,
}

impl QuestDisplay {
    /// Creates a display representation from a quest model.
    #[must_use]
    pub fn from_quest(
        quest: Quest,
        completed_today: bool,
        selected_date: NaiveDate,
        today: NaiveDate,
    ) -> Self {
        Self {
            id: quest.id,
            title: quest.title,
            description: quest.description.unwrap_or_default(),
            exp_value: quest.exp_value,
            image_url: quest
                .image_data
                .as_ref()
                .map(|_| format!("/quests/{}/image", quest.id)),
            completed_today,
            is_past: selected_date < today,
            is_future: selected_date > today,
        }
    }
}

/// Renders the toggle button/display for a quest.
#[must_use]
pub fn toggle(quest: &QuestDisplay) -> Markup {
    let onclick = format!(
        "@post('/quests/toggle', {{ payload: {{ quest_id: {}, client_id: $client_id }} }})",
        quest.id
    );

    let item_class = if quest.completed_today {
        "quest-item completed"
    } else if quest.is_past {
        "quest-item past"
    } else if quest.is_future {
        "quest-item future"
    } else {
        "quest-item"
    };

    html! {
        div class=(item_class)
            id=(format!("quest-{}", quest.id))
            data-quest-id=(quest.id)
            style=(format!("view-transition-name: quest-{};", quest.id))
            data-view-transition="quest-morph" {
            (entry(&quest.title, &quest.description, quest.image_url.as_deref(), quest.exp_value, &html! {}))
            div class="quest-actions" {
                @if quest.is_past || quest.is_future {
                    span class="quest-verdict" {
                        @if quest.completed_today { "Cleared" }
                        @else if quest.is_past { "Missed" }
                        @else { "Locked" }
                    }
                } @else {
                    (action(&onclick, quest.completed_today, &quest.title))
                }
            }
        }
    }
}

pub(super) fn entry(
    title: &str,
    description: &str,
    image: Option<&str>,
    exp: i32,
    progress: &Markup,
) -> Markup {
    html! {
        div class="quest-art" aria-hidden="true" {
            @if let Some(url) = image {
                img class="quest-image" src=(url) alt="" loading="lazy";
            } @else {
                span class="quest-emblem" {}
            }
        }
        h3 { (title) }
        @if !description.is_empty() {
            p class="quest-story" { (description) }
        }
        div class="quest-loot" {
            span class="exp-value" { (exp) " EXP" }
            (progress)
        }
    }
}

pub(super) fn action(onclick: &str, done: bool, title: &str) -> Markup {
    html! {
        button class=(if done { "toggle-btn completed" } else { "toggle-btn" })
               type="button" aria-label=(format!("{}: {title}", if done { "Undo today" } else { "Complete" }))
               data-on:click__prevent=[Some(PreEscaped(onclick))] {
            span class="quest-sigil" aria-hidden="true" {}
            @if done {
                span { "Cleared!" small { "Undo today" } }
            } @else {
                span { "Complete" }
            }
        }
    }
}
