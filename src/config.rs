//! Centralized configuration module for environment variables.
//!
//! This module provides type-safe access to all application configuration
//! via environment variables. All config values have sensible defaults.
//!
//! ## Usage
//!
//! ```rust
//! use crate::config::{data_dir_path, port};
//!
//! let dir = data_dir_path()?;
//! let port = port()?;
//! ```
//!
//! ## Required vs Optional
//!
//! - **Required in production**: [`ENV_EDITOR_PASSWORD_HASH`] (editor password)
//! - **Required (absolute path)**: [`ENV_DATA_DIR`] (database directory)
//! - **Optional with defaults**: [`ENV_PORT`], [`ENV_EDITOR_SESSION_DURATION_HOURS`]
//! - **Opt-in database guard**: [`ENV_REQUIRE_EXISTING_DB`]
//! - **Debug/Test only**: [`ENV_TODAY`], [`ENV_ENABLE_TEST_ENDPOINTS`]

use std::net::IpAddr;
use thiserror::Error;

const QUEST_LOG_DATA_DIR: &str = "QUEST_LOG_DATA_DIR";
const QUEST_LOG_PORT: &str = "PORT";
const QUEST_LOG_BIND_ADDR: &str = "QUEST_LOG_BIND_ADDR";
const QUEST_LOG_EDITOR_PASSWORD_HASH: &str = "QUEST_LOG_EDITOR_PASSWORD_HASH";
const QUEST_LOG_EDITOR_SESSION_DURATION_HOURS: &str = "QUEST_LOG_EDITOR_SESSION_DURATION_HOURS";
const QUEST_LOG_TODAY: &str = "QUEST_LOG_TODAY";

#[cfg(feature = "test-utils")]
const ENABLE_TEST_ENDPOINTS: &str = "ENABLE_TEST_ENDPOINTS";

const DEFAULT_PORT: &str = "3000";
const DEFAULT_BIND_ADDR: &str = "127.0.0.1";
const DEFAULT_DATA_DIR: &str = ".";
const DEFAULT_SESSION_DURATION_HOURS: u64 = 24;

/// Environment variable name for the database directory.
/// Must be an absolute path.
#[allow(dead_code, reason = "Public API for documentation")]
pub const ENV_DATA_DIR: &str = QUEST_LOG_DATA_DIR;

/// Set to `1` to require an existing `quests.db` in the data directory.
pub const ENV_REQUIRE_EXISTING_DB: &str = "QUEST_LOG_REQUIRE_EXISTING_DB";

/// Environment variable name for the server port.
#[allow(dead_code, reason = "Public API for documentation")]
pub const ENV_PORT: &str = QUEST_LOG_PORT;

/// Environment variable name for the server bind address.
#[allow(dead_code, reason = "Public API for documentation")]
pub const ENV_BIND_ADDR: &str = QUEST_LOG_BIND_ADDR;

/// Environment variable name for the editor password hash.
/// Required in production; debug builds use a default "dev" password.
#[allow(dead_code, reason = "Public API for documentation")]
pub const ENV_EDITOR_PASSWORD_HASH: &str = QUEST_LOG_EDITOR_PASSWORD_HASH;

/// Environment variable name for session duration in hours.
#[allow(dead_code, reason = "Public API for documentation")]
pub const ENV_EDITOR_SESSION_DURATION_HOURS: &str = QUEST_LOG_EDITOR_SESSION_DURATION_HOURS;

/// Environment variable name for date override (debug builds only).
#[allow(dead_code, reason = "Public API for documentation")]
pub const ENV_TODAY: &str = QUEST_LOG_TODAY;

/// Environment variable name to enable test endpoints.
/// Only available with `test-utils` feature flag.
#[cfg(feature = "test-utils")]
#[allow(dead_code, reason = "Public API for documentation")]
pub const ENV_ENABLE_TEST_ENDPOINTS: &str = ENABLE_TEST_ENDPOINTS;

/// Default port if not specified.
#[allow(dead_code, reason = "Public API for documentation")]
pub const DEFAULT_PORT_VALUE: &str = DEFAULT_PORT;

/// Default bind address if not specified.
#[allow(dead_code, reason = "Public API for documentation")]
pub const DEFAULT_BIND_ADDR_VALUE: &str = DEFAULT_BIND_ADDR;

/// Default session duration in hours.
#[allow(dead_code, reason = "Public API for documentation")]
pub const DEFAULT_SESSION_DURATION: u64 = DEFAULT_SESSION_DURATION_HOURS;

/// Default data directory (current working directory).
#[allow(dead_code, reason = "Public API for documentation")]
pub const DEFAULT_DATA_DIR_VALUE: &str = DEFAULT_DATA_DIR;

