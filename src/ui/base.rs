use maud::{DOCTYPE, PreEscaped, html};

use crate::ui::fragments::confetti;

fn escape_for_html_attr(s: &str) -> String {
    s.replace('"', "&quot;")
}

fn nav_link_class(active_route: Option<&str>, route: &str) -> &'static str {
    let is_active = match active_route {
        Some(r) => r == route,
        None => route == "/",
    };
    if is_active {
        "nav-link nav-link--active"
    } else {
        "nav-link"
    }
}

/// Data required to render a page.
pub struct PageData {
    /// Page title.
    pub title: String,
    /// Main HTML content.
    pub body_content: maud::Markup,
    /// Current weekday for styling.
    pub weekday: Option<u8>,
    /// Datastar signals JSON.
    pub signals: Option<String>,
    /// Datastar computed signals JSON.
    pub computed: Option<String>,
    /// Whether to show navigation.
    pub show_nav: bool,
    /// Currently active route for nav highlighting.
    pub active_route: Option<String>,
    /// Additional scripts to include.
    pub extra_scripts: Option<String>,
}

/// Renders the base HTML page with navigation and Datastar integration.
#[must_use]
pub fn base_page(data: &PageData) -> maud::Markup {
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="UTF-8";
                meta name="viewport" content="width=device-width, initial-scale=1.0";
                title { (data.title) }
                link rel="manifest" href="/manifest.json";
                link rel="icon" href="/favicon.png" type="image/png";
                link rel="stylesheet" href="/style.css";
                link rel="stylesheet" href="/week-meter.css";
                @if data.weekday.is_some() {
                    link rel="stylesheet" href="/quests.css";
                }
                script type="module" src="/vendor/datastar.js" {}
                script type="module" src="/js/app.js" {}
                @if let Some(ref extra_scripts) = data.extra_scripts {
                    (PreEscaped(extra_scripts))
                }
            }
            body data-weekday=(data.weekday.map_or_default(|w| w.to_string()).as_str()) {
                @if data.show_nav {
                    div id="video-modal" class="video-modal" style="display: none;" {
                        div class="video-overlay" {}
                        div class="video-container" {
                            button type="button" class="video-close" { "×" }
                            video id="intro-video" controls playsinline preload="none" {
                                source src="/video/trailer.mp4" type="video/mp4";
                            }
                        }
                    }

                    header class="game-header" {
                        nav class="game-header-nav" {
                            a href="/" class=(nav_link_class(data.active_route.as_deref(), "/")) {
                                span class="nav-icon nav-icon--sword" {}
                                span { "Quests" }
                            }
                            a href="/bounty" class=(nav_link_class(data.active_route.as_deref(), "/bounty")) {
                                span class="nav-icon nav-icon--chest" {}
                                span { "Bounty" }
                            }
                            a href="/highscore" class=(nav_link_class(data.active_route.as_deref(), "/highscore")) {
                                span class="nav-icon nav-icon--trophy" {}
                                span { "Highscore" }
                            }
                            a href="/editor" class=(nav_link_class(data.active_route.as_deref(), "/editor")) {
                                span class="nav-icon nav-icon--scroll" {}
                                span { "Editor" }
                            }
                        }
                    }
                }

                div id="app" {
                    div id="main-content" class="container" {
                        @if let Some(ref signals) = data.signals {
                            div data-signals=(PreEscaped(escape_for_html_attr(signals))) {}
                        }
                        @if let Some(ref computed) = data.computed && !computed.is_empty() {
                            div data-computed=(PreEscaped(escape_for_html_attr(computed))) {}
                        }
                        div class="notifications" {}

                        div style="display: none;" {
                            div data-on-signal-patch="$error && triggerErrorNotification($error)" data-on-signal-patch-filter=(r"{include: /^error$/}") {}
                        }

                        (data.body_content)

                        div style="display: none;" {
                            div data-on-signal-patch="($rewardClaimed && setTimeout(() => $rewardClaimed = null, 2500))" data-on-signal-patch-filter=(r"{include: /^rewardClaimed$/}") {}
                        }
                    }
                }

                @if data.show_nav {
                    footer {
                        button type="button" class="nav-link nav-link--trailer" {
                            span class="nav-icon nav-icon--crystal" {}
                            span { "Replay trailer" }
                        }
                    }
                }

                (confetti::confetti())

                div class="reward-claimed-overlay" data-show="$rewardClaimed" {
                    h2 { "🎉 REWARD CLAIMED! 🎉" }
                    p { "Your treasure awaits!" }
                }
            }
        }
    }
}
