#![forbid(unsafe_code)]
pub mod capture;
pub mod continuity;
pub mod memory;
pub mod task;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Force {
    Must,
    Should,
}
impl Force {
    pub fn name(self) -> &'static str {
        match self {
            Self::Must => "must",
            Self::Should => "should",
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Scope {
    Project,
    Dir(String),
    File(String),
    Command(String),
}
impl Scope {
    pub fn parts(&self) -> (&'static str, &str) {
        match self {
            Self::Project => ("project", ""),
            Self::Dir(p) => ("dir", p),
            Self::File(p) => ("file", p),
            Self::Command(p) => ("command", p),
        }
    }
    fn rank(&self, target: Target<'_>) -> Option<(usize, &'static str)> {
        match (self, target) {
            (Self::Project, _) => Some((0, "matched_project")),
            (_, Target::Prompt(paths, fold, commands)) => self
                .rank(Target::Paths(paths, fold))
                .into_iter()
                .chain(
                    commands
                        .iter()
                        .filter_map(|args| self.rank(Target::Command(args))),
                )
                .max(),
            (_, Target::Paths(paths, fold)) => paths
                .iter()
                .filter_map(|path| self.rank(Target::Path(path, fold)))
                .max(),
            (Self::Command(prefix), Target::Command(args)) => {
                let mut words = prefix.split_ascii_whitespace();
                let count = words.clone().count();
                (count > 0
                    && args.len() >= count
                    && words.by_ref().eq(args[..count].iter().map(String::as_str)))
                .then_some((count, "matched_command"))
            }
            (Self::File(f), Target::Path(path, fold)) if same(f, path, fold) => {
                Some((usize::MAX, "matched_file"))
            }
            (Self::Dir(d), Target::Path(path, fold)) => {
                let mut segments = path.split('/');
                d.split('/')
                    .all(|part| segments.next().is_some_and(|s| same(part, s, fold)))
                    .then_some((d.split('/').count(), "matched_dir"))
            }
            _ => None,
        }
    }
}
fn same(a: &str, b: &str, fold: bool) -> bool {
    a == b || (fold && a.to_lowercase() == b.to_lowercase())
}

#[derive(Clone, Copy)]
pub enum Target<'a> {
    Path(&'a str, bool),
    Paths(&'a [String], bool),
    /// Validated local paths and literal commands mentioned in the same prompt.
    Prompt(&'a [String], bool, &'a [Vec<String>]),
    Command(&'a [String]),
}
impl<'a> From<&'a str> for Target<'a> {
    fn from(path: &'a str) -> Self {
        Self::Path(path, false)
    }
}

/// Shell text is limited to literal words. It is never evaluated.
pub fn simple_command(text: &str) -> Result<Vec<String>, &'static str> {
    if !text
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b" \t_./:@+-".contains(&b))
    {
        return Err("unsupported_command");
    }
    let args: Vec<_> = text.split_ascii_whitespace().map(str::to_owned).collect();
    if args.is_empty() {
        return Err("unsupported_command");
    }
    Ok(args)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Issue {
    MissingFile,
    MissingFragment,
    ReadError,
    InvalidUtf8,
    Outside,
    TooLarge,
    ReadLimit,
    NotRegular,
}
impl Issue {
    pub fn name(self) -> &'static str {
        match self {
            Self::MissingFile => "missing_file",
            Self::MissingFragment => "missing_fragment",
            Self::ReadError => "read_error",
            Self::InvalidUtf8 => "invalid_utf8",
            Self::Outside => "unauthorized_path",
            Self::TooLarge => "file_too_large",
            Self::ReadLimit => "read_limit",
            Self::NotRegular => "not_regular_file",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Default)]
pub enum Validity {
    #[default]
    NotCheckable,
    Current,
    NeedsReview(Issue),
}
impl Validity {
    pub fn name(self) -> &'static str {
        match self {
            Self::NotCheckable => "not_checkable",
            Self::Current => "current",
            Self::NeedsReview(_) => "needs_review",
        }
    }
    pub fn issue(self) -> Option<&'static str> {
        if let Self::NeedsReview(issue) = self {
            Some(issue.name())
        } else {
            None
        }
    }
    pub fn assess(results: impl IntoIterator<Item = Result<(), Issue>>) -> Self {
        let mut status = Self::NotCheckable;
        for result in results {
            match result {
                Ok(()) => status = Self::Current,
                Err(e) => return Self::NeedsReview(e),
            }
        }
        status
    }
}
pub fn normalized(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}
pub fn match_fragment(text: &str, literal: &str) -> Result<(), Issue> {
    if !literal.is_empty() && normalized(text).contains(&normalized(literal)) {
        Ok(())
    } else {
        Err(Issue::MissingFragment)
    }
}

pub fn validate(body: &str) -> Result<(), &'static str> {
    if body.trim().is_empty() || body.chars().count() > 400 || body.chars().any(char::is_control) {
        return Err("Use 1 to 400 visible characters in one line");
    }
    check_secrets(body)
}

