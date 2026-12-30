//! In-memory TTL cache for Slack channels, users, and workspace identity.
//!
//! Uses `web_time::Instant` so the exact same implementation works on native and
//! `wasm32-unknown-unknown` targets.

use std::collections::HashMap;
use std::sync::RwLock;
use std::time::Duration;

use web_time::Instant;

use crate::slack::models::{AuthTestInfo, SlackChannel, SlackUser};

struct TimedEntry<T> {
    value: T,
    inserted_at: Instant,
}

/// Thread-safe, TTL-backed metadata cache for a single Slack workspace.
pub struct SlackCache {
    ttl: Duration,
    auth: RwLock<Option<TimedEntry<AuthTestInfo>>>,
    users: RwLock<Option<TimedEntry<Vec<SlackUser>>>>,
    channels: RwLock<Option<TimedEntry<Vec<SlackChannel>>>>,
}

impl SlackCache {
    /// Create an empty cache with the given TTL.
    pub fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            auth: RwLock::new(None),
            users: RwLock::new(None),
            channels: RwLock::new(None),
        }
    }

    fn is_fresh(inserted_at: Instant, ttl: Duration) -> bool {
        !ttl.is_zero() && inserted_at.elapsed() < ttl
    }

    /// Get cached `auth.test` result if still fresh.
    pub fn get_auth(&self) -> Option<AuthTestInfo> {
        let guard = self.auth.read().ok()?;
        let entry = guard.as_ref()?;
        Self::is_fresh(entry.inserted_at, self.ttl).then(|| entry.value.clone())
    }

    /// Store `auth.test` result in cache.
    pub fn set_auth(&self, value: AuthTestInfo) {
        if let Ok(mut guard) = self.auth.write() {
            *guard = Some(TimedEntry {
                value,
                inserted_at: Instant::now(),
            });
        }
    }

    /// Get cached users list if still fresh.
    pub fn get_users(&self) -> Option<Vec<SlackUser>> {
        let guard = self.users.read().ok()?;
        let entry = guard.as_ref()?;
        Self::is_fresh(entry.inserted_at, self.ttl).then(|| entry.value.clone())
    }

    /// Store users list in cache.
    pub fn set_users(&self, value: Vec<SlackUser>) {
        if let Ok(mut guard) = self.users.write() {
            *guard = Some(TimedEntry {
                value,
                inserted_at: Instant::now(),
            });
        }
    }

    /// Get cached channels list if still fresh.
    pub fn get_channels(&self) -> Option<Vec<SlackChannel>> {
        let guard = self.channels.read().ok()?;
        let entry = guard.as_ref()?;
        Self::is_fresh(entry.inserted_at, self.ttl).then(|| entry.value.clone())
    }

    /// Store channels list in cache.
    pub fn set_channels(&self, value: Vec<SlackChannel>) {
        if let Ok(mut guard) = self.channels.write() {
            *guard = Some(TimedEntry {
                value,
                inserted_at: Instant::now(),
            });
        }
    }

    /// Build a fast `user_id -> display_name` lookup map from cached users.
    pub fn user_name_map(&self) -> HashMap<String, String> {
        self.get_users()
            .unwrap_or_default()
            .into_iter()
            .map(|u| {
                let label = if !u.name.is_empty() {
                    let display = u.best_display_name();
                    if display.eq_ignore_ascii_case(&u.name) {
                        format!("@{}", u.name)
                    } else {
                        format!("@{} ({display})", u.name)
                    }
                } else {
                    u.best_display_name()
                };
                (u.id, label)
            })
            .collect()
    }
}
