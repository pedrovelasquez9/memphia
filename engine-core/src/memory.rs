use crate::{Scope, Target, Validity};
use std::{cmp::Reverse, collections::BTreeSet};

#[derive(Clone, Debug)]
pub struct Memory {
    pub id: i64,
    pub scope: Scope,
    pub body: String,
    pub validity: Validity,
}

/// What a delivery is about.
#[derive(Clone, Copy)]
pub enum Focus<'a> {
    /// Every memory, when the reader asks without a path. Those of the project go first.
    Everything,
    /// The whole project, when a session starts.
    Project,
    Paths(Target<'a>),
    /// The first file of a project that the session did not start in.
    ProjectAndPaths(Target<'a>),
}

impl Memory {
    pub fn relevant(&self, focus: Focus<'_>) -> bool {
        self.rank(focus).is_some() || self.elsewhere(focus)
    }

    fn rank(&self, focus: Focus<'_>) -> Option<usize> {
        match (focus, &self.scope) {
            (Focus::Everything, scope) => Some(usize::from(*scope == Scope::Project)),
            (Focus::Project | Focus::ProjectAndPaths(_), Scope::Project) => Some(0),
            (Focus::Project, _) | (Focus::Paths(_), Scope::Project) => None,
            (Focus::Paths(target) | Focus::ProjectAndPaths(target), scope) => {
                scope.rank(target).map(|(rank, _)| rank)
            }
        }
    }

    /// Belongs to other files. Only its title is given, because reading those files brings it whole.
    fn elsewhere(&self, focus: Focus<'_>) -> bool {
        !matches!(focus, Focus::Paths(_)) && self.rank(focus).is_none()
    }

    fn doubtful(&self) -> bool {
        matches!(self.validity, Validity::NeedsReview(_))
    }
}

#[derive(Debug, Default)]
pub struct Selection<'a> {
    pub items: Vec<&'a Memory>,
    pub withdrawn: Vec<i64>,
    pub omitted: usize,
    /// First omitted memories, so that the reader knows what to look for.
    pub pending: Vec<&'a Memory>,
}

impl Selection<'_> {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.withdrawn.is_empty() && self.omitted == 0
    }
}

