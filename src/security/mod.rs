//! Security primitives: secret redaction, write-guard, and HTTP authentication.

#[cfg(feature = "native")]
pub mod auth;
pub mod guard;
pub mod redaction;
