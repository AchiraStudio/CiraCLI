//! A reply as it happened: text and tool steps in order, so the chat can show
//! both after a reload.

use serde::{Deserialize, Serialize};
use serde_json::Value;

const DETAIL_LIMIT: usize = 2_000;
const TITLE_LIMIT: usize = 90;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Step {
    /// The CLI's own id, so a later "done" updates the same step.
    pub id: String,
    pub tool: String,
    /// command, read, edit, create, search, web, agent, thinking or other.
    pub kind: String,
    pub title: String,
    pub detail: String,
    pub path: String,
    pub output: String,
    pub added: u32,
    pub removed: u32,
    pub done: bool,
    pub failed: bool,
    /// Names of pictures the tool returned, matching the reply's attachments.
    pub images: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Part {
    Text { text: String },
    Step(Step),
}

#[derive(Debug, Clone, Default)]
pub struct Timeline {
    pub parts: Vec<Part>,
}

impl Timeline {
    pub fn text(&mut self, chunk: &str) {
        match self.parts.last_mut() {
            Some(Part::Text { text }) => text.push_str(chunk),
            _ => self.parts.push(Part::Text { text: chunk.to_string() }),
        }
    }

    /// Adds a step, or replaces the one with the same id.
    pub fn step(&mut self, step: Step) {
        let known = self.parts.iter_mut().rev().find_map(|p| match p {
            Part::Step(s) if s.id == step.id => Some(s),
            _ => None,
        });
        match known {
            Some(existing) => *existing = step,
            None => self.parts.push(Part::Step(step)),
        }
    }

    /// Gives every file no step has claimed to the step that produced it, so it is
    /// shown there instead of after the whole reply. The step that names the file
    /// wins, else the last one able to write files. Files the reply already embeds
    /// stay where they are. Returns the steps that changed.
    pub fn place_files(&mut self, files: &[String], reply: &str) -> Vec<Step> {
        let mut changed = Vec::new();
        for name in files {
            let claimed =
                self.parts.iter().any(|p| matches!(p, Part::Step(s) if s.images.contains(name)));
            let embedded = reply.split("](").skip(1).any(|target| {
                target.split(')').next().is_some_and(|t| t.trim_matches(['<', '>']).ends_with(name.as_str()))
            });
            if claimed || embedded {
                continue;
            }
            let mentions = |s: &Step| [&s.path, &s.title, &s.detail, &s.output].iter().any(|t| t.contains(name.as_str()));
            let writes = |p: &Part| matches!(p, Part::Step(s) if !matches!(s.kind.as_str(), "read" | "search" | "thinking"));
            let target = self
                .parts
                .iter()
                .rposition(|p| writes(p) && matches!(p, Part::Step(s) if mentions(s)))
                .or_else(|| self.parts.iter().rposition(writes));
            if let Some(index) = target
                && let Part::Step(s) = &mut self.parts[index]
            {
                s.images.push(name.clone());
                changed.retain(|c: &Step| c.id != s.id);
                changed.push(s.clone());
            }
        }
        changed
    }

    pub fn find(&self, id: &str) -> Option<&Step> {
        self.parts.iter().rev().find_map(|p| match p {
            Part::Step(s) if s.id == id => Some(s),
            _ => None,
        })
    }

    /// The parts to save with the reply. `reply` is what the CLI called its answer;
    /// an error or notice that never streamed is added so it is not lost. A reply
    /// with no steps needs no parts, since its content says it all.
    pub fn finish(mut self, reply: &str) -> Vec<Part> {
        if !self.parts.iter().any(|p| matches!(p, Part::Step(_))) {
            return Vec::new();
        }
        let said: String = self
            .parts
            .iter()
            .filter_map(|p| match p {
                Part::Text { text } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        let squeeze = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        if !reply.trim().is_empty() && !squeeze(&said).contains(&squeeze(reply)) {
            self.parts.push(Part::Text { text: reply.trim().to_string() });
        }
        self.parts.retain(|p| !matches!(p, Part::Text { text } if text.trim().is_empty()));
        // A step left open when the run ended is not still running.
        for part in &mut self.parts {
            if let Part::Step(step) = part {
                step.done = true;
            }
        }
        self.parts
    }
}

pub fn clip(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_string(),
    }
}

fn kind_of(tool: &str) -> &'static str {
    match tool.to_ascii_lowercase().as_str() {
        "bash" | "powershell" | "run_command" | "run_shell_command" | "shell" => "command",
        "read" | "view_file" | "read_file" | "view" | "notebookread" => "read",
        "edit" | "multiedit" | "edit_file" | "replace_file_content" | "multi_replace_file_content" | "replace"
        | "notebookedit" => "edit",
        "write" | "write_file" | "write_to_file" | "create_file" => "create",
        "grep" | "glob" | "grep_search" | "find_by_name" | "list_dir" | "ls" | "codebase_search" | "search_file_content" => {
            "search"
        }
        "webfetch" | "websearch" | "read_url_content" | "search_web" | "web_search" | "web_fetch" => "web",
        "task" | "agent" | "invoke_subagent" => "agent",
        _ => "other",
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// Lines added and removed, ignoring what both versions start and end with.
pub fn line_changes(old: &str, new: &str) -> (u32, u32) {
    let old: Vec<&str> = old.lines().collect();
    let new: Vec<&str> = new.lines().collect();
    let head = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let tail = old[head..]
        .iter()
        .rev()
        .zip(new[head..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    ((new.len() - head - tail) as u32, (old.len() - head - tail) as u32)
}

/// A step for a tool call, from whatever names the CLI gives its arguments.
pub fn step_for(id: &str, tool: &str, input: &Value) -> Step {
    let field = |names: &[&str]| {
        names
            .iter()
            .find_map(|n| input.get(n).and_then(Value::as_str))
            .filter(|s| !s.is_empty())
            .unwrap_or_default()
            .to_string()
    };
    let kind = kind_of(tool);
    let path = field(&["file_path", "path", "Path", "TargetFile", "AbsolutePath", "FilePath", "notebook_path"]);
    let command = field(&["command", "CommandLine"]);
    let query = field(&["pattern", "query", "Query", "Pattern", "url", "Url"]);
    let description = field(&["description", "toolSummary"]);

    let first_line = |s: &str| clip(s.lines().next().unwrap_or_default().trim(), TITLE_LIMIT);
    let title = if !description.is_empty() {
        first_line(&description)
    } else {
        match kind {
            "command" => first_line(&command),
            "read" | "edit" | "create" => file_name(&path).to_string(),
            "search" | "web" => first_line(if query.is_empty() { &path } else { &query }),
            // MCP tools arrive as `mcp__server__tool`.
            _ => tool.strip_prefix("mcp__").map_or_else(|| tool.to_string(), |t| t.replacen("__", " · ", 1)),
        }
    };
    let detail = [&command, &path, &query]
        .into_iter()
        .find(|s| !s.is_empty())
        .cloned()
        .unwrap_or_else(|| match input {
            Value::Null => String::new(),
            other => serde_json::to_string(other).ok().filter(|s| s != "{}").unwrap_or_default(),
        });

    let text_of = |name: &str| input.get(name).and_then(Value::as_str).unwrap_or_default();
    let (added, removed) = match kind {
        "create" => (text_of("content").lines().count() as u32, 0),
        "edit" => match input.get("edits").and_then(Value::as_array) {
            Some(edits) => edits.iter().fold((0, 0), |(a, r), edit| {
                let part = |n: &str| edit.get(n).and_then(Value::as_str).unwrap_or_default();
                let (added, removed) = line_changes(part("old_string"), part("new_string"));
                (a + added, r + removed)
            }),
            None => line_changes(text_of("old_string"), text_of("new_string")),
        },
        _ => (0, 0),
    };

    Step {
        id: id.to_string(),
        tool: tool.to_string(),
        kind: kind.to_string(),
        title,
        detail: clip(&detail, DETAIL_LIMIT),
        path,
        added,
        removed,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn counts_only_changed_lines() {
        assert_eq!(line_changes("a\nb\nc", "a\nB\nB2\nc"), (2, 1));
        assert_eq!(line_changes("", "a\nb"), (2, 0));
        assert_eq!(line_changes("a", "a"), (0, 0));
    }

    #[test]
    fn describes_tool_calls_from_either_cli() {
        let edit = step_for("1", "Edit", &json!({"file_path": "src/a.ts", "old_string": "x", "new_string": "y\nz"}));
        assert_eq!((edit.kind.as_str(), edit.title.as_str(), edit.added, edit.removed), ("edit", "a.ts", 2, 1));
        let run = step_for("2", "run_command", &json!({"CommandLine": "npm test"}));
        assert_eq!((run.kind.as_str(), run.title.as_str()), ("command", "npm test"));
        let mcp = step_for("3", "mcp__blender__look", &Value::Null);
        assert_eq!(mcp.title, "blender · look");
    }

    #[test]
    fn puts_files_on_the_step_that_made_them() {
        let step = |id: &str, kind: &str, detail: &str| Step {
            id: id.into(),
            kind: kind.into(),
            detail: detail.into(),
            ..Default::default()
        };
        let mut t = Timeline::default();
        t.text("Drawing.");
        t.step(step("a", "command", "python plot.py --out chart.png"));
        t.text("Then a diagram.");
        t.step(step("b", "command", "render"));
        t.step(step("c", "read", "chart.png"));
        let files = ["chart.png".to_string(), "diagram.svg".to_string(), "logo.png".to_string()];
        let changed = t.place_files(&files, "Here is ![logo](assets/logo.png).");
        let images = |t: &Timeline, id: &str| t.find(id).unwrap().images.clone();
        // Named by the first command; the read that also names it cannot write files.
        assert_eq!(images(&t, "a"), ["chart.png"]);
        // Named by nothing: the last step able to write files.
        assert_eq!(images(&t, "b"), ["diagram.svg"]);
        // The embedded logo stays in the text.
        assert!(images(&t, "c").is_empty());
        assert_eq!(changed.len(), 2);
        // Placing again moves and duplicates nothing.
        assert!(t.place_files(&files[..2], "").is_empty());
    }

    #[test]
    fn saves_steps_in_order_and_keeps_unstreamed_replies() {
        let mut t = Timeline::default();
        t.text("First.");
        t.step(Step { id: "s".into(), ..Default::default() });
        t.step(Step { id: "s".into(), done: true, ..Default::default() });
        t.text("Second.");
        assert_eq!(t.parts.len(), 3);
        assert_eq!(t.clone().finish("Second.").len(), 3);
        assert_eq!(t.finish("Run failed.").len(), 4);
        let mut plain = Timeline::default();
        plain.text("Just text.");
        assert!(plain.finish("Just text.").is_empty());
    }
}
