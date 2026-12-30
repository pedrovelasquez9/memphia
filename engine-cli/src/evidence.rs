use crate::{Result, repo::Repo, store::Store};
use cap_std::{ambient_authority, fs::Dir};
use memphia_core::{Issue, Rule, Target, Validity, match_fragment};
use std::{
    collections::BTreeMap,
    io::{self, Read},
    path::PathBuf,
};

/// A note cites up to eight files, so a low limit held back notes that were still true.
const MAX_FILES: usize = 256;
const MAX_SIZE: u64 = 1024 * 1024;
type Observation<T> = std::result::Result<T, Issue>;
pub type Failures = BTreeMap<i64, Vec<(String, &'static str)>>;

pub fn allowed(path: &str) -> bool {
    path.split('/').all(|part| {
        !matches!(part, "" | "." | "..")
            && !part.eq_ignore_ascii_case(".git")
            && !part.contains(['\\', ':'])
            && !part.chars().any(char::is_control)
            && !part.ends_with(['.', ' '])
    })
}
fn classify(e: io::Error) -> Issue {
    match e.kind() {
        io::ErrorKind::NotFound => Issue::MissingFile,
        _ => Issue::ReadError,
    }
}

pub(crate) fn read_bytes(root: &Dir, path: &str) -> Observation<Vec<u8>> {
    if !allowed(path) {
        return Err(Issue::Outside);
    }
    let mut relative = PathBuf::new();
    for part in path.split('/') {
        relative.push(part);
        let meta = root.symlink_metadata(&relative).map_err(classify)?;
        if meta.file_type().is_symlink() {
            return Err(Issue::Outside);
        }
    }
    let meta = root.metadata(&relative).map_err(classify)?;
    if !meta.is_file() {
        return Err(Issue::NotRegular);
    }
    if meta.len() > MAX_SIZE {
        return Err(Issue::TooLarge);
    }
    let file = root.open(&relative).map_err(classify)?;
    if !file.metadata().map_err(classify)?.is_file() {
        return Err(Issue::NotRegular);
    }
    let mut data = Vec::new();
    file.take(MAX_SIZE + 1)
        .read_to_end(&mut data)
        .map_err(classify)?;
    if data.len() as u64 > MAX_SIZE {
        return Err(Issue::TooLarge);
    }
    Ok(data)
}
fn read(root: &Dir, path: &str) -> Observation<String> {
    String::from_utf8(read_bytes(root, path)?).map_err(|_| Issue::InvalidUtf8)
}

pub struct FragmentReader {
    root: io::Result<Dir>,
    cache: BTreeMap<String, Observation<String>>,
}
impl FragmentReader {
    pub fn new(repo: &Repo) -> Self {
        Self {
            root: Dir::open_ambient_dir(&repo.root, ambient_authority()),
            cache: BTreeMap::new(),
        }
    }
    fn text(&mut self, path: &str) -> Observation<&str> {
        if self.cache.len() >= MAX_FILES && !self.cache.contains_key(path) {
            return Err(Issue::ReadLimit);
        }
        self.cache
            .entry(path.to_owned())
            .or_insert_with(|| {
                self.root
                    .as_ref()
                    .map_err(|_| Issue::ReadError)
                    .and_then(|root| read(root, path))
            })
            .as_deref()
            .map_err(|issue| *issue)
    }
    pub fn check(&mut self, path: &str, literal: &str) -> Observation<()> {
        match_fragment(self.text(path)?, literal)
    }
    pub fn line(&mut self, path: &str, number: usize) -> Observation<String> {
        let text = memphia_core::normalized(self.text(path)?);
        number
            .checked_sub(1)
            .and_then(|index| text.split('\n').nth(index))
            .map(|line| line.trim().to_owned())
            .ok_or(Issue::MissingFragment)
    }
}

pub fn observe(
    repo: &Repo,
    db: &Store,
    target: Option<Target>,
    id: Option<i64>,
) -> Result<(Vec<Rule>, Failures)> {
    // Scopes and fragments must come from the same snapshot.
    let tx = db.db.unchecked_transaction()?;
    let mut rules = crate::amendment::applicable(repo, db, id)?;
    let mut fragments: BTreeMap<(i64, i64), Vec<(String, String)>> = BTreeMap::new();
    {
        let mut stmt = tx.prepare(
            "SELECT f.knowledge_id,f.revision,f.path,f.literal FROM evidence_fragment f
 JOIN knowledge_revision r USING(knowledge_id,revision)
 JOIN activation USING(knowledge_id,revision)
 JOIN knowledge k ON f.knowledge_id=k.id
 WHERE k.project_id=? AND r.state='active' ORDER BY f.knowledge_id,f.path,f.literal",
        )?;
        let mut rows = stmt.query([db.project])?;
        while let Some(row) = rows.next()? {
            fragments
                .entry((row.get(0)?, row.get(1)?))
                .or_default()
                .push((row.get(2)?, row.get(3)?));
        }
    }
    tx.commit()?;
    let mut failures = Failures::new();
    if fragments.is_empty() {
        return Ok((rules, failures));
    }
    let mut reader = FragmentReader::new(repo);
    rules.sort_by_key(|r| (r.force, r.id));
    for rule in &mut rules {
        if !rule.active || target.is_some_and(|t| !rule.applicable(t)) {
            continue;
        }
        let Some(checks) = fragments.get(&(rule.id, rule.revision)) else {
            continue;
        };
        let mut results = vec![];
        for (path, literal) in checks {
            let result = reader.check(path, literal);
            if let Err(issue) = result {
                failures
                    .entry(rule.id)
                    .or_default()
                    .push((path.clone(), issue.name()));
            }
            results.push(result);
        }
        rule.validity = Validity::assess(results);
    }
    Ok((rules, failures))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_limited_number_of_files() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().to_owned();
        let mut reader = FragmentReader::new(&Repo {
            root: root.clone(),
            common: root.clone(),
            tree: root.clone(),
        });
        for index in 0..=MAX_FILES {
            std::fs::write(root.join(index.to_string()), "present").unwrap();
            let expected = if index < MAX_FILES {
                Ok(())
            } else {
                Err(Issue::ReadLimit)
            };
            assert_eq!(reader.check(&index.to_string(), "present"), expected);
        }
    }
}
