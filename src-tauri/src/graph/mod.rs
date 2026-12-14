//! A knowledge graph of a project: files, the names they define, how they depend
//! on each other, the clusters they form and the hubs everything leans on.
pub mod commands;
pub mod extract;

use extract::{Extracted, Note, Symbol};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const MAX_FILES: usize = 4_000;
const MAX_FILE_BYTES: u64 = 400_000;
const SKIP_DIRS: &[&str] = &[
    "node_modules", "target", "dist", "build", "out", "vendor", "venv", ".venv", "__pycache__",
    "Binaries", "Intermediate", "Saved", "DerivedDataCache", ".git", "coverage", "gen",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileNode {
    pub path: String,
    pub language: String,
    pub lines: usize,
    pub symbols: Vec<Symbol>,
    pub notes: Vec<Note>,
    pub community: usize,
    pub degree: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Edge {
    pub from: usize,
    pub to: usize,
    /// `imports` is written in the source; `references` is resolved by name.
    pub kind: String,
    pub confidence: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Community {
    pub id: usize,
    pub name: String,
    pub size: usize,
    pub files: Vec<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GodSymbol {
    pub name: String,
    pub file: usize,
    pub referenced_by: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectGraph {
    pub files: Vec<FileNode>,
    pub edges: Vec<Edge>,
    pub communities: Vec<Community>,
    /// File indices, most connected first.
    pub hubs: Vec<usize>,
    pub god_symbols: Vec<GodSymbol>,
    /// Edge indices joining clusters that otherwise barely touch.
    pub surprises: Vec<usize>,
    pub truncated: bool,
    pub built_at: String,
}

/// Parsed files keyed by path, so a refresh only re-reads what changed.
#[derive(Default)]
pub struct Cache {
    files: HashMap<String, (u128, u64, &'static str, Extracted)>,
}

fn walk(root: &Path) -> (Vec<(String, PathBuf, &'static str, u128, u64)>, bool) {
    let mut found = Vec::new();
    let walker = ignore::WalkBuilder::new(root)
        .require_git(false)
        .filter_entry(|e| !(e.depth() > 0 && SKIP_DIRS.contains(&e.file_name().to_string_lossy().as_ref())))
        .sort_by_file_path(|a, b| a.cmp(b))
        .build();
    for entry in walker.filter_map(Result::ok) {
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let Ok(relative) = entry.path().strip_prefix(root) else { continue };
        let relative = relative.to_string_lossy().replace('\\', "/");
        let Some(language) = extract::language_of(&relative) else { continue };
        let Ok(meta) = entry.metadata() else { continue };
        if meta.len() > MAX_FILE_BYTES {
            continue;
        }
        if found.len() == MAX_FILES {
            return (found, true);
        }
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        found.push((relative, entry.into_path(), language, modified, meta.len()));
    }
    (found, false)
}

/// Whether a changed path could alter the graph.
pub fn is_relevant(root: &Path, path: &Path) -> bool {
    let Ok(relative) = path.strip_prefix(root) else { return false };
    let text = relative.to_string_lossy().replace('\\', "/");
    !text.split('/').any(|part| SKIP_DIRS.contains(&part)) && extract::language_of(&text).is_some()
}

impl Cache {
    /// Brings the cache up to date. Returns the new graph, or `None` if nothing changed.
    pub fn refresh(&mut self, root: &Path, force: bool) -> Option<ProjectGraph> {
        let (found, truncated) = walk(root);
        let mut changed = force || found.len() != self.files.len();
        let present: HashSet<&str> = found.iter().map(|f| f.0.as_str()).collect();
        self.files.retain(|path, _| {
            let keep = present.contains(path.as_str());
            changed |= !keep;
            keep
        });
        for (relative, full, language, modified, size) in &found {
            if self.files.get(relative).is_some_and(|c| c.0 == *modified && c.1 == *size) {
                continue;
            }
            changed = true;
            let Ok(bytes) = std::fs::read(full) else { continue };
            let extracted = extract::extract(language, &String::from_utf8_lossy(&bytes));
            self.files.insert(relative.clone(), (*modified, *size, language, extracted));
        }
        changed.then(|| self.analyze(truncated))
    }

    fn analyze(&self, truncated: bool) -> ProjectGraph {
        let mut paths: Vec<&String> = self.files.keys().collect();
        paths.sort();
        let index: HashMap<&str, usize> = paths.iter().enumerate().map(|(i, p)| (p.as_str(), i)).collect();

        let mut edges = Vec::new();
        let mut linked: HashSet<(usize, usize)> = HashSet::new();
        for (from, path) in paths.iter().enumerate() {
            let (_, _, language, data) = &self.files[*path];
            for import in &data.imports {
                if let Some(to) = resolve(&index, path, language, import)
                    && to != from
                    && linked.insert((from, to))
                {
                    edges.push(Edge { from, to, kind: "imports".into(), confidence: "extracted".into() });
                }
            }
        }

        // A name defined in exactly one file identifies that file wherever it appears.
        let mut owners: HashMap<&str, Option<usize>> = HashMap::new();
        for (file, path) in paths.iter().enumerate() {
            let (_, _, language, data) = &self.files[*path];
            if *language == "docs" {
                continue;
            }
            for symbol in &data.symbols {
                if symbol.name.len() >= 5 && !COMMON_NAMES.contains(&symbol.name.as_str()) {
                    owners
                        .entry(&symbol.name)
                        .and_modify(|owner| {
                            if *owner != Some(file) {
                                *owner = None;
                            }
                        })
                        .or_insert(Some(file));
                }
            }
        }
        let mut referenced: BTreeMap<(&str, usize), usize> = BTreeMap::new();
        for (from, path) in paths.iter().enumerate() {
            let (_, _, language, data) = &self.files[*path];
            for word in &data.words {
                let Some(Some(to)) = owners.get(word.as_str()) else { continue };
                if *to == from || self.files[paths[*to]].2 != *language {
                    continue;
                }
                *referenced.entry((word.as_str(), *to)).or_default() += 1;
                if linked.insert((from, *to)) {
                    edges.push(Edge { from, to: *to, kind: "references".into(), confidence: "inferred".into() });
                }
            }
        }

        let mut degree = vec![0usize; paths.len()];
        for edge in &edges {
            degree[edge.from] += 1;
            degree[edge.to] += 1;
        }
        let membership = cluster(paths.len(), &edges);
        let communities = name_communities(&paths, &membership, &degree);
        let mut community_of = vec![usize::MAX; paths.len()];
        for community in &communities {
            for &file in &community.files {
                community_of[file] = community.id;
            }
        }

        let mut hubs: Vec<usize> = (0..paths.len()).filter(|&i| degree[i] > 1).collect();
        hubs.sort_by(|&a, &b| degree[b].cmp(&degree[a]).then(a.cmp(&b)));
        hubs.truncate(12);

        let mut god_symbols: Vec<GodSymbol> = referenced
            .into_iter()
            .filter(|(_, count)| *count > 1)
            .map(|((name, file), referenced_by)| GodSymbol { name: name.to_string(), file, referenced_by })
            .collect();
        god_symbols.sort_by(|a, b| b.referenced_by.cmp(&a.referenced_by).then(a.name.cmp(&b.name)));
        god_symbols.truncate(15);

        let mut between: HashMap<(usize, usize), usize> = HashMap::new();
        for edge in &edges {
            let pair = pair_of(community_of[edge.from], community_of[edge.to]);
            *between.entry(pair).or_default() += 1;
        }
        let surprises = edges
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                let (a, b) = (community_of[e.from], community_of[e.to]);
                a != b && a != usize::MAX && b != usize::MAX && between[&pair_of(a, b)] == 1
            })
            .map(|(i, _)| i)
            .take(10)
            .collect();

        let files = paths
            .iter()
            .enumerate()
            .map(|(i, path)| {
                let (_, _, language, data) = &self.files[*path];
                FileNode {
                    path: (*path).clone(),
                    language: (*language).to_string(),
                    lines: data.lines,
                    symbols: data.symbols.clone(),
                    notes: data.notes.clone(),
                    community: community_of[i],
                    degree: degree[i],
                }
            })
            .collect();

        ProjectGraph { files, edges, communities, hubs, god_symbols, surprises, truncated, built_at: String::new() }
    }
}

const COMMON_NAMES: &[&str] = &[
    "default", "value", "error", "result", "index", "state", "props", "update", "create", "delete",
    "render", "handle", "parse", "build", "start", "close", "clear", "reset", "check", "write",
];

fn pair_of(a: usize, b: usize) -> (usize, usize) {
    if a < b { (a, b) } else { (b, a) }
}

/// `dir` joined with a relative specifier, `.` and `..` resolved.
fn join(dir: &str, relative: &str) -> String {
    let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
    for part in relative.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

fn first_existing(index: &HashMap<&str, usize>, candidates: &[String]) -> Option<usize> {
    candidates.iter().find_map(|c| index.get(c.as_str()).copied())
}

/// The project file an import specifier points at, if it is one of ours.
fn resolve(index: &HashMap<&str, usize>, from: &str, language: &str, import: &str) -> Option<usize> {
    let dir = from.rsplit_once('/').map_or("", |(d, _)| d);
    match language {
        "script" => {
            let base = if import.starts_with('.') {
                join(dir, import)
            } else if let Some(rest) = import.strip_prefix("@/") {
                join("src", rest)
            } else {
                return None;
            };
            let mut candidates = vec![base.clone()];
            for ext in ["ts", "tsx", "js", "jsx", "mjs", "d.ts"] {
                candidates.push(format!("{base}.{ext}"));
                candidates.push(format!("{base}/index.{ext}"));
            }
            first_existing(index, &candidates)
        }
        "rust" => {
            let stem = from.rsplit('/').next()?.trim_end_matches(".rs");
            // Where this file's child modules live.
            let own = if matches!(stem, "mod" | "lib" | "main") { dir.to_string() } else { join(dir, stem) };
            if !import.contains("::") {
                return first_existing(index, &[join(&own, &format!("{import}.rs")), join(&own, &format!("{import}/mod.rs"))]);
            }
            let mut parts: Vec<&str> = import.split("::").collect();
            let head = parts.remove(0);
            let base = match head {
                "crate" => from.find("src/").map_or("src".into(), |i| from[..i + 3].to_string()),
                "super" => own.rsplit_once('/').map_or(String::new(), |(d, _)| d.to_string()),
                _ => own.clone(),
            };
            // The longest prefix that is a module wins; the rest names items inside it.
            (1..=parts.len()).rev().find_map(|n| {
                let module = join(&base, &parts[..n].join("/"));
                first_existing(index, &[format!("{module}.rs"), format!("{module}/mod.rs")])
            })
        }
        "python" => {
            let dots = import.chars().take_while(|c| *c == '.').count();
            let tail = import[dots..].replace('.', "/");
            let mut base = if dots > 0 { dir.to_string() } else { String::new() };
            for _ in 1..dots {
                base = join(&base, "..");
            }
            let module = join(&base, &tail);
            let sibling = join(dir, &tail);
            first_existing(index, &[
                format!("{module}.py"),
                format!("{module}/__init__.py"),
                format!("{sibling}.py"),
                join("src", &format!("{module}.py")),
            ])
        }
        "c" | "docs" | "ruby" | "php" | "gdscript" | "lua" => {
            let target = if language == "lua" { import.replace('.', "/") } else { import.to_string() };
            let direct = [
                join(dir, &target),
                join("", &target),
                format!("{}.{}", join(dir, &target), if language == "lua" { "lua" } else { "rb" }),
                format!("{}.lua", join("", &target)),
            ];
            first_existing(index, &direct).or_else(|| {
                // Include paths vary by build system: match on the path's tail.
                let suffix = format!("/{}", target.trim_start_matches("./"));
                (language == "c").then(|| index.iter().filter(|(p, _)| p.ends_with(&suffix)).map(|(_, i)| *i).min())?
            })
        }
        "jvm" => {
            let tail = format!("/{}.", import.replace('.', "/"));
            index
                .iter()
                .filter(|(p, _)| format!("/{p}").contains(&tail))
                .map(|(_, i)| *i)
                .min()
        }
        _ => None,
    }
}

/// One level of Louvain: each file repeatedly joins the neighbouring cluster
/// that most improves modularity. Deterministic.
fn cluster(count: usize, edges: &[Edge]) -> Vec<usize> {
    let mut neighbours: Vec<Vec<(usize, f64)>> = vec![Vec::new(); count];
    for e in edges {
        let weight = if e.kind == "imports" { 2.0 } else { 1.0 };
        neighbours[e.from].push((e.to, weight));
        neighbours[e.to].push((e.from, weight));
    }
    let strength: Vec<f64> = neighbours.iter().map(|n| n.iter().map(|(_, w)| w).sum()).collect();
    let total: f64 = strength.iter().sum::<f64>().max(1.0);
    let mut label: Vec<usize> = (0..count).collect();
    let mut weight_of = strength.clone();
    for _ in 0..12 {
        let mut moved = false;
        for node in 0..count {
            let current = label[node];
            weight_of[current] -= strength[node];
            let mut links: BTreeMap<usize, f64> = BTreeMap::new();
            for &(other, w) in &neighbours[node] {
                *links.entry(label[other]).or_default() += w;
            }
            let gain = |c: usize, link: f64| link - strength[node] * weight_of[c] / total;
            let mut best = (current, gain(current, links.get(&current).copied().unwrap_or(0.0)));
            for (&candidate, &link) in &links {
                let score = gain(candidate, link);
                if score > best.1 + 1e-9 {
                    best = (candidate, score);
                }
            }
            weight_of[best.0] += strength[node];
            moved |= best.0 != current;
            label[node] = best.0;
        }
        if !moved {
            break;
        }
    }
    label
}

fn name_communities(paths: &[&String], membership: &[usize], degree: &[usize]) -> Vec<Community> {
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (file, &label) in membership.iter().enumerate() {
        groups.entry(label).or_default().push(file);
    }
    let mut groups: Vec<Vec<usize>> = groups.into_values().filter(|g| g.len() > 1).collect();
    groups.sort_by(|a, b| b.len().cmp(&a.len()).then(a[0].cmp(&b[0])));
    groups
        .into_iter()
        .enumerate()
        .map(|(id, mut files)| {
            files.sort_by(|&a, &b| degree[b].cmp(&degree[a]).then(a.cmp(&b)));
            let mut folders: BTreeMap<&str, usize> = BTreeMap::new();
            for &f in &files {
                *folders.entry(paths[f].rsplit_once('/').map_or("", |(d, _)| d)).or_default() += 1;
            }
            let folder = folders.into_iter().max_by_key(|(_, n)| *n).map_or("", |(d, _)| d);
            let lead = paths[files[0]].rsplit('/').next().unwrap_or_default();
            let lead = lead.split('.').next().unwrap_or(lead);
            let name = if folder.is_empty() { lead.to_string() } else { format!("{folder} · {lead}") };
            Community { id, name, size: files.len(), files }
        })
        .collect()
}

/// The full report written next to the graph for agents to read.
pub fn report(graph: &ProjectGraph, project: &str) -> String {
    let path = |i: usize| graph.files[i].path.as_str();
    let inferred = graph.edges.iter().filter(|e| e.confidence == "inferred").count();
    let mut out = format!(
        "# Code graph: {project}\n\n{} files, {} links ({} from import statements, {inferred} inferred from names).\n",
        graph.files.len(),
        graph.edges.len(),
        graph.edges.len() - inferred,
    );
    if graph.truncated {
        out.push_str(&format!("Only the first {MAX_FILES} source files are included.\n"));
    }
    out.push_str("\n## Hubs (most connected files)\n");
    for &i in &graph.hubs {
        out.push_str(&format!("- {} ({} links)\n", path(i), graph.files[i].degree));
    }
    out.push_str("\n## Most used names\n");
    for s in &graph.god_symbols {
        out.push_str(&format!("- `{}` in {} (used by {} files)\n", s.name, path(s.file), s.referenced_by));
    }
    out.push_str("\n## Subsystems\n");
    for c in graph.communities.iter().take(20) {
        out.push_str(&format!("\n### {} ({} files)\n", c.name, c.size));
        for &i in c.files.iter().take(12) {
            let names: Vec<&str> = graph.files[i].symbols.iter().take(6).map(|s| s.name.as_str()).collect();
            out.push_str(&format!("- {}: {}\n", path(i), names.join(", ")));
        }
    }
    if !graph.surprises.is_empty() {
        out.push_str("\n## Surprising connections (the only link between two subsystems)\n");
        for &e in &graph.surprises {
            let edge = &graph.edges[e];
            out.push_str(&format!("- {} → {} ({})\n", path(edge.from), path(edge.to), edge.confidence));
        }
    }
    let notes: Vec<String> = graph
        .files
        .iter()
        .flat_map(|f| f.notes.iter().map(move |n| format!("- {}:{} {}: {}", f.path, n.line, n.tag, n.text)))
        .take(60)
        .collect();
    if !notes.is_empty() {
        out.push_str("\n## Notes left in the code\n");
        out.push_str(&notes.join("\n"));
        out.push('\n');
    }
    out
}

/// The short map sent along with a run, so an agent can go straight to the right files.
pub fn brief(graph: &ProjectGraph, report_path: &str) -> String {
    if graph.files.is_empty() {
        return String::new();
    }
    let mut out = format!(
        "Code map (auto-generated, {} source files). Full report: {report_path}\n",
        graph.files.len()
    );
    let hubs: Vec<&str> = graph.hubs.iter().take(8).map(|&i| graph.files[i].path.as_str()).collect();
    if !hubs.is_empty() {
        out.push_str(&format!("Hub files: {}\n", hubs.join(", ")));
    }
    for c in graph.communities.iter().take(8) {
        let files: Vec<&str> = c.files.iter().take(4).map(|&i| graph.files[i].path.as_str()).collect();
        out.push_str(&format!("- {} ({} files): {}\n", c.name, c.size, files.join(", ")));
    }
    out.chars().take(1_800).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_files_clusters_them_and_notices_changes() {
        let root = std::env::temp_dir().join(format!("ciracli-graph-{}", uuid::Uuid::new_v4()));
        for dir in ["src/ui", "src-tauri/src/app", "node_modules/x"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        let write = |p: &str, s: &str| std::fs::write(root.join(p), s).unwrap();
        write("src/store.ts", "export function useStore() {}\n");
        write("src/App.tsx", "import { useStore } from \"./store\";\nexport default function App() {}\n");
        write("src/ui/Panel.tsx", "import { useStore } from \"../store\";\n");
        write("src-tauri/src/lib.rs", "mod app;\nfn main_entry() {}\n");
        write("src-tauri/src/app/mod.rs", "pub mod errors;\n");
        write("src-tauri/src/app/errors.rs", "pub struct AppError;\n");
        write("src-tauri/src/app/use_it.rs", "use crate::app::errors::AppError;\n");
        write("node_modules/x/index.js", "export const ignored = 1;\n");

        let mut cache = Cache::default();
        let graph = cache.refresh(&root, false).unwrap();
        assert_eq!(graph.files.len(), 7);
        let at = |p: &str| graph.files.iter().position(|f| f.path == p).unwrap();
        let has = |a: &str, b: &str| graph.edges.iter().any(|e| e.from == at(a) && e.to == at(b));
        assert!(has("src/App.tsx", "src/store.ts"));
        assert!(has("src/ui/Panel.tsx", "src/store.ts"));
        assert!(has("src-tauri/src/lib.rs", "src-tauri/src/app/mod.rs"));
        assert!(has("src-tauri/src/app/mod.rs", "src-tauri/src/app/errors.rs"));
        assert!(has("src-tauri/src/app/use_it.rs", "src-tauri/src/app/errors.rs"));
        assert_eq!(graph.files[graph.hubs[0]].degree, 2);
        assert!(graph.communities.len() >= 2);
        assert!(report(&graph, "demo").contains("## Subsystems"));
        assert!(brief(&graph, "r.md").contains("Hub files"));

        assert!(cache.refresh(&root, false).is_none());
        write("src/new.ts", "import \"./store\";\n");
        assert_eq!(cache.refresh(&root, false).unwrap().files.len(), 8);
        std::fs::remove_file(root.join("src/new.ts")).unwrap();
        assert_eq!(cache.refresh(&root, false).unwrap().files.len(), 7);
        assert!(!is_relevant(&root, &root.join("node_modules/x/index.js")));
        let _ = std::fs::remove_dir_all(&root);
    }
}
