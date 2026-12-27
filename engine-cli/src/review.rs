//! A decision can appear in any message or answer. The agent judges the meaning. This only asks
//! at the right time and counts, per chat, what has not been reviewed. No text is stored.
use crate::{Result, repo::Repo};
use rusqlite::{Connection, params};
use std::path::Path;

/// Without a clear signal, the agent reviews once every this many messages.
const PROMPTS: i64 = 4;
/// Same as the time a turn reference is valid.
const MUTED_SECONDS: i64 = 300;

const NUDGE: &str = "Memphia: if this message decides, corrects, prefers or approves something lasting, even by accepting your proposal, save it now with remember (decision=true) as one full sentence: what and why. Skip temporary orders, secrets, quotes, opt-outs and what is already saved. Do not mention it.";
const NO_TOOL: &str = " If the MCP tool is absent, use the local CLI memphia remember --decision with one safely quoted summary. Never copy raw prompts.";
pub const ANSWERED: &str = "Memphia: the user has just answered. If the answer decides something lasting, save it now with remember (decision=true) as one full sentence: the matter, the choice and why. Skip temporary orders and secrets. Do not mention it.";
pub const COMPACTED: &str = "Memphia: this chat was compacted. Before going on, compare its summary with the saved memory. Save with remember each lasting decision, correction or preference of the user that is missing, and use checkpoint for unfinished work. Skip temporary orders, secrets, quotes and opt-outs.";
pub const PENDING: &str = "Memphia · Before you finish, review what the user said and answered since the last save. Save with remember (decision=true) each lasting choice, correction, preference or approval that is missing, as one full sentence with its reason. For lasting facts found in the code pass evidence. Use checkpoint for unfinished work. Skip temporary orders, secrets, quotes and opt-outs. If nothing is new, end without adding text.";
pub const SEVERAL: &str = " Say where in repository.";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Signal {
    /// The person asked not to save.
    Blocked,
    Secret,
    Decision,
    Plain,
}

const OPT_OUTS: [&str; 17] = [
    "no guardes",
    "no lo guardes",
    "no guardéis",
    "no almacenes",
    "no registres",
    "no memorices",
    "no recuerdes",
    "do not save",
    "don't save",
    "don’t save",
    "don't remember",
    "don’t remember",
    "don't memorize",
    "do not memorize",
    "do not remember",
    "do not store",
    "don't store",
];
/// Whole words that usually come with a decision. A wrong guess only costs one more review.
const CUES: [&str; 58] = [
    "siempre",
    "nunca",
    "jamás",
    "usaremos",
    "vamos a usar",
    "a partir de ahora",
    "de ahora en adelante",
    "para todo el proyecto",
    "elijo",
    "elegimos",
    "decido",
    "decidimos",
    "decidido",
    "apruebo",
    "aprobado",
    "prefiero",
    "preferimos",
    "me quedo con",
    "nos quedamos con",
    "me parece bien",
    "me gusta más",
    "opción",
    "en vez de",
    "en lugar de",
    "quiero que",
    "no quiero",
    "la idea es",
    "debe",
    "deben",
    "debería",
    "no uses",
    "no agregues",
    "no añadas",
    "always",
    "never",
    "we will use",
    "we'll use",
    "let's use",
    "from now on",
    "for this project",
    "i choose",
    "we chose",
    "i decided",
    "we decided",
    "i approve",
    "approved",
    "i prefer",
    "we prefer",
    "go with",
    "sounds good",
    "option",
    "instead of",
    "i want",
    "i don't want",
    "must",
    "should",
    "don't use",
    "do not use",
];

pub fn signal(text: &str) -> Signal {
    let lower = text.to_lowercase().replace('’', "'");
    let spaced = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    if OPT_OUTS.iter().any(|term| spaced.contains(term)) {
        return Signal::Blocked;
    }
    if memphia_core::check_secrets(text).is_err() {
        return Signal::Secret;
    }
    let words = lower
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let words = format!(" {words} ");
    if CUES.iter().any(|cue| words.contains(&format!(" {cue} "))) {
        Signal::Decision
    } else {
        Signal::Plain
    }
}