/// Ties keep the order of `memories`. At most `listed` omitted memories are named.
pub fn select<'a>(
    memories: &'a [Memory],
    focus: Focus<'_>,
    delivered: &BTreeSet<i64>,
    listed: usize,
    fits: impl Fn(&Selection) -> bool,
) -> Selection<'a> {
    let mut selection = Selection::default();
    let mut missing = Vec::new();
    for id in delivered {
        let known = memories.iter().find(|memory| memory.id == *id);
        if known.is_none_or(Memory::doubtful) {
            missing.push(*id);
        }
    }
    let available = || {
        memories
            .iter()
            .filter(|memory| !delivered.contains(&memory.id) && !memory.doubtful())
    };
    let elsewhere: Vec<_> = available()
        .filter(|memory| memory.elsewhere(focus))
        .collect();
    let mut candidates: Vec<_> = available()
        .filter_map(|memory| Some((memory.rank(focus)?, memory)))
        .collect();
    candidates.sort_by_key(|(rank, _)| Reverse(*rank));
    selection.withdrawn = missing;
    selection.items = candidates.into_iter().map(|(_, m)| m).collect();
    selection.omitted = elsewhere.len();
    selection.pending = elsewhere.iter().copied().take(listed).collect();
    if fits(&selection) {
        return selection;
    }
    let mut partial = Selection {
        omitted: selection.items.len() + selection.withdrawn.len() + elsewhere.len(),
        pending: selection
            .items
            .iter()
            .chain(&elsewhere)
            .copied()
            .take(listed)
            .collect(),
        ..Selection::default()
    };
    let listed = if fits(&partial) { listed } else { 0 };
    partial.pending.truncate(listed);
    for id in selection.withdrawn {
        partial.withdrawn.push(id);
        partial.omitted -= 1;
        if !fits(&partial) {
            partial.withdrawn.pop();
            partial.omitted += 1;
            return if fits(&partial) {
                partial
            } else {
                Selection::default()
            };
        }
    }
    let candidates = selection.items;
    for memory in &candidates {
        let before = partial.pending;
        partial.items.push(memory);
        partial.omitted -= 1;
        partial.pending = candidates
            .iter()
            .chain(&elsewhere)
            .copied()
            .filter(|other| !partial.items.iter().any(|item| item.id == other.id))
            .take(listed)
            .collect();
        if !fits(&partial) {
            partial.items.pop();
            partial.omitted += 1;
            partial.pending = before;
        }
    }
    if fits(&partial) {
        partial
    } else {
        Selection::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Issue;

    fn memory(id: i64, scope: Scope) -> Memory {
        Memory {
            id,
            scope,
            body: format!("memory {id}"),
            validity: Validity::Current,
        }
    }
    fn ids(selection: &Selection) -> Vec<i64> {
        selection.items.iter().map(|memory| memory.id).collect()
    }

    #[test]
    fn project_memories_only_when_the_session_starts() {
        let memories = [
            memory(1, Scope::Project),
            memory(2, Scope::Dir("src".into())),
            memory(3, Scope::File("src/a.ts".into())),
            memory(4, Scope::Dir("other".into())),
        ];
        let none = BTreeSet::new();
        assert_eq!(
            ids(&select(&memories, Focus::Project, &none, 0, |_| true)),
            [1]
        );
        let target = Target::Path("src/a.ts", false);
        let both = Focus::ProjectAndPaths(target);
        assert_eq!(ids(&select(&memories, both, &none, 0, |_| true)), [3, 2, 1]);
        let target = Focus::Paths(target);
        assert_eq!(ids(&select(&memories, target, &none, 0, |_| true)), [3, 2]);
    }

    #[test]
    fn withdraws_doubtful_or_missing_and_never_repeats() {
        let mut memories = [memory(1, Scope::Project), memory(2, Scope::Project)];
        memories[0].validity = Validity::NeedsReview(Issue::MissingFragment);
        let delivered = BTreeSet::from([1, 2, 9]);
        let selection = select(&memories, Focus::Project, &delivered, 0, |_| true);
        assert_eq!(selection.withdrawn, [1, 9]);
        assert!(selection.items.is_empty());
        let nothing_delivered = BTreeSet::new();
        let selection = select(&memories, Focus::Project, &nothing_delivered, 0, |_| true);
        assert_eq!(ids(&selection), [2]);
        assert!(selection.withdrawn.is_empty());
    }

    #[test]
    fn skips_only_what_does_not_fit() {
        let mut memories: Vec<_> = (1..=3).map(|id| memory(id, Scope::Project)).collect();
        memories[1].body = "x".repeat(400);
        let size = |s: &Selection| s.items.iter().map(|m| m.body.len()).sum::<usize>();
        let selection = select(&memories, Focus::Project, &BTreeSet::new(), 5, |s| {
            size(s) < 100
        });
        assert_eq!(ids(&selection), [1, 3]);
        let pending: Vec<_> = selection.pending.iter().map(|memory| memory.id).collect();
        assert_eq!((pending, selection.omitted), (vec![2], 1));
    }

    #[test]
    fn names_the_first_omitted_only_when_there_is_space() {
        let memories: Vec<_> = (1..=9).map(|id| memory(id, Scope::Project)).collect();
        let none = BTreeSet::new();
        let selection = select(&memories, Focus::Project, &none, 2, |s| s.items.len() < 4);
        let pending: Vec<_> = selection.pending.iter().map(|memory| memory.id).collect();
        assert_eq!((pending, selection.omitted), (vec![4, 5], 6));
        let fits = |s: &Selection| s.items.len() < 4 && s.pending.is_empty();
        let selection = select(&memories, Focus::Project, &none, 2, fits);
        assert_eq!(ids(&selection), [1, 2, 3]);
    }
}
