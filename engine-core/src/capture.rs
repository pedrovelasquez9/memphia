//! Policy for a single proposed learning. No parsing, persistence or activation.
//! The caller supplies canonical scopes and independently observed evidence.
use crate::{Force, Scope};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Intent {
    Rule,
    Decision,
    Pattern,
    Fact,
    Experiment,
    Hypothesis,
    Progress,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Modality {
    Require,
    Forbid,
    Prefer,
    Describe,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Duration {
    Task,
    Lasting,
    Unclear,
}

/// A single assertion, never the entire conversation. Preserve negations.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Statement<'a> {
    pub text: &'a str,
    pub scope: &'a Scope,
    pub intent: Intent,
    pub modality: Modality,
    pub duration: Duration,
}

/// Supplied by the adapter, never deserialized from model arguments.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Origin<'a> {
    /// Independently checked, unquoted assertion from the matching user turn.
    /// Client name, session ID or a model claim alone belong in Unknown.
    Direct(Statement<'a>),
    Observation,
    Inference,
    Memory,
    File,
    Quote,
    Tool,
    Import,
    Unknown,
}

/// Applies to the entire turn, including progress and reminders.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Retention {
    Allowed,
    OptOut,
    Sensitive,
    Excluded,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Discard,
    Progress,
    Hint,
    /// Eligible for a revision. The caller must still check conflicts.
    Revision(Force),
}

/// Check each candidate separately. Never let a verified neighbour confer
/// authority on a quotation, an inference or an earlier memory.
#[must_use]
pub fn classify(candidate: Statement<'_>, origin: Origin<'_>, retention: Retention) -> Outcome {
    if retention != Retention::Allowed || candidate.text.trim().is_empty() {
        return Outcome::Discard;
    }

    match origin {
        // Imports have their own quarantine. Keep raw external text out of capture.
        Origin::Import | Origin::Quote | Origin::File | Origin::Tool => return Outcome::Discard,
        // Even a hint must not preserve a broader or inverted instruction.
        Origin::Direct(observed) if observed != candidate => return Outcome::Discard,
        Origin::Memory => return Outcome::Hint,
        Origin::Direct(_) | Origin::Observation | Origin::Inference | Origin::Unknown => {}
    }

    match candidate.duration {
        Duration::Task => return Outcome::Progress,
        Duration::Unclear => return Outcome::Discard,
        Duration::Lasting => {}
    }
    match candidate.intent {
        Intent::Experiment | Intent::Hypothesis | Intent::Progress => Outcome::Progress,
        Intent::Fact => Outcome::Hint,
        Intent::Rule | Intent::Decision | Intent::Pattern => {
            if !matches!(origin, Origin::Direct(_)) {
                return Outcome::Hint;
            }
            match candidate.modality {
                Modality::Require | Modality::Forbid => Outcome::Revision(Force::Must),
                Modality::Prefer => Outcome::Revision(Force::Should),
                Modality::Describe => Outcome::Hint,
            }
        }
    }
}

/// Narrow, explicit instructions whose target can be matched without
/// inferring a subject from free text. Never index the discarded alternative.
#[derive(Debug, PartialEq, Eq)]
pub enum Amendment {
    Replace { old: String, current: String },
    Skip { object: String },
}

fn without_reason(text: &str) -> &str {
    [" para ", " porque ", " because ", " for "]
        .into_iter()
        .filter_map(|sep| text.find(sep))
        .min()
        .map_or(text, |end| &text[..end])
}

fn strip_prefix<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    text.get(..prefix.len())?
        .eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

impl Amendment {
    pub fn parse(text: &str) -> Option<Self> {
        for prefix in ["esta vez omite ", "this time skip "] {
            if let Some(object) = strip_prefix(text, prefix) {
                return (!object.trim().is_empty()).then(|| Self::Skip {
                    object: object.to_lowercase(),
                });
            }
        }
        for (prefix, sep, result) in [
            ("cambiamos de ", " a ", "Preferimos "),
            ("pasamos de ", " a ", "Preferimos "),
            ("sustituimos ", " por ", "Preferimos "),
            ("we switched from ", " to ", "We prefer "),
            ("switch from ", " to ", "We prefer "),
            ("replace ", " with ", "We prefer "),
        ] {
            if let Some(rest) = strip_prefix(text, prefix) {
                let (old, new) = rest.split_once(sep)?;
                let name = without_reason(new);
                let identifier = |s: &str| {
                    !s.is_empty()
                        && s.starts_with(char::is_alphanumeric)
                        && s.chars()
                            .all(|c| c.is_alphanumeric() || "-._+#".contains(c))
                };
                if !identifier(old) || !identifier(name) || old.eq_ignore_ascii_case(name) {
                    return None;
                }
                return Some(Self::Replace {
                    old: old.to_lowercase(),
                    current: format!("{result}{new}"),
                });
            }
        }
        None
    }

    pub fn matches(&self, body: &str) -> bool {
        let lower = body.to_lowercase();
        match self {
            Self::Replace { old, .. } => [
                "preferimos ",
                "hemos decidido ",
                "we prefer ",
                "we decided ",
            ]
            .iter()
            .any(|prefix| {
                lower
                    .strip_prefix(prefix)
                    .is_some_and(|s| without_reason(s) == old)
            }),
            Self::Skip { object } => ["siempre ejecuta ", "siempre realiza ", "always run "]
                .iter()
                .any(|prefix| lower.strip_prefix(prefix) == Some(object)),
        }
    }
}
