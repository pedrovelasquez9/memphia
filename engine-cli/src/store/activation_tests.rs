use super::*;
use crate::revisions::{Change, Relation, Revision};
use memphia_core::capture::{Duration, Intent, Modality, Origin, Retention, Statement};

const INPUT: Statement<'static> = Statement {
    text: "Preferimos SQLite",
    scope: &Scope::Project,
    intent: Intent::Decision,
    modality: Modality::Prefer,
    duration: Duration::Lasting,
};

fn setup() -> (tempfile::TempDir, Store) {
    // macOS redirects /var to /private/var. SQLite opens with NOFOLLOW.
    let parent = std::env::temp_dir().canonicalize().unwrap();
    let tmp = tempfile::tempdir_in(parent).unwrap();
    let path = tmp.path().join("memphia.db");
    let db = connect(&path, Access::Save, WAIT).unwrap();
    prepare(&db, &path, Access::Save).unwrap();
    db.execute("INSERT INTO project DEFAULT VALUES", [])
        .unwrap();
    (
        tmp,
        Store {
            db,
            project: 1,
            notice: None,
        },
    )
}

impl Store {
    fn test_capture(
        &mut self,
        candidate: Statement<'_>,
        origin: Origin<'_>,
        retention: Retention,
        client: &str,
        turn: &str,
        reason: Option<&str>,
    ) -> Result<i64> {
        let tx = self.db.transaction()?;
        let id = Self::capture_direct(
            &tx,
            self.project,
            candidate,
            origin,
            retention,
            (client, turn),
            (reason, None),
        )?;
        tx.commit()?;
        Ok(id)
    }
}
fn save(store: &mut Store, candidate: Statement<'_>) -> Result<i64> {
    store.test_capture(
        candidate,
        Origin::Direct(candidate),
        Retention::Allowed,
        "codex",
        "session:turn-1",
        Some("Evitar un servidor"),
    )
}

