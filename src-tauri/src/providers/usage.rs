//! What a reply uses while it is produced, and whether the numbers are real.

use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Tokens {
    /// Everything sent to the model, cached tokens included.
    pub input: i64,
    /// The part of `input` read from the provider's cache.
    pub cached: i64,
    pub output: i64,
    pub reasoning: i64,
}

impl Tokens {
    /// Reads a usage object in Anthropic's, Antigravity's or OpenAI's shape.
    pub fn parse(usage: &Value) -> Self {
        let n = |key: &str| usage.get(key).and_then(Value::as_i64).unwrap_or(0);
        let at = |path: &str| usage.pointer(path).and_then(Value::as_i64).unwrap_or(0);
        // Anthropic and Antigravity count cache reads apart from `input_tokens`;
        // OpenAI counts them inside `prompt_tokens`.
        let cache_read = n("cache_read_input_tokens") + n("cache_read_tokens");
        Self {
            input: n("input_tokens") + n("prompt_tokens") + cache_read + n("cache_creation_input_tokens"),
            cached: cache_read + at("/prompt_tokens_details/cached_tokens"),
            output: n("output_tokens") + n("completion_tokens"),
            reasoning: n("thinking_tokens") + n("reasoning_tokens") + at("/completion_tokens_details/reasoning_tokens"),
        }
    }

    /// Later reports of one request repeat or grow its numbers, never add to them.
    pub fn merge(&mut self, other: Self) {
        self.input = self.input.max(other.input);
        self.cached = self.cached.max(other.cached);
        self.output = self.output.max(other.output);
        self.reasoning = self.reasoning.max(other.reasoning);
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// How far the numbers can be trusted.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// Reported by the provider for the requests made so far.
    Reported,
    /// Counted here from the text, because the provider has not said.
    Estimated,
    /// The provider's closing figure.
    Final,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    #[serde(flatten)]
    pub tokens: Tokens,
    /// Only what a provider reported; never worked out here.
    pub cost_usd: Option<f64>,
    pub source: Source,
}

/// Adds up a turn that makes several model requests.
#[derive(Debug, Default)]
pub struct Meter {
    requests: HashMap<String, Tokens>,
    current: String,
}

impl Meter {
    /// Records a report for one request, which also becomes the current one.
    pub fn record(&mut self, request: &str, tokens: Tokens) {
        self.current = request.to_string();
        self.record_current(tokens);
    }

    /// For reports that do not name their request.
    pub fn record_current(&mut self, tokens: Tokens) {
        if !tokens.is_empty() {
            self.requests.entry(self.current.clone()).or_default().merge(tokens);
        }
    }

    pub fn total(&self) -> Option<Tokens> {
        (!self.requests.is_empty()).then(|| {
            self.requests.values().fold(Tokens::default(), |sum, t| Tokens {
                input: sum.input + t.input,
                cached: sum.cached + t.cached,
                output: sum.output + t.output,
                reasoning: sum.reasoning + t.reasoning,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn adds_requests_without_counting_a_repeated_report_twice() {
        let mut meter = Meter::default();
        assert_eq!(meter.total(), None);
        let start = json!({ "input_tokens": 2, "cache_read_input_tokens": 1000, "cache_creation_input_tokens": 100, "output_tokens": 1 });
        meter.record("a", Tokens::parse(&start));
        meter.record_current(Tokens::parse(&json!({ "output_tokens": 50 })));
        meter.record("a", Tokens::parse(&start));
        meter.record("b", Tokens::parse(&json!({ "input_tokens": 10, "output_tokens": 5 })));
        assert_eq!(meter.total(), Some(Tokens { input: 1112, cached: 1000, output: 55, reasoning: 0 }));

        let openai = json!({
            "prompt_tokens": 80, "completion_tokens": 20,
            "prompt_tokens_details": { "cached_tokens": 64 },
            "completion_tokens_details": { "reasoning_tokens": 7 }
        });
        assert_eq!(Tokens::parse(&openai), Tokens { input: 80, cached: 64, output: 20, reasoning: 7 });
    }
}