/// Configuration errors.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// The path must be absolute.
    #[error("{0} must be an absolute path, got: {1}")]
    NotAbsolute(String, String),
    /// Invalid port value.
    #[error("invalid port: {0}")]
    InvalidPort(String),
    /// Invalid bind address value.
    #[error("invalid bind address: {0}")]
    InvalidBindAddr(String),
    /// Missing required editor password hash.
    #[error("{0} must be set")]
    MissingEditorPasswordHash(String),
    /// Failed to get current directory.
    #[error("failed to get current directory: {0}")]
    CurrentDirectory(std::io::Error),
}

/// Resolve the absolute data directory without creating it.
///
/// # Errors
///
/// Returns an error if the configured path is relative or the current directory cannot be read.
pub fn data_dir_path() -> Result<std::path::PathBuf, ConfigError> {
    let path = match std::env::var_os(ENV_DATA_DIR) {
        Some(val) => val.into(),
        None => std::env::current_dir().map_err(ConfigError::CurrentDirectory)?,
    };

    if !path.is_absolute() {
        return Err(ConfigError::NotAbsolute(
            ENV_DATA_DIR.to_string(),
            path.display().to_string(),
        ));
    }
    Ok(path)
}

/// Whether startup must open an existing database rather than create one.
#[must_use]
pub fn require_existing_db() -> bool {
    std::env::var_os(ENV_REQUIRE_EXISTING_DB).is_some_and(|value| value == "1")
}

/// Get the server port as a u16.
///
/// # Errors
///
/// Returns [`ConfigError::InvalidPort`] if the port cannot be parsed as a number.
pub fn port() -> Result<u16, ConfigError> {
    let port_str = std::env::var(QUEST_LOG_PORT).unwrap_or_else(|_| DEFAULT_PORT.to_string());

    port_str
        .parse()
        .map_err(|_| ConfigError::InvalidPort(port_str))
}

/// Get the server bind address.
///
/// # Errors
///
/// Returns [`ConfigError::InvalidBindAddr`] if the bind address cannot be parsed as an IP address.
pub fn bind_addr() -> Result<IpAddr, ConfigError> {
    let bind_addr =
        std::env::var(QUEST_LOG_BIND_ADDR).unwrap_or_else(|_| DEFAULT_BIND_ADDR.to_string());

    bind_addr
        .parse()
        .map_err(|_| ConfigError::InvalidBindAddr(bind_addr))
}

/// Get the editor password hash from environment.
///
/// Returns `None` if not set.
#[must_use]
pub fn editor_password_hash() -> Option<String> {
    std::env::var(QUEST_LOG_EDITOR_PASSWORD_HASH).ok()
}

/// Get the required editor password hash.
///
/// # Errors
///
/// Returns [`ConfigError::MissingEditorPasswordHash`] if `QUEST_LOG_EDITOR_PASSWORD_HASH` is not set.
pub fn required_editor_password_hash() -> Result<String, ConfigError> {
    editor_password_hash().ok_or_else(|| {
        ConfigError::MissingEditorPasswordHash(QUEST_LOG_EDITOR_PASSWORD_HASH.to_string())
    })
}

/// Get the session duration in hours.
///
/// Returns the value from `QUEST_LOG_EDITOR_SESSION_DURATION_HOURS`,
/// or [`DEFAULT_SESSION_DURATION_HOURS`] (24) if not set.
#[must_use]
pub fn editor_session_duration_hours() -> u64 {
    std::env::var(QUEST_LOG_EDITOR_SESSION_DURATION_HOURS)
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_SESSION_DURATION_HOURS)
}

/// Get the date override for testing (debug builds only).
///
/// Returns `None` if not set or in release builds.
///
/// Valid formats:
/// - `YYYY-MM-DD` (e.g., `2024-01-15`)
/// - Weekday number 0-6 (0=Sunday, e.g., `1` = Monday)
/// - Weekday name (e.g., `Monday`, `mon`)
#[cfg(debug_assertions)]
#[must_use]
pub fn today_override() -> Option<String> {
    std::env::var(QUEST_LOG_TODAY).ok()
}

