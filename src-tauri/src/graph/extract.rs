//! Reads one source file into the names it defines, the modules it imports and
//! the notes its authors left. Pattern based: fast, local, no model calls.
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Symbol {
    pub name: String,
    pub kind: String,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub tag: String,
    pub text: String,
    pub line: usize,
}

#[derive(Debug, Clone, Default)]
pub struct Extracted {
    pub symbols: Vec<Symbol>,
    pub imports: Vec<String>,
    pub notes: Vec<Note>,
    /// Identifiers the file mentions, for inferred references.
    pub words: BTreeSet<String>,
    pub lines: usize,
}

const MAX_SYMBOLS: usize = 200;
const MAX_NOTES: usize = 20;
const MAX_WORDS: usize = 6_000;

pub fn language_of(path: &str) -> Option<&'static str> {
    let ext = path.rsplit('.').next()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "rs" => "rust",
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" => "script",
        "py" => "python",
        "go" => "go",
        "java" | "kt" => "jvm",
        "cs" => "csharp",
        "c" | "h" | "cpp" | "hpp" | "cc" | "cxx" | "inl" => "c",
        "lua" => "lua",
        "gd" => "gdscript",
        "swift" => "swift",
        "rb" => "ruby",
        "php" => "php",
        "md" | "mdx" => "docs",
        "sql" => "sql",
        _ => return None,
    })
}