/// Check incoming text without applying the length limit for stored summaries.
pub fn check_secrets(body: &str) -> Result<(), &'static str> {
    let lower = body.to_ascii_lowercase().replace(' ', "");
    if [
        "privatekey-----",
        "password=",
        "passwd=",
        "token=",
        "api_key=",
        "apikey=",
        "secret=",
        "ghp_",
        "github_pat_",
    ]
    .iter()
    .any(|s| lower.contains(s))
        || body
            .split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '-' | '_'))
            .any(|word| {
                (word.starts_with("sk-") && word.len() >= 16)
                    || (word.starts_with("AKIA") && word.len() == 20)
            })
        || body
            .split_whitespace()
            .zip(body.split_whitespace().skip(1))
            .any(|(word, next)| word.eq_ignore_ascii_case("bearer") && next.len() >= 16)
    {
        return Err("Possible secret. Remove it before saving");
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub struct Rule {
    pub direct_client: Option<String>,
    pub id: i64,
    pub kind: String,
    pub revision: i64,
    pub force: Force,
    pub body: String,
    pub active: bool,
    pub validity: Validity,
    pub scopes: Vec<Scope>,
}

impl Rule {
    pub fn applicable(&self, target: Target<'_>) -> bool {
        self.active && self.scopes.iter().any(|s| s.rank(target).is_some())
    }
}

#[derive(Default, Debug)]
pub struct Decision<'a> {
    pub items: Vec<&'a Rule>,
    pub reasons: BTreeMap<i64, &'static str>,
    pub withheld: usize,
    pub omitted: usize,
    pub missing_must: usize,
}
#[derive(Debug, PartialEq)]
pub struct BudgetTooSmall;
#[derive(Clone, Copy)]
pub struct Budget {
    pub bytes: usize,
    pub tokens: usize,
}
impl Default for Budget {
    fn default() -> Self {
        Self {
            bytes: 2400,
            tokens: 600,
        }
    }
}
impl Budget {
    pub fn fits(self, size: usize) -> bool {
        size <= self.bytes && size.div_ceil(3) <= self.tokens
    }
}

// Each rule arrives with all its scopes. The adapter measures the real envelope.
pub fn resolve<'a, 't>(
    rules: &'a [Rule],
    target: impl Into<Target<'t>>,
    budget: Budget,
    measure: impl Fn(&Decision) -> usize,
) -> Result<Decision<'a>, BudgetTooSmall> {
    let target = target.into();
    let mut out = Decision::default();
    let mut matches = Vec::new();
    for r in rules {
        let reason = if !r.active {
            "inactive"
        } else if let Some((rank, why)) = r.scopes.iter().filter_map(|s| s.rank(target)).max() {
            if r.force == Force::Should && matches!(r.validity, Validity::NeedsReview(_)) {
                out.withheld += 1;
                out.reasons.insert(r.id, "evidence_changed");
                continue;
            }
            matches.push((r, rank, why));
            continue;
        } else {
            "out_of_scope"
        };
        out.reasons.insert(r.id, reason);
    }
    matches.sort_by_key(|(r, rank, _)| (r.force, std::cmp::Reverse(*rank), r.id));
    // Include the explanation when measuring each candidate, even on the first pass.
    for (r, _, why) in &matches {
        out.reasons.insert(r.id, why);
    }
    // The complete package goes first, to avoid keeping room for needless notices.
    out.items = matches.iter().map(|m| m.0).collect();
    if budget.fits(measure(&out)) {
        return Ok(out);
    }
    out.items.clear();
    out.omitted = matches.len();
    out.missing_must = matches.iter().filter(|m| m.0.force == Force::Must).count();
    let mut blocked = false;
    for (r, _, _) in matches {
        let required = usize::from(r.force == Force::Must);
        if !blocked || required == 1 {
            out.items.push(r);
            out.omitted -= 1;
            out.missing_must -= required;
            if budget.fits(measure(&out)) {
                continue;
            }
            out.items.pop();
            out.omitted += 1;
            out.missing_must += required;
        }
        blocked |= required == 1;
        out.reasons.insert(r.id, "over_budget");
    }
    if !budget.fits(measure(&out)) {
        return Err(BudgetTooSmall);
    }
    Ok(out)
}

/// The graph includes the approved replacements and those under evaluation.
pub fn replacement_cycle(source: i64, edges: &[(i64, i64)]) -> bool {
    use std::collections::BTreeSet;
    let mut seen = BTreeSet::new();
    let mut pending = vec![source];
    while let Some(node) = pending.pop() {
        if !seen.insert(node) {
            continue;
        }
        for &(from, to) in edges {
            if from == node {
                if to == source {
                    return true;
                }
                pending.push(to)
            }
        }
    }
    false
}

#[test]
fn detects_indirect_replacement() {
    assert!(replacement_cycle(1, &[(1, 2), (2, 3), (3, 1)]));
    assert!(!replacement_cycle(1, &[(1, 2), (2, 3), (1, 3)]));
}

/// State of the last confirmed output of a rule in the current epoch.
pub struct Emission {
    pub revision: Option<i64>,
    pub validity: Option<String>,
    pub scope_changed: bool,
}

/// Incremental selection happens after observing the evidence and before the budget.
/// A withdrawal only has the ID. It does not carry the text of the old revision.
pub fn incremental(
    mut rules: Vec<Rule>,
    target: Target<'_>,
    mut last: BTreeMap<i64, Emission>,
) -> Vec<Rule> {
    rules.retain(|rule| {
        let applies = rule.applicable(target);
        let Some(prev) = last.get(&rule.id) else {
            return applies;
        };
        if !applies {
            if !prev.scope_changed && prev.revision == Some(rule.revision) {
                last.remove(&rule.id);
            }
            return false;
        }
        if rule.force == Force::Should && matches!(rule.validity, Validity::NeedsReview(_)) {
            return false;
        }
        let changed = prev.revision != Some(rule.revision)
            || prev.validity.as_deref() != Some(rule.validity.name());
        last.remove(&rule.id);
        changed
    });
    for id in last.into_keys() {
        rules.push(Rule {
            direct_client: None,
            id,
            revision: 0,
            kind: "withdrawn".into(),
            force: Force::Must,
            body: String::new(),
            active: true,
            validity: Validity::NotCheckable,
            scopes: vec![Scope::Project],
        });
    }
    rules
}
