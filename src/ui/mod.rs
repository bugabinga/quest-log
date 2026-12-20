//! UI module for rendering pages.

pub mod auth;
/// Base page template and shared UI components.
pub mod base;
/// Bounty board page showing weekly rewards.
pub mod bounty;
pub mod editor;
/// Error page rendering.
pub mod error;
pub mod fragments;
/// Highscore page showing user statistics.
pub mod highscore;
/// Quest list page for daily quest management.
pub mod quests;
/// Shared weekly EXP progress.
pub mod week_meter;
