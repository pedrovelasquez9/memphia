//! Continuity policy. The CLI provides the clock, the version and the observations.
use crate::validate;

pub fn validate_id(id: &str) -> Result<(), &'static str> {
    if id.len() > 96
        || !id.starts_with(|c: char| c.is_ascii_alphanumeric())
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
    {
        return Err("Invalid task ID");
    }
    validate(id)
}

pub fn validate_notes(objective: &str, lists: [&[String]; 5]) -> Result<(), &'static str> {
    validate(objective)?;
    for list in lists {
        if list.len() > 32 {
            return Err("Too many entries in the checkpoint");
        }
        for item in list {
            validate(item)?;
        }
    }
    Ok(())
}

pub fn next_version(
    stored: Option<(i64, i64)>,
    expected: i64,
    now: i64,
) -> Result<i64, &'static str> {
    let Some((version, expires)) = stored else {
        return if expected == 0 {
            Ok(1)
        } else {
            Err("task_conflict")
        };
    };
    if expires <= now && expected != 0 {
        return Err("task_expired");
    }
    if expires > now && expected != version {
        return Err("task_conflict");
    }
    version.checked_add(1).ok_or("task_conflict")
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Change {
    Created,
    Modified,
    Deleted,
    Unavailable(&'static str),
}
impl Change {
    pub fn name(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Modified => "modified",
            Self::Deleted => "deleted",
            Self::Unavailable(cause) => cause,
        }
    }
}

pub fn compare(
    saved: Option<&str>,
    observed: Result<Option<&str>, &'static str>,
) -> Option<Change> {
    match (saved, observed) {
        (_, Err(reason)) => Some(Change::Unavailable(reason)),
        (None, Ok(Some(_))) => Some(Change::Created),
        (Some(_), Ok(None)) => Some(Change::Deleted),
        (Some(a), Ok(Some(b))) if a != b => Some(Change::Modified),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expiry_and_stale_writers() {
        assert_eq!(next_version(None, 0, 9), Ok(1));
        assert_eq!(next_version(Some((4, 10)), 4, 9), Ok(5));
        assert_eq!(next_version(Some((4, 10)), 0, 9), Err("task_conflict"));
        assert_eq!(next_version(Some((4, 10)), 4, 10), Err("task_expired"));
        assert_eq!(next_version(Some((4, 10)), 0, 10), Ok(5));
        assert_eq!(next_version(Some((5, 30)), 4, 11), Err("task_conflict"));
    }
    #[test]
    fn file_changes() {
        assert_eq!(compare(None, Ok(None)), None);
        assert_eq!(compare(None, Ok(Some("a"))), Some(Change::Created));
        assert_eq!(compare(Some("a"), Ok(None)), Some(Change::Deleted));
        assert_eq!(compare(Some("a"), Ok(Some("b"))), Some(Change::Modified));
        assert_eq!(
            compare(Some("a"), Err("read_error")),
            Some(Change::Unavailable("read_error"))
        );
    }
}