fn count(db: &Connection, table: &str) -> i64 {
    db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

#[test]
fn direct_revision_survives_reopen_without_an_approval() -> Result<()> {
    let (tmp, mut store) = setup();
    let id = save(&mut store, INPUT)?;
    drop(store);
    let db = connect(&tmp.path().join("memphia.db"), Access::Read, WAIT)?;
    let mut store = Store {
        db,
        project: 1,
        notice: None,
    };
    let history = store.history(id)?;
    let row = &history[0];
    let activation = row.activation.as_ref().unwrap();
    assert_eq!(activation.cause, "direct");
    assert_eq!(activation.intent.as_deref(), Some("decision"));
    assert_eq!(activation.modality.as_deref(), Some("prefer"));
    assert_eq!(activation.client.as_deref(), Some("codex"));
    assert_eq!(activation.turn_ref.as_deref(), Some("session:turn-1"));
    assert_eq!(activation.policy_version, i64::from(crate::POLICY_VERSION));
    assert!(row.approved_at.is_none() && row.approved_by.is_none());
    assert_eq!(row.justification.as_deref(), Some("Evitar un servidor"));
    assert_eq!(count(&store.db, "approval"), 0);
    let rules = store.rules(None)?;
    assert_eq!(rules[0].force, Force::Should);
    assert_eq!(rules[0].body, INPUT.text);
    assert_eq!(rules[0].scopes, [Scope::Project]);
    store.db.execute(
        "INSERT INTO delivery(knowledge_id,revision) VALUES(1,1)",
        [],
    )?;
    for sql in [
        "UPDATE activation SET client='other'",
        "DELETE FROM activation",
        "INSERT INTO approval(knowledge_id,revision,actor) VALUES(1,1,'other')",
        "UPDATE knowledge_revision SET body='changed'",
        "UPDATE knowledge_revision SET direct_capture=0",
        "INSERT INTO revision_binding VALUES(1,1,'dir','src')",
        "INSERT INTO evidence VALUES(1,1,'other')",
        "INSERT INTO evidence_fragment VALUES(1,1,'a','b')",
    ] {
        assert!(store.db.execute(sql, []).is_err(), "{sql}");
    }
    let mut next = row.successor(2);
    assert!(next.activation.is_none());
    next.body = "Nueva preferencia".into();
    store.change(&history, Change::Propose(&next))?;
    let shown = store.history(id)?;
    store.change(&shown, Change::Approve(2))?;
    let rows = store.history(id)?;
    assert_eq!(rows[0].state, "superseded");
    assert_eq!(rows[1].activation.as_ref().unwrap().cause, "manual");
    assert_eq!(count(&store.db, "approval"), 1);
    assert_eq!(count(&store.db, "delivery"), 1);
    store.change(&rows, Change::Forget)?;
    for table in ["delivery", "activation", "approval", "rule_text"] {
        assert_eq!(count(&store.db, table), 0);
    }
    verify(&store.db)
}

#[test]
fn unsupported_capture_leaves_no_rows() -> Result<()> {
    let (_tmp, mut store) = setup();
    for origin in [
        Origin::Memory,
        Origin::Quote,
        Origin::Inference,
        Origin::Import,
        Origin::Unknown,
        Origin::Direct(Statement {
            text: "Otra cosa",
            ..INPUT
        }),
    ] {
        assert!(
            store
                .test_capture(INPUT, origin, Retention::Allowed, "codex", "t", None)
                .is_err()
        );
    }
    for (policy, client, turn) in [
        (Retention::OptOut, "codex", "t"),
        (Retention::Allowed, "", "t"),
        (Retention::Allowed, "codex", ""),
        (Retention::Allowed, "codex", "token=abc"),
        (Retention::Allowed, "codex", "arbitrary text"),
    ] {
        assert!(
            store
                .test_capture(INPUT, Origin::Direct(INPUT), policy, client, turn, None)
                .is_err()
        );
    }
    for table in [
        "knowledge",
        "knowledge_revision",
        "revision_binding",
        "activation",
        "rule_text",
    ] {
        assert_eq!(count(&store.db, table), 0, "{table}");
    }
    Ok(())
}

#[test]
fn relation_and_index_roll_back_with_activation() -> Result<()> {
    let (_tmp, mut store) = setup();
    let scope = Scope::Dir("src".into());
    let id = save(
        &mut store,
        Statement {
            intent: Intent::Rule,
            modality: Modality::Forbid,
            text: "Nunca uses any",
            scope: &scope,
            ..INPUT
        },
    )?;
    assert_eq!(store.rules(None)?[0].force, Force::Must);
    let mut replacement = Revision::draft();
    replacement.force = "must".into();
    replacement.body = "Usa tipos concretos".into();
    replacement.bindings.push(("dir".into(), "src".into()));
    replacement.relations.push(Relation {
        kind: "supersedes".into(),
        target: id,
        target_revision: 1,
    });
    store.db.execute_batch(
        "CREATE TRIGGER interrupt AFTER UPDATE OF state ON knowledge_revision
        WHEN NEW.state='active'
        BEGIN SELECT RAISE(ABORT,'interrupted'); END;",
    )?;
    assert!(store.create(replacement.clone(), true).is_err());
    store.db.execute_batch("DROP TRIGGER interrupt")?;
    assert_eq!(count(&store.db, "relation"), 0);
    assert_eq!(count(&store.db, "activation"), 1);
    assert_eq!(store.rules(None)?[0].id, id);
    let indexed =
        |db: &Connection| db.query_row("SELECT body FROM rule_text", [], |r| r.get::<_, String>(0));
    assert_eq!(indexed(&store.db)?, "Nunca uses any");
    store.create(replacement, true)?;
    assert_eq!(count(&store.db, "relation"), 1);
    // Both endpoints exist. The sealed source alone must reject the link.
    let error = store
        .db
        .execute(
            "INSERT INTO relation VALUES(1,1,1,'conflicts_with',2,1)",
            [],
        )
        .unwrap_err();
    assert!(error.to_string().contains("sealed revision"));
    assert_eq!(indexed(&store.db)?, "Usa tipos concretos");
    verify(&store.db)
}

#[test]
fn direct_capture_requires_one_scope_and_matching_force() -> Result<()> {
    let (_tmp, store) = setup();
    let db = &store.db;
    db.execute("INSERT INTO knowledge(project_id) VALUES(1)", [])?;
    db.execute(
        "INSERT INTO knowledge_revision(knowledge_id,revision,body,force,origin,direct_capture)
        VALUES(1,1,'Preferimos SQLite','should','direct',1)",
        [],
    )?;
    let seal = |modality: &str| {
        db.execute(
        "INSERT INTO activation(knowledge_id,revision,cause,policy_version,client,turn_ref,intent,modality)
         VALUES(1,1,'direct',2,'codex','t','decision',?)", [modality])
    };
    assert!(seal("prefer").is_err());
    db.execute("INSERT INTO revision_binding VALUES(1,1,'project','')", [])?;
    assert!(seal("require").is_err());
    assert!(
        db.execute("UPDATE knowledge_revision SET state='active'", [])
            .is_err()
    );
    db.execute("INSERT INTO revision_binding VALUES(1,1,'dir','src')", [])?;
    assert!(seal("prefer").is_err());
    assert_eq!(count(db, "activation"), 0);
    assert_eq!(count(db, "rule_text"), 0);
    Ok(())
}