struct Rules {
    /// `(kind, pattern)` with the name in the first group.
    symbols: Vec<(&'static str, Regex)>,
    imports: Vec<Regex>,
}

fn rules(language: &str) -> &'static Rules {
    static RULES: OnceLock<Vec<(&'static str, Rules)>> = OnceLock::new();
    let all = RULES.get_or_init(|| {
        let re = |p: &str| Regex::new(p).expect("built-in pattern");
        let set = |symbols: &[(&'static str, &str)], imports: &[&str]| Rules {
            symbols: symbols.iter().map(|(k, p)| (*k, re(p))).collect(),
            imports: imports.iter().map(|p| re(p)).collect(),
        };
        vec![
            ("rust", set(
                &[
                    ("function", r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:unsafe\s+)?fn\s+(\w+)"),
                    ("type", r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:struct|enum|trait|type)\s+(\w+)"),
                ],
                &[
                    r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;",
                    r"^\s*(?:pub\s+)?use\s+((?:crate|super|self)(?:::\w+)+)",
                ],
            )),
            ("script", set(
                &[
                    ("function", r"^\s*(?:export\s+)?(?:default\s+)?(?:async\s+)?function\s*\*?\s+(\w+)"),
                    ("type", r"^\s*(?:export\s+)?(?:default\s+)?(?:abstract\s+)?(?:class|interface|type|enum)\s+(\w+)"),
                    ("value", r"^export\s+(?:const|let)\s+(\w+)"),
                    ("function", r"^(?:const|let)\s+(\w+)\s*=\s*(?:async\s*)?\([^)]*\)\s*(?::[^=]+)?=>"),
                ],
                &[
                    r#"(?:^|\s)from\s+["']([^"']+)["']"#,
                    r#"^\s*import\s+["']([^"']+)["']"#,
                    r#"(?:require|import)\(\s*["']([^"']+)["']\s*\)"#,
                ],
            )),
            ("python", set(
                &[("function", r"^\s*(?:async\s+)?def\s+(\w+)"), ("type", r"^\s*class\s+(\w+)")],
                &[r"^\s*from\s+([.\w]+)\s+import", r"^\s*import\s+([.\w]+)"],
            )),
            ("go", set(
                &[("function", r"^func\s+(?:\([^)]*\)\s*)?(\w+)"), ("type", r"^type\s+(\w+)")],
                &[r#"^\s*(?:import\s+)?(?:\w+\s+)?"([\w./-]+)"\s*$"#],
            )),
            ("jvm", set(
                &[
                    ("type", r"^\s*(?:[\w@]+\s+)*(?:class|interface|enum|record|object)\s+(\w+)"),
                    ("function", r"^\s*(?:[\w@]+\s+)*fun\s+(?:<[^>]*>\s*)?(\w+)"),
                ],
                &[r"^\s*import\s+(?:static\s+)?([\w.]+)"],
            )),
            ("csharp", set(
                &[("type", r"^\s*(?:\w+\s+)*(?:class|interface|struct|enum|record)\s+(\w+)")],
                &[r"^\s*using\s+([\w.]+)\s*;"],
            )),
            ("c", set(
                &[
                    ("type", r"^\s*(?:class|struct|enum(?:\s+class)?)\s+(?:\w+_API\s+)?(\w+)\s*(?:final\s*)?(?::[^;]*)?\{?\s*$"),
                    ("function", r"^[A-Za-z_][\w:<>,\*&\s]*?\b([A-Za-z_]\w*::~?\w+)\s*\("),
                ],
                &[r#"^\s*#\s*include\s+"([^"]+)""#],
            )),
            ("lua", set(
                &[("function", r"^\s*(?:local\s+)?function\s+([\w.:]+)")],
                &[r#"require\s*\(?\s*["']([\w./]+)["']"#],
            )),
            ("gdscript", set(
                &[("function", r"^\s*(?:static\s+)?func\s+(\w+)"), ("type", r"^\s*class_name\s+(\w+)")],
                &[r#"(?:preload|load)\(\s*"res://([^"]+)""#],
            )),
            ("swift", set(
                &[
                    ("type", r"^\s*(?:\w+\s+)*(?:class|struct|enum|protocol)\s+(\w+)"),
                    ("function", r"^\s*(?:\w+\s+)*func\s+(\w+)"),
                ],
                &[],
            )),
            ("ruby", set(
                &[("type", r"^\s*(?:class|module)\s+([\w:]+)"), ("function", r"^\s*def\s+([\w.?!]+)")],
                &[r#"^\s*require(?:_relative)?\s+["']([^"']+)["']"#],
            )),
            ("php", set(
                &[
                    ("type", r"^\s*(?:\w+\s+)*(?:class|interface|trait)\s+(\w+)"),
                    ("function", r"^\s*(?:\w+\s+)*function\s+(\w+)"),
                ],
                &[r#"(?:require|include)(?:_once)?\s*\(?\s*["']([^"']+)["']"#],
            )),
            ("docs", set(
                &[("section", r"^#{1,3}\s+(.+?)\s*#*$")],
                &[r"\]\(((?:\./|\.\./)?[\w./-]+\.\w+)(?:#[^)]*)?\)"],
            )),
            ("sql", set(
                &[("table", r"(?i)^\s*create\s+(?:table|view)\s+(?:if\s+not\s+exists\s+)?(\w+)")],
                &[],
            )),
        ]
    });
    &all.iter().find(|(name, _)| *name == language).expect("language has rules").1
}

fn note_pattern() -> &'static Regex {
    static NOTE: OnceLock<Regex> = OnceLock::new();
    NOTE.get_or_init(|| {
        Regex::new(r"(?://|#|--|/\*|\*|<!--)\s*(NOTE|WHY|HACK|TODO|FIXME|SAFETY):\s*(.+?)\s*(?:\*/|-->)?$")
            .expect("built-in pattern")
    })
}

pub fn extract(language: &str, source: &str) -> Extracted {
    let rules = rules(language);
    let mut out = Extracted::default();
    for (index, line) in source.lines().enumerate() {
        out.lines = index + 1;
        // Minified bundles would only produce noise.
        if line.len() > 600 {
            continue;
        }
        if out.symbols.len() < MAX_SYMBOLS
            && let Some((kind, name)) = rules
                .symbols
                .iter()
                .find_map(|(kind, re)| re.captures(line).map(|c| (*kind, c[1].to_string())))
        {
            out.symbols.push(Symbol { name, kind: kind.into(), line: index + 1 });
        }
        for re in &rules.imports {
            if let Some(found) = re.captures(line) {
                out.imports.push(found[1].to_string());
                break;
            }
        }
        if out.notes.len() < MAX_NOTES
            && let Some(found) = note_pattern().captures(line)
        {
            out.notes.push(Note {
                tag: found[1].to_string(),
                text: found[2].chars().take(200).collect(),
                line: index + 1,
            });
        }
        if language != "docs" {
            for word in line.split(|c: char| !(c.is_alphanumeric() || c == '_')) {
                if word.len() >= 4 && out.words.len() < MAX_WORDS && !word.starts_with(|c: char| c.is_ascii_digit()) {
                    out.words.insert(word.to_string());
                }
            }
        }
    }
    out.imports.sort();
    out.imports.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_symbols_imports_and_notes() {
        let ts = "import { a } from \"./store\";\nexport default function App() {}\n// WHY: keeps the dock mounted\nexport interface Props {}";
        let got = extract("script", ts);
        assert_eq!(got.imports, vec!["./store"]);
        assert_eq!(got.symbols.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["App", "Props"]);
        assert_eq!(got.notes[0].tag, "WHY");

        let rs = "mod compact;\nuse crate::app::errors::AppResult;\npub(crate) async fn run_it() {}\npub struct Graph;";
        let got = extract("rust", rs);
        assert_eq!(got.imports, vec!["compact", "crate::app::errors::AppResult"]);
        assert_eq!(got.symbols.len(), 2);
        assert_eq!(language_of("a/b.TSX"), Some("script"));
        assert_eq!(language_of("a.png"), None);
    }
}
