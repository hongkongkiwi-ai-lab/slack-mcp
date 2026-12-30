//! Write-guard and tool-allowlist enforcement.

use crate::config::AppConfig;
use crate::error::AppError;

/// Canonical list of all supported MCP tool names.
pub const ALL_TOOLS: &[&str] = &[
    // Core 9 parity tools
    "channels_list",
    "conversations_history",
    "conversations_replies",
    "conversations_search_messages",
    "conversations_unreads",
    "conversations_add_message",
    "users_search",
    "usergroups_list",
    "usergroups_me",
    // High-value additions
    "auth_test",
    "workspace_info",
    "conversations_info",
    "pins_list",
    "files_list",
    "reactions_get",
    "reactions_add",
    "reactions_remove",
    "conversations_mark",
];

/// Returns `true` if the tool performs a write/mutation in Slack.
pub fn is_write_tool(name: &str) -> bool {
    matches!(
        name,
        "conversations_add_message" | "reactions_add" | "reactions_remove" | "conversations_mark"
    )
}

/// Ensure a tool is enabled under `--enabled-tools` / `SLACK_MCP_ENABLED_TOOLS`.
pub fn require_tool_enabled(config: &AppConfig, tool_name: &str) -> Result<(), AppError> {
    if config.is_tool_enabled(tool_name) {
        Ok(())
    } else {
        Err(AppError::ToolDisabled(format!(
            "Tool '{tool_name}' is not in the configured enabled-tools allowlist"
        )))
    }
}

/// Ensure write operations are enabled and (if configured) the target channel is allowlisted.
pub fn require_write_allowed(
    config: &AppConfig,
    tool_name: &str,
    channel_id: &str,
    channel_name: Option<&str>,
) -> Result<(), AppError> {
    if !config.allow_writes {
        return Err(AppError::WriteDenied(format!(
            "Tool '{tool_name}' is a write operation and writes are disabled. \
             Set SLACK_MCP_ADD_MESSAGE_TOOL=true or pass --allow-writes to enable."
        )));
    }

    if let Some(allowed) = &config.allowed_channels {
        let id_match = allowed
            .iter()
            .any(|entry| entry.eq_ignore_ascii_case(channel_id));
        let name_match = channel_name.is_some_and(|name| {
            let trimmed = name.trim_start_matches('#');
            allowed
                .iter()
                .any(|entry| entry.trim_start_matches('#').eq_ignore_ascii_case(trimmed))
        });

        if !id_match && !name_match {
            return Err(AppError::WriteDenied(format!(
                "Channel '{channel_id}' is not in SLACK_MCP_ALLOWED_CHANNELS"
            )));
        }
    }

    Ok(())
}
