//! Auto-compaction: once a chat nears the token threshold, older turns are
//! folded into a running summary. The messages themselves are never deleted.
use super::service::{ChatMessage, estimate_tokens};
use crate::providers::timeline::{Part, Step, clip};

pub const DEFAULT_COMPACT_AT: i64 = 400_000;
/// Newest messages that always travel word for word (when they fit).
const KEEP_RECENT: usize = 6;
/// How much older conversation one summarizing call is given.
const CHUNK_CHARS: usize = 300_000;
const SUMMARY_WORDS: usize = 1_200;
/// The user's own words carried past a compaction, per message.
const ORIGINAL_CHARS: usize = 8_000;
const INSTRUCTION_CHARS: usize = 2_000;
const RECENT_INSTRUCTIONS: usize = 3;
const ACTION_LINES: usize = 40;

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

/// What a reply did with its tools. Its text alone rarely names every file it
/// changed or the command that failed, so this travels with it.
pub fn actions(m: &ChatMessage) -> String {
    let steps: Vec<&Step> = m
        .parts
        .iter()
        .filter_map(|p| match p {
            Part::Step(s) if !matches!(s.kind.as_str(), "read" | "search" | "thinking") => Some(s),
            _ => None,
        })
        .collect();
    let last_command = steps.iter().rposition(|s| s.kind == "command");
    let mut lines: Vec<String> = Vec::new();
    for (i, step) in steps.iter().enumerate() {
        let failed = if step.failed { " (FAILED)" } else { "" };
        let line = match step.kind.as_str() {
            "edit" | "create" => {
                let verb = if step.kind == "create" { "created" } else { "edited" };
                let file = if step.path.is_empty() { &step.title } else { &step.path };
                format!("- {verb} {file}{failed}")
            }
            "command" => {
                let command = step.detail.lines().next().filter(|l| !l.is_empty()).unwrap_or(&step.title);
                let mut line = format!("- ran `{}`{failed}", clip(command, 200));
                // Errors, and how the last command ended, are what the next turn needs.
                let output = step.output.trim();
                if !output.is_empty() && (step.failed || Some(i) == last_command) {
                    let skip = output.chars().count().saturating_sub(400);
                    let tail: String = output.chars().skip(skip).collect();
                    line.push_str(&format!("\n  output: {tail}"));
                }
                line
            }
            _ => format!("- {}{failed}", clip(&step.title, 200)),
        };
        // A file edited ten times is one fact.
        lines.retain(|l| *l != line);
        lines.push(line);
    }
    if lines.is_empty() {
        return String::new();
    }
    let dropped = lines.len().saturating_sub(ACTION_LINES);
    let mut kept = lines.split_off(dropped);
    if dropped > 0 {
        kept.insert(0, format!("- ({dropped} earlier actions not listed)"));
    }
    format!("\n[Actions taken:\n{}]", kept.join("\n"))
}

/// Keeps the start and the end of a long message.
fn quote(text: &str, max: usize) -> String {
    let text = text.trim();
    let count = text.chars().count();
    if count <= max {
        return text.to_string();
    }
    let head: String = text.chars().take(max * 3 / 4).collect();
    let tail: String = text.chars().skip(count - max / 4).collect();
    format!("{head}\n[...]\n{tail}")
}

/// The stored summary as it is handed to a model. The user's own words are taken
/// from the saved messages, so no summarizing model can lose or reword them.
pub fn carried(summary: &str, history: &[ChatMessage], summary_upto: &str) -> String {
    if summary.trim().is_empty() {
        return String::new();
    }
    let folded = &history[..history.len() - live(history, summary_upto).len()];
    let mut asked = folded.iter().filter(|m| m.role == "user" && !m.content.trim().is_empty());
    let mut parts = vec![
        "This chat was compacted: earlier messages are summarized here. Before redoing anything, \
         check the files and git status. Do not repeat finished steps, and finish what is still open."
            .to_string(),
    ];
    if let Some(first) = asked.next() {
        parts.push(format!("The first request, word for word:\n{}", quote(&first.content, ORIGINAL_CHARS)));
    }
    let mut recent: Vec<String> = asked
        .rev()
        .take(RECENT_INSTRUCTIONS)
        .map(|m| format!("- {}", quote(&m.content, INSTRUCTION_CHARS)))
        .collect();
    if !recent.is_empty() {
        recent.reverse();
        parts.push(format!(
            "The latest instructions before this summary, word for word, oldest first:\n{}",
            recent.join("\n")
        ));
    }
    parts.push(format!("Task state:\n{}", summary.trim()));
    parts.join("\n\n")
}

fn turn(m: &ChatMessage) -> String {
    let who = if m.role == "user" { "User" } else { "Assistant" };
    let mut body = m.content.trim().to_string();
    if !m.attachments.is_empty() {
        let paths: Vec<&str> = m.attachments.iter().map(|a| a.path.as_str()).collect();
        body.push_str(&format!("\n[Files: {}]", paths.join(", ")));
    }
    format!("{who}: {body}{}", actions(m))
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
         Do not use any tools and do not edit any files. Reply with the summary only, under {SUMMARY_WORDS} words. \
         Report only what the conversation below contains. Your own session (its working folder, tools, servers and \
         instructions) is not part of it and must not appear. Write it \
         as short bullet points under these headings, writing \"none\" where there is nothing:\n\
         ## Objective (what the user asked for overall, its scope and acceptance criteria)\n\
         ## Latest instructions\n\
         ## Done\n\
         ## In progress\n\
         ## Remaining (every unfinished item, including earlier ones never finished)\n\
         ## Decisions, preferences and constraints\n\
         ## Files (created or modified, with paths)\n\
         ## Commands and results (build, test and error output that still matters)\n\
         ## Next step (the one concrete action to take next)\n\
         Keep everything under Remaining from an earlier summary unless the excerpt shows it was finished.\n\n\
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
            cached_tokens: 0,
            usage_estimated: false,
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
    fn carries_the_users_own_words_and_what_the_tools_did() {
        let mut work = msg("2", "assistant", "Started.");
        let step = |kind: &str, path: &str, detail: &str, output: &str, failed: bool| {
            Part::Step(Step {
                kind: kind.into(),
                path: path.into(),
                detail: detail.into(),
                output: output.into(),
                failed,
                ..Default::default()
            })
        };
        work.parts = vec![
            step("create", "src/a.rs", "", "", false),
            step("edit", "src/a.rs", "", "", false),
            step("edit", "src/a.rs", "", "", false),
            step("read", "src/secret.rs", "", "", false),
            step("command", "", "cargo test", "error: test b failed", true),
        ];
        let history = vec![
            msg("1", "user", "Build A, then B, then C."),
            work,
            msg("3", "user", "Use tabs."),
            msg("4", "assistant", "OK."),
            msg("5", "user", "continue"),
        ];
        let said = turn(&history[1]);
        assert!(said.contains("- created src/a.rs\n- edited src/a.rs\n"), "{said}");
        assert_eq!(said.matches("edited src/a.rs").count(), 1);
        assert!(said.contains("ran `cargo test` (FAILED)") && said.contains("test b failed"));
        assert!(!said.contains("secret.rs"));

        let carried_text = carried("## Remaining\n- B\n- C", &history, "4");
        assert!(carried_text.contains("The first request, word for word:\nBuild A, then B, then C."));
        assert!(carried_text.contains("oldest first:\n- Use tabs."));
        assert!(carried_text.ends_with("## Remaining\n- B\n- C"));
        // What still travels verbatim is not quoted a second time.
        assert!(!carried_text.contains("continue"));
        assert_eq!(carried("", &history, "4"), "");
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