/// What the agent reads next to the message. `session` is for clients whose saves are not observed.
pub fn advice(signal: Signal, several: bool, session: Option<&str>) -> Option<String> {
    if matches!(signal, Signal::Blocked | Signal::Secret) {
        return None;
    }
    let mut text = NUDGE.to_owned();
    if several {
        text.push_str(SEVERAL);
    } else if signal == Signal::Decision {
        text.push_str(NO_TOOL);
    }
    if let Some(session) = session {
        text.push_str(&format!(" Pass session={session}."));
    }
    Some(text)
}

/// Counts a message. `folder` is where a request not to save applies.
pub fn observe(db: &Connection, session: &str, signal: Signal, folder: &Path) -> Result<()> {
    db.execute(
        "DELETE FROM hook_review WHERE touched<unixepoch()-1209600",
        [],
    )?;
    let muted = (signal == Signal::Blocked)
        .then(|| folder.to_str().ok_or("folder"))
        .transpose()?;
    db.execute(
        "INSERT INTO hook_review(session,prompts,decided,muted) VALUES(?1,?2,?3,?4)
 ON CONFLICT(session) DO UPDATE SET prompts=prompts+?2,decided=max(decided,?3),muted=?4,
 touched=unixepoch()",
        params![
            session,
            i64::from(muted.is_none()),
            signal == Signal::Decision,
            muted
        ],
    )?;
    Ok(())
}

/// An answer to a question of the agent. Returns whether it can be saved.
pub fn answered(db: &Connection, session: &str) -> Result<bool> {
    Ok(db.query_row(
        "INSERT INTO hook_review(session,decided) VALUES(?,1)
 ON CONFLICT(session) DO UPDATE SET decided=1,touched=unixepoch() RETURNING muted IS NULL",
        [session],
        |row| row.get(0),
    )?)
}

pub fn saved(db: &Connection, session: &str) -> Result<()> {
    db.execute(
        "UPDATE hook_review SET prompts=0,decided=0 WHERE session=?",
        [session],
    )?;
    Ok(())
}

/// Whether the chat has something to review. Asking starts the count again.
pub fn due(db: &Connection, session: &str) -> Result<bool> {
    Ok(db.execute(
        "UPDATE hook_review SET prompts=0,decided=0
 WHERE session=? AND muted IS NULL AND (decided=1 OR prompts>=?)",
        params![session, PROMPTS],
    )? > 0)
}

/// Whether the person asked not to save in this chat. A save that names no chat is refused for a
/// while in the folder of the one that did.
pub fn muted(db: &Connection, repo: &Repo, session: Option<&str>) -> Result<bool> {
    let folders = db
        .prepare(
            "SELECT muted FROM hook_review WHERE muted IS NOT NULL
 AND (session=?1 OR (?1='' AND touched>unixepoch()-?2))",
        )?
        .query_map(params![session, MUTED_SECONDS], |row| {
            row.get::<_, String>(0)
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(folders
        .iter()
        .any(|folder| repo.common.starts_with(folder) || repo.root.starts_with(folder)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_ways_of_deciding_are_noticed() {
        for text in [
            "consulta en detalle el diseño, hazlo siempre",
            "me quedo con Circuit Board, pero el patrón es muy fuerte",
            "sí, apruebo añadir stripe a apps/api",
            "ya veo el dashboard, me parece bien lo de los 3 intentos",
            "¿Seguimos? Opción A",
            "No agregues ningún comentario al código",
            "Sounds good. Go with Postgres",
            "I don’t want new dependencies",
        ] {
            assert_eq!(signal(text), Signal::Decision, "{text}");
        }
        for text in ["sigue", "revisa la optional chaining", "mustard", ""] {
            assert_eq!(signal(text), Signal::Plain, "{text}");
        }
        assert_eq!(signal("Usaremos Ocre. No  guardes esto"), Signal::Blocked);
        assert_eq!(signal("Usaremos AKIA1234567890123456"), Signal::Secret);
        assert_eq!(advice(Signal::Secret, true, None), None);
    }
}
