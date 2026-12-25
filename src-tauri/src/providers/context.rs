//! What travels with a request, as named sections, so the same list is both sent
//! and shown to the user.

use crate::conversations::tasks;
use crate::projects::service::{self as projects, ProjectKnowledge};
use crate::settings::ProjectContext;
use crate::skills::service::Skill;
use crate::skills::sync::{self as skill_sync, DiscoveredSkill};
use serde::Serialize;
use std::path::{Component, Path};

const PINNED_PER_FILE: usize = 20_000;
const PINNED_TOTAL: usize = 60_000;
const INSTRUCTION_FILES: &[&str] = &["AGENTS.md", "CLAUDE.md", "GEMINI.md", ".cursorrules"];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    pub name: String,
    pub text: String,
    pub tokens: i64,
}

pub struct Inputs<'a> {
    pub provider: &'a str,
    pub role: &'a str,
    pub instructions: &'a str,
    pub knowledge: &'a [ProjectKnowledge],
    pub controls: &'a ProjectContext,
    pub project_root: Option<&'a str>,
    pub code_map: Option<String>,
    pub skills: &'a [Skill],
    pub invoked_custom: &'a [DiscoveredSkill],
    pub invoked_names: &'a [String],
    pub skills_dir: Option<&'a Path>,
}

fn section(name: &str, text: String) -> Option<Section> {
    let text = text.trim().to_string();
    (!text.is_empty()).then(|| Section {
        name: name.to_string(),
        tokens: crate::conversations::service::estimate_tokens(&text),
        text,
    })
}

/// The text of a file inside the project, or nothing if the path points elsewhere.
fn read_inside(root: &Path, rel: &str) -> Option<String> {
    let rel_path = Path::new(rel);
    if rel_path.components().any(|c| !matches!(c, Component::Normal(_) | Component::CurDir)) {
        return None;
    }
    let full = std::fs::canonicalize(root.join(rel_path)).ok()?;
    if !full.starts_with(std::fs::canonicalize(root).ok()?) {
        return None;
    }
    let small = std::fs::metadata(&full).ok()?.len() < 2_000_000;
    small.then(|| std::fs::read_to_string(full).ok()).flatten()
}

fn clip(text: String, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}\n[file cut off here]", &text[..end]),
        None => text,
    }
}

fn pinned_files(root: &Path, controls: &ProjectContext) -> String {
    let mut out = String::new();
    for rel in &controls.pinned {
        if controls.is_excluded(rel) || out.len() >= PINNED_TOTAL {
            continue;
        }
        if let Some(text) = read_inside(root, rel) {
            out.push_str(&format!("=== {rel} ===\n{}\n\n", clip(text, PINNED_PER_FILE)));
        }
    }
    if out.is_empty() { out } else { format!("Files pinned by the user:\n\n{out}") }
}

pub fn sections(input: &Inputs) -> Vec<Section> {
    let layers = &input.controls.layers;
    let root = input.project_root.map(Path::new);
    let mut out = Vec::new();

    out.extend(section("Task role", tasks::role_instructions(input.role).to_string()));
    if layers.instructions {
        out.extend(section("Project instructions", input.instructions.to_string()));
    }
    // An API model cannot open files, so the instruction files travel with the request.
    if layers.instructions
        && input.provider.starts_with("api:")
        && let Some(root) = root
    {
        for name in INSTRUCTION_FILES {
            if let Some(text) = read_inside(root, name) {
                out.extend(section(name, format!("{name}:\n{}", clip(text, PINNED_PER_FILE))));
            }
        }
    }
    if layers.knowledge {
        out.extend(section("Project notes", projects::format_knowledge_prompt(input.knowledge)));
    }
    if let Some(root) = root {
        out.extend(section("Pinned files", pinned_files(root, input.controls)));
    }
    if !input.controls.excluded.is_empty() {
        out.extend(section(
            "Excluded paths",
            format!("Do not read, search or modify these paths:\n{}", input.controls.excluded.join("\n")),
        ));
    }
    if layers.code_map
        && let Some(map) = &input.code_map
    {
        out.extend(section("Code map", map.clone()));
    }
    if layers.skills {
        // The CLI already lists its own skills; repeating them only costs context.
        let catalog: Vec<Skill> = input
            .skills
            .iter()
            .filter(|s| !skill_sync::is_native_skill(input.provider, &s.source_path, input.project_root))
            .cloned()
            .collect();
        out.extend(section(
            "Invoked skills",
            skill_sync::format_invoked_skills(
                input.skills,
                input.invoked_custom,
                input.invoked_names,
                input.skills_dir,
            ),
        ));
        // Claude Code is given these as a plugin and lists them itself. A general
        // chat sends only what was typed; `/name` still brings a skill in.
        if input.provider != "claude_code" && input.project_root.is_some() {
            let dir = if input.provider.starts_with("api:") { None } else { input.skills_dir };
            out.extend(section("Skills", skill_sync::format_skills_prompt(&catalog, dir)));
        }
    }
    out
}

