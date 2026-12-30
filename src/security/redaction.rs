//! Strict secret/token redaction for logs and error messages.

/// Redact Slack tokens (`xoxp-`, `xoxb-`, `xoxa-`, `xoxr-`, `xoxc-`, `xoxd-`, `xapp-`)
/// and HTTP `Bearer <token>` values from arbitrary text.
pub fn redact(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let rest = &input[i..];

        // Redact `Bearer <token>` (case-insensitive)
        if rest.len() >= 7 && rest[..7].eq_ignore_ascii_case("bearer ") {
            out.push_str(&rest[..7]);
            i += 7;
            // Consume token characters until whitespace or quote/delimiter
            let start = i;
            while i < bytes.len() && is_token_char(bytes[i]) {
                i += 1;
            }
            if i > start {
                out.push_str("[REDACTED]");
            }
            continue;
        }

        // Redact Slack token prefixes: xox[pbarcd]-..., xapp-...
        if let Some(prefix_len) = slack_token_prefix_len(rest) {
            out.push_str(&rest[..prefix_len]);
            out.push_str("[REDACTED]");
            i += prefix_len;
            while i < bytes.len() && is_token_char(bytes[i]) {
                i += 1;
            }
            continue;
        }

        // Advance one UTF-8 char
        let ch = rest.chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn slack_token_prefix_len(s: &str) -> Option<usize> {
    const PREFIXES: &[&str] = &[
        "xoxp-", "xoxb-", "xoxa-", "xoxr-", "xoxc-", "xoxd-", "xoxe-", "xapp-",
    ];
    for p in PREFIXES {
        if s.len() > p.len() && s[..p.len()].eq_ignore_ascii_case(p) {
            return Some(p.len());
        }
    }
    None
}

fn is_token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'+' | b'/' | b'=')
}

#[cfg(test)]
mod tests {
    use super::redact;

    #[test]
    fn redacts_slack_tokens_and_bearer_headers() {
        let input = "Authorization: Bearer xoxp-123456-7890-abcdef failed with xoxb-999-secret and xoxc-foo_bar";
        let redacted = redact(input);
        assert!(!redacted.contains("123456"));
        assert!(!redacted.contains("999-secret"));
        assert!(!redacted.contains("foo_bar"));
        assert!(redacted.contains("Bearer [REDACTED]"));
        assert!(redacted.contains("xoxb-[REDACTED]"));
        assert!(redacted.contains("xoxc-[REDACTED]"));
    }

    #[test]
    fn leaves_normal_text_untouched() {
        let input = "Channel #general (C01234567) has 12 messages";
        assert_eq!(redact(input), input);
    }
}
