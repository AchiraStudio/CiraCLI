//! Keeps credentials out of logs, error messages and the activity log.

use regex::Regex;
use std::sync::LazyLock;

static SECRETS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)(sk-[A-Za-z0-9_\-]{12,}|AIza[0-9A-Za-z_\-]{20,}|gh[pousr]_[A-Za-z0-9]{20,}|xox[abpr]-[A-Za-z0-9\-]{10,}",
        r"|AKIA[0-9A-Z]{16}|bearer\s+[A-Za-z0-9._\-]{12,}",
        r#"|(?:api[_-]?key|token|secret|password|authorization)["']?\s*[:=]\s*["']?(?:bearer\s+)?[^\s"',}]{6,})"#,
    ))
    .expect("valid pattern")
});

pub fn redact(text: &str) -> String {
    SECRETS.replace_all(text, "[redacted]").into_owned()
}

/// Whether an environment variable name suggests its value is a secret.
pub fn is_secret_name(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    ["KEY", "TOKEN", "SECRET", "PASSWORD", "PASSWD", "CREDENTIAL", "AUTH"]
        .iter()
        .any(|part| name.contains(part))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_keys_but_not_ordinary_text() {
        assert_eq!(redact("key sk-ant-REDACTED failed"), "key [redacted] failed");
        assert!(!redact("Authorization: Bearer abcdefghijklmnop").contains("abcdefghijklmnop"));
        assert_eq!(redact("the token count is 5"), "the token count is 5");
        assert!(is_secret_name("OPENAI_API_KEY"));
        assert!(!is_secret_name("HOME"));
    }
}