/// Sections that are not worth sending again: the map moves with every edit, and
/// an invoked skill belongs to the one message that asked for it.
const ONE_OFF: &[&str] = &["Code map", "Invoked skills"];

/// One line per lasting section, to tell later which of them changed.
pub fn signature(sections: &[Section]) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    sections
        .iter()
        .filter(|s| !ONE_OFF.contains(&s.name.as_str()))
        .map(|s| {
            let mut h = DefaultHasher::new();
            s.text.hash(&mut h);
            format!("{}\t{:x}\n", s.name, h.finish())
        })
        .collect()
}

/// What a session that already saw `before` still needs: changed sections,
/// invoked skills, and a note about anything taken away. Usually nothing.
pub fn update(sections: &[Section], before: &str) -> String {
    let now = signature(sections);
    let known: Vec<&str> = before.lines().collect();
    let changed = sections.iter().filter(|s| {
        s.name == "Invoked skills"
            || now.lines().any(|line| line.split('\t').next() == Some(&s.name) && !known.contains(&line))
    });
    let mut out: Vec<String> = changed.map(|s| s.text.clone()).collect();
    for name in known.iter().filter_map(|line| line.split('\t').next()) {
        if !sections.iter().any(|s| s.name == name) {
            out.push(format!("{name} no longer applies."));
        }
    }
    out.join("\n\n")
}

pub fn join(sections: &[Section]) -> String {
    sections.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_general_chat_sends_only_what_was_typed() {
        let controls = ProjectContext::default();
        let skill = Skill {
            id: "1".into(),
            name: "a".into(),
            description: "d".into(),
            instructions: "body".into(),
            tags: vec![],
            category: "general".into(),
            version: "1.0.0".into(),
            scope: "global".into(),
            project_id: None,
            source_cli: "custom".into(),
            source_path: String::new(),
            enabled: true,
            targets: vec![],
            supporting_files: vec![],
            created_at: String::new(),
            updated_at: String::new(),
        };
        for provider in ["claude_code", "agy", "codex"] {
            let sent = sections(&Inputs {
                provider,
                role: "",
                instructions: "",
                knowledge: &[],
                controls: &controls,
                project_root: None,
                code_map: None,
                skills: std::slice::from_ref(&skill),
                invoked_custom: &[],
                invoked_names: &[],
                skills_dir: None,
            });
            assert!(sent.is_empty(), "{provider} added {}", join(&sent));
        }
    }

    #[test]
    fn a_resumed_session_is_sent_only_what_changed() {
        let part = |name: &str, text: &str| section(name, text.into()).unwrap();
        let before = signature(&[part("Project instructions", "tabs"), part("Project notes", "n1")]);
        let same = [part("Project instructions", "tabs"), part("Project notes", "n1"), part("Code map", "moved")];
        assert_eq!(update(&same, &before), "");
        let changed = [part("Project instructions", "spaces")];
        assert_eq!(update(&changed, &before), "spaces\n\nProject notes no longer applies.");
    }
}