/// Check if test endpoints should be enabled.
///
/// Only available with `test-utils` feature flag.
/// Returns `true` if `ENABLE_TEST_ENDPOINTS=1`.
#[cfg(feature = "test-utils")]
#[must_use]
pub fn test_endpoints_enabled() -> bool {
    std::env::var(ENABLE_TEST_ENDPOINTS).unwrap_or_default() == "1"
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn with_env_lock(test: impl FnOnce()) {
        let _guard = ENV_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        test();
    }

    #[test]
    fn test_default_port() {
        with_env_lock(|| {
            // SAFETY: serialized test-only env mutation.
            unsafe { std::env::remove_var(QUEST_LOG_PORT) };
            assert_eq!(port().unwrap(), 3000);
        });
    }

    #[test]
    fn test_custom_port() {
        with_env_lock(|| {
            // SAFETY: serialized test-only env mutation.
            unsafe { std::env::set_var(QUEST_LOG_PORT, "8080") };
            assert_eq!(port().unwrap(), 8080);
            // SAFETY: serialized test-only env mutation.
            unsafe { std::env::remove_var(QUEST_LOG_PORT) };
        });
    }

    #[test]
    fn test_invalid_port() {
        with_env_lock(|| {
            // SAFETY: serialized test-only env mutation.
            unsafe { std::env::set_var(QUEST_LOG_PORT, "not-a-port") };
            assert!(port().is_err());
            // SAFETY: serialized test-only env mutation.
            unsafe { std::env::remove_var(QUEST_LOG_PORT) };
        });
    }

    #[test]
    fn test_default_bind_addr() {
        with_env_lock(|| {
            // SAFETY: serialized test-only env mutation.
            unsafe { std::env::remove_var(QUEST_LOG_BIND_ADDR) };
            assert_eq!(bind_addr().unwrap(), "127.0.0.1".parse::<IpAddr>().unwrap());
        });
    }

    #[test]
    fn test_custom_bind_addr() {
        with_env_lock(|| {
            // SAFETY: serialized test-only env mutation.
            unsafe { std::env::set_var(QUEST_LOG_BIND_ADDR, "0.0.0.0") };
            assert_eq!(bind_addr().unwrap(), "0.0.0.0".parse::<IpAddr>().unwrap());
            // SAFETY: serialized test-only env mutation.
            unsafe { std::env::remove_var(QUEST_LOG_BIND_ADDR) };
        });
    }

    #[test]
    fn test_invalid_bind_addr() {
        with_env_lock(|| {
            // SAFETY: serialized test-only env mutation.
            unsafe { std::env::set_var(QUEST_LOG_BIND_ADDR, "not-an-ip") };
            assert!(bind_addr().is_err());
            // SAFETY: serialized test-only env mutation.
            unsafe { std::env::remove_var(QUEST_LOG_BIND_ADDR) };
        });
    }

    #[test]
    fn test_default_session_duration() {
        with_env_lock(|| {
            // SAFETY: serialized test-only env mutation.
            unsafe { std::env::remove_var(QUEST_LOG_EDITOR_SESSION_DURATION_HOURS) };
            assert_eq!(editor_session_duration_hours(), 24);
        });
    }

    #[test]
    fn test_custom_session_duration() {
        with_env_lock(|| {
            // SAFETY: serialized test-only env mutation.
            unsafe { std::env::set_var(QUEST_LOG_EDITOR_SESSION_DURATION_HOURS, "48") };
            assert_eq!(editor_session_duration_hours(), 48);
            // SAFETY: serialized test-only env mutation.
            unsafe { std::env::remove_var(QUEST_LOG_EDITOR_SESSION_DURATION_HOURS) };
        });
    }

    #[test]
    fn test_editor_password_hash() {
        with_env_lock(|| {
            // SAFETY: serialized test-only env mutation.
            unsafe { std::env::remove_var(QUEST_LOG_EDITOR_PASSWORD_HASH) };
            assert!(editor_password_hash().is_none());

            // SAFETY: serialized test-only env mutation.
            unsafe { std::env::set_var(QUEST_LOG_EDITOR_PASSWORD_HASH, "test-hash") };
            assert_eq!(editor_password_hash(), Some("test-hash".to_string()));
            // SAFETY: serialized test-only env mutation.
            unsafe { std::env::remove_var(QUEST_LOG_EDITOR_PASSWORD_HASH) };
        });
    }

    #[test]
    fn test_required_editor_password_hash() {
        with_env_lock(|| {
            // SAFETY: serialized test-only env mutation.
            unsafe { std::env::remove_var(QUEST_LOG_EDITOR_PASSWORD_HASH) };
            assert!(required_editor_password_hash().is_err());

            // SAFETY: serialized test-only env mutation.
            unsafe { std::env::set_var(QUEST_LOG_EDITOR_PASSWORD_HASH, "test-hash") };
            assert_eq!(required_editor_password_hash().unwrap(), "test-hash");
            // SAFETY: serialized test-only env mutation.
            unsafe { std::env::remove_var(QUEST_LOG_EDITOR_PASSWORD_HASH) };
        });
    }
}
