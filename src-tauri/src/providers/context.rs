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
            .filter(|s| {
                input.invoked_names.iter().any(|n| n.eq_ignore_ascii_case(&s.name))
                    || !skill_sync::is_native_skill(input.provider, &s.source_path, input.project_root)
            })
            .cloned()
            .collect();
        out.extend(section(
            "Skills",
            skill_sync::format_skills_prompt(&catalog, input.invoked_custom, input.skills_dir, input.invoked_names),
        ));
    }
    out
}

pub fn join(sections: &[Section]) -> String {
    sections.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join("\n\n")
}
