//! Auto-compaction: once a chat nears the token threshold, older turns are
//! folded into a running summary. The messages themselves are never deleted.
use super::service::{ChatMessage, estimate_tokens};

pub const DEFAULT_COMPACT_AT: i64 = 400_000;
/// Newest messages that always travel word for word (when they fit).
const KEEP_RECENT: usize = 6;
/// How much older conversation one summarizing call is given.
const CHUNK_CHARS: usize = 300_000;
const SUMMARY_WORDS: usize = 900;

/// The threshold to use for a model. `0` switches auto-compaction off.
pub fn threshold(requested: Option<i64>, model: &str) -> i64 {
    let wanted = requested.unwrap_or(DEFAULT_COMPACT_AT).max(0);
    if wanted == 0 {
        return 0;
    }
    // Haiku's real window is far smaller than the rest.
    if model.to_ascii_lowercase().contains("haiku") {
        wanted.min(150_000)
    } else {
        wanted.max(4_000)
    }
}

/// "Almost reached": compact at 90% so the turn itself still fits.
pub fn is_due(context_tokens: i64, threshold: i64) -> bool {
    threshold > 0 && context_tokens >= threshold / 10 * 9
}

/// Messages not yet covered by the summary.
pub fn live<'a>(history: &'a [ChatMessage], summary_upto: &str) -> &'a [ChatMessage] {
    match history.iter().position(|m| m.id == summary_upto) {
        Some(i) => &history[i + 1..],
        None => history,
    }
}

pub fn tokens_of(summary: &str, messages: &[ChatMessage]) -> i64 {
    estimate_tokens(summary) + messages.iter().map(|m| estimate_tokens(&m.content)).sum::<i64>()
}

/// Index splitting `messages` into (to summarize, to keep verbatim).
pub fn split_at(messages: &[ChatMessage], threshold: i64, keep: usize) -> usize {
    let budget = if threshold > 0 { threshold / 4 } else { i64::MAX };
    let mut kept_tokens = 0;
    let mut kept = 0;
    for m in messages.iter().rev() {
        kept_tokens += estimate_tokens(&m.content);
        if kept >= keep || kept_tokens > budget {
            break;
        }
        kept += 1;
    }
    messages.len() - kept
}

pub fn default_keep() -> usize {
    KEEP_RECENT
}

fn turn(m: &ChatMessage) -> String {
    let who = if m.role == "user" { "User" } else { "Assistant" };
    let mut body = m.content.trim().to_string();
    if !m.attachments.is_empty() {
        let paths: Vec<&str> = m.attachments.iter().map(|a| a.path.as_str()).collect();
        body.push_str(&format!("\n[Files: {}]", paths.join(", ")));
    }
    format!("{who}: {body}")
}

/// Transcript pieces no larger than `max_chars`; oversized messages are clipped.
pub fn chunks(messages: &[ChatMessage], max_chars: usize) -> Vec<String> {
    let max_chars = max_chars.clamp(1_000, CHUNK_CHARS);
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    for m in messages {
        let text: String = turn(m).chars().take(max_chars).collect();
        if !current.is_empty() && current.len() + text.len() > max_chars {
            out.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push_str("\n\n");
        }
        current.push_str(&text);
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

pub fn summary_request(previous: &str, transcript: &str) -> String {
    let previous = if previous.trim().is_empty() {
        String::new()
    } else {
        format!("Summary of what came before this excerpt:\n{}\n\n", previous.trim())
    };
    format!(
        "You are compacting a long conversation so it can continue with less context. \
         Do not use any tools and do not edit any files. Reply with the summary only, under {SUMMARY_WORDS} words.\n\
         Keep: the user's goals and preferences, decisions made, the current state of the work, \
         file paths and commands that matter, and everything still unfinished.\n\n\
         {previous}Conversation excerpt:\n{transcript}"
    )
}

/// Used when the CLI cannot summarize: short excerpts, newest favoured.
pub fn fallback_summary(previous: &str, messages: &[ChatMessage]) -> String {
    let mut lines: Vec<String> = messages
        .iter()
        .rev()
        .take(60)
        .map(|m| {
            let flat = turn(m).split_whitespace().collect::<Vec<_>>().join(" ");
            format!("- {}", flat.chars().take(220).collect::<String>())
        })
        .collect();
    lines.reverse();
    let previous: String = previous.trim().chars().take(4_000).collect();
    format!("{previous}\nEarlier turns (excerpts):\n{}", lines.join("\n")).trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(id: &str, role: &str, content: &str) -> ChatMessage {
        ChatMessage {
            id: id.into(),
            conversation_id: "c".into(),
            role: role.into(),
            content: content.into(),
            provider: String::new(),
            model: String::new(),
            input_tokens: 0,
            output_tokens: 0,
            cost_usd: 0.0,
            created_at: String::new(),
            attachments: Vec::new(),
            parts: Vec::new(),
        }
    }

    #[test]
    fn thresholds_follow_the_model_and_can_be_switched_off() {
        assert_eq!(threshold(None, "opus:high"), 400_000);
        assert_eq!(threshold(None, "haiku"), 150_000);
        assert_eq!(threshold(Some(0), "opus"), 0);
        assert!(is_due(360_000, 400_000));
        assert!(!is_due(359_000, 400_000));
        assert!(!is_due(10_000_000, 0));
    }

    #[test]
    fn keeps_recent_turns_and_summarizes_only_what_is_left() {
        let all: Vec<ChatMessage> = (0..10).map(|i| msg(&i.to_string(), "user", &"word ".repeat(100))).collect();
        assert_eq!(split_at(&all, 400_000, 6), 4);
        // Huge recent turns are not all kept.
        assert!(split_at(&all, 1_000, 6) > 4);
        assert_eq!(live(&all, "3").len(), 6);
        assert_eq!(live(&all, "deleted").len(), 10);
        let parts = chunks(&all, 1_200);
        assert!(parts.len() > 1 && parts.iter().all(|p| p.len() <= 1_200));
        assert!(fallback_summary("", &all[..2]).contains("Earlier turns"));
    }
}
