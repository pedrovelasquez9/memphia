mod common;
use common::*;
use rusqlite::Connection;
use serde_json::json;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
};

fn setup() -> Lab {
    let lab = Lab::new();
    lab.json(&["init"]);
    lab.add(BODY);
    lab
}

fn populated_v8() -> Lab {
    let lab = Lab::new();
    fs::write(lab.repo.join("notes"), "literal").unwrap();
    fs::create_dir(lab.temp.path().join("data")).unwrap();
    let db = lab.db();
    for sql in [
        "PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL;",
        include_str!("../migrations/0001.sql"),
        include_str!("../migrations/0002.sql"),
        include_str!("../migrations/0003.sql"),
        include_str!("../migrations/0004.sql"),
        include_str!("../migrations/0005.sql"),
        include_str!("../migrations/0006.sql"),
        include_str!("../migrations/text_index.sql"),
        include_str!("../migrations/0007.sql"),
        include_str!("../migrations/0008.sql"),
        "INSERT INTO project DEFAULT VALUES;
         INSERT INTO knowledge VALUES(1,1),(2,1);
         INSERT INTO knowledge_revision(knowledge_id,revision,force,body,origin) VALUES
          (1,1,'must','Anterior','cli'),(2,1,'should','Vigente','cli'),(2,2,'must','Pendiente','direct');
         INSERT INTO revision_binding VALUES(1,1,'project',''),(2,1,'dir','src'),(2,2,'project','');
         INSERT INTO evidence VALUES(2,1,'manual');
         INSERT INTO evidence_fragment VALUES(2,1,'notes','literal');
         INSERT INTO relation VALUES(1,2,1,'supersedes',1,1);
         INSERT INTO approval(knowledge_id,revision,actor) VALUES(1,1,'A'),(2,1,'B');
         UPDATE knowledge_revision SET state='active' WHERE revision=1;
         UPDATE knowledge_revision SET state='superseded' WHERE knowledge_id=1;
         INSERT INTO hook_epoch(project_id,tree,session) VALUES(1,'tree','session');
         INSERT INTO hook_event(epoch,agent,name) VALUES(1,'agent','SessionStart');
         INSERT INTO delivery VALUES(42,1,1,1,'current');
         INSERT INTO hook_last VALUES(1,'agent',1,42);
         INSERT INTO work_state(project_id,tree,task,version,updated_at,expires_at,ttl_days,author,progress,fingerprints)
          VALUES(1,'tree','demo',3,1,2,90,'A','{}','{}');
         INSERT INTO memory(project_id,scope,path,body,author,origin,expires_at)
          VALUES(1,'project','','Pista','B','cli',9223372036854775807);
         INSERT INTO memory_fragment VALUES(1,'notes','literal');
         INSERT INTO hook_memory VALUES(1,'agent',1);",
    ] {
        db.execute_batch(sql).unwrap();
    }
    let common = lab.repo.join(".git").canonicalize().unwrap();
    let project_id = "0123456789abcdef".repeat(2);
    fs::write(common.join("memphia-id"), &project_id).unwrap();
    db.execute(
        "INSERT INTO project_location VALUES(?,?,1)",
        [common.to_str().unwrap(), project_id.as_str()],
    )
    .unwrap();
    lab
}

fn snapshot(db: &Connection) -> Vec<Vec<Vec<rusqlite::types::Value>>> {
    assert_eq!(
        db.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "ok"
    );
    assert!(
        !db.prepare("PRAGMA foreign_key_check")
            .unwrap()
            .exists([])
            .unwrap()
    );
    [
        "project",
        "project_location",
        "knowledge",
        "knowledge_revision",
        "approval",
        "revision_binding",
        "evidence",
        "evidence_fragment",
        "relation",
        "delivery",
        "hook_last",
        "hook_epoch",
        "hook_event",
        "work_state",
        "memory",
        "memory_fragment",
        "hook_memory",
        "rule_text",
        "memory_text",
    ]
    .iter()
    .map(|table| {
        let fields = match *table {
            "knowledge_revision" => {
                "knowledge_id,revision,base,force,body,justification,origin,state,author,kind"
            }
            "rule_text" | "memory_text" => "rowid,body",
            "work_state" => "project_id,tree,task,version,author,updated_at,expires_at,ttl_days,base_commit,progress,fingerprints",
            _ => "*",
        };
        let mut stmt = db
            .prepare(&format!("SELECT {fields} FROM {table} ORDER BY rowid"))
            .unwrap();
        let columns = stmt.column_count();
        stmt.query_map([], |row| (0..columns).map(|i| row.get(i)).collect())
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    })
    .collect()
}

#[test]
fn concurrent_upgrade_preserves_rows_and_copies_v8_once() {
    let lab = populated_v8();
    let before = snapshot(&lab.db());
    lab.run(&["recall"], "", 1);
    let mut first = lab
        .command(&["init"])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    lab.json(&["init"]);
    assert!(first.wait().unwrap().success());
    let db = lab.db();
    assert_eq!(snapshot(&db), before);
    assert!(
        db.prepare("SELECT 1 FROM work_state WHERE branch_ref IS NULL")
            .unwrap()
            .exists([])
            .unwrap()
    );
    let backups: Vec<_> = fs::read_dir(lab.temp.path().join("data"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("memphia-v8-"))
        .collect();
    assert_eq!(backups.len(), 1);
    let backup = Connection::open(backups[0].path()).unwrap();
    assert_eq!(snapshot(&backup), before);
    assert_eq!(
        backup
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        8
    );
    let history = lab.json(&["history", "--id", "2"]);
    assert_eq!(history[0]["activation"]["cause"], "manual");
    assert_eq!(
        history[0]["activation"]["activated_at"],
        history[0]["approved_at"]
    );
    assert_eq!(history[1]["state"], "proposal");
    assert!(history[1]["activation"].is_null());
    assert_eq!(
        lab.json(&["resolve", "--path", FILE])["items"][0]["body"],
        "Vigente"
    );
    db.execute_batch("PRAGMA foreign_keys=ON").unwrap();
    for sql in [
        "UPDATE knowledge_revision SET state='active' WHERE revision=2",
        "INSERT INTO activation(knowledge_id,revision,cause,policy_version) VALUES(2,2,'manual',2)",
        "INSERT INTO activation(knowledge_id,revision,cause,policy_version,client,turn_ref,intent,modality)
          VALUES(2,2,'direct',2,'codex','t','rule','require')",
        "INSERT INTO delivery(knowledge_id,revision) VALUES(2,2)",
    ] {
        assert!(db.execute(sql, []).is_err(),"{sql}");
    }
    db.execute("DELETE FROM delivery WHERE id=42", []).unwrap();
    let cleared: bool = db
        .query_row("SELECT delivery_id IS NULL FROM hook_last", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert!(cleared);
}

#[test]
fn interrupted_upgrade_rolls_back_ddl_and_can_retry() {
    let lab = populated_v8();
    let db = lab.db();
    let before = snapshot(&db);
    // Force a late DDL failure after the activation rows and triggers are in place.
    db.execute_batch("CREATE TABLE last_v9(blocker)").unwrap();
    lab.run(&["init"], "", 1);
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        8
    );
    assert!(db.prepare("SELECT * FROM activation").is_err());
    assert_eq!(snapshot(&db), before);
    db.execute_batch("DROP TABLE last_v9").unwrap();
    lab.json(&["init"]);
    assert_eq!(snapshot(&db), before);
}
fn pending(lab: &Lab, n: &str) -> Child {
    let mut child = Command::new(env!("CARGO_BIN_EXE_memphia"))
        .args(["review", "--id", "1", "--revision", n])
        .current_dir(&lab.repo)
        .env("MEMPHIA_HOME", lab.temp.path().join("data"))
        .env("LC_ALL", "es_ES.UTF-8")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut text = vec![];
    BufReader::new(child.stdout.as_mut().unwrap())
        .read_until(b'>', &mut text)
        .unwrap();
    assert!(String::from_utf8_lossy(&text).contains("APROBAR"));
    child
}

#[test]
fn revisions_acceptance() {
    let lab = setup();
    let outside = ["resolve", "--path", "src/payments/p.ts"];
    let bind = ["bind", "--id", "1", "--project"];
    assert_eq!(lab.json(&bind)["revision"], 2);
    assert_eq!(lab.json(&outside)["items"], json!([]));
    let review = lab.json(&["review", "--id", "1"]);
    assert_eq!(review["base"]["bindings"], json!([["dir", "src/forms"]]));
    assert_eq!(review["proposal"]["bindings"], json!([["project", ""]]));
    lab.run(&["review", "--id", "1", "--revision", "2"], "RECHAZAR\n", 0);
    assert_eq!(
        lab.json(&["resolve", "--path", FILE])["items"][0]["revision"],
        1
    );
    assert_eq!(lab.json(&bind)["revision"], 3);
    assert_eq!(lab.json(&outside)["items"], json!([]));
    lab.run(&["review", "--id", "1"], "APROBAR\n", 0);
    assert_eq!(lab.json(&outside)["items"][0]["revision"], 3);
    assert_eq!(
        lab.json(&["explain", "--path", FILE, "--id", "1"])["revision"],
        3
    );
    let h = lab.json(&["history", "--id", "1"]);
    assert_eq!(h[0]["state"], "superseded");
    assert_eq!(h[1]["state"], "rejected");
    assert_eq!(h[2]["state"], "active");
    assert_eq!(h[2]["base"], 1);
}

#[test]
fn race_one_winner() {
    let lab = setup();
    for body in ["dos", "tres"] {
        lab.json(&["record", "--revise", "1", body]);
    }
    let mut a = pending(&lab, "2");
    let mut b = pending(&lab, "3");
    for c in [&mut a, &mut b] {
        c.stdin.take().unwrap().write_all(b"APROBAR\n").unwrap();
    }
    let mut results = [a.wait_with_output().unwrap(), b.wait_with_output().unwrap()];
    results.sort_by_key(|o| o.status.code());
    assert!(results[0].status.success(), "{results:?}");
    assert_eq!(results[1].status.code(), Some(1));
    assert!(String::from_utf8_lossy(&results[1].stderr).contains("revision_conflict"));
    let diff = String::from_utf8_lossy(&results[1].stdout);
    assert!(diff.contains("dos") && diff.contains("tres"));
    let h = lab.json(&["history", "--id", "1"]);
    assert_eq!(
        h.as_array()
            .unwrap()
            .iter()
            .filter(|r| r["state"] == "active")
            .count(),
        1
    );
    assert_eq!(
        lab.db()
            .query_row("SELECT count(*) FROM approval", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
}

#[test]
fn edit_and_recheck() {
    let lab = setup();
    lab.json(&[
        "record",
        "--revise",
        "1",
        "--evidence",
        "tabla A",
        "--force",
        "should",
        "dos",
    ]);
    let mut c = pending(&lab, "2");
    lab.db()
        .execute("INSERT INTO revision_binding VALUES(1,2,'project','')", [])
        .unwrap();
    c.stdin.take().unwrap().write_all(b"APROBAR\n").unwrap();
    let o = c.wait_with_output().unwrap();
    assert!(String::from_utf8_lossy(&o.stderr).contains("revision_conflict"));
    lab.run(&["review", "--id", "1"], "EDITAR\ntres\n", 0);
    let h = lab.json(&["history", "--id", "1"]);
    assert_eq!(h[1]["state"], "superseded");
    assert_eq!(h[2]["body"], "tres");
    assert_eq!(h[2]["evidence"], "tabla A");
    assert_eq!(h[2]["force"], "should");
    assert_eq!(h[2]["bindings"].as_array().unwrap().len(), 2);
    assert_eq!(
        lab.json(&["resolve", "--path", FILE])["items"][0]["body"],
        BODY
    );
    lab.run(&["review", "--id", "1"], "APROBAR\n", 0);
    assert_eq!(
        lab.json(&["resolve", "--path", FILE])["items"][0]["body"],
        "tres"
    );
}

#[test]
fn relations_and_forget() {
    let lab = setup();
    lab.add("Segunda");
    lab.run(&["record", "--revise", "1", "--supersedes", "1"], "", 1);
    lab.json(&[
        "record",
        "--revise",
        "2",
        "--conflicts-with",
        "1",
        "--evidence",
        "manual",
    ]);
    let err = lab.run(&["review", "--id", "2"], "APROBAR\n", 1);
    assert!(String::from_utf8_lossy(&err.stderr).contains("declared_conflict"));
    assert_eq!(
        lab.json(&["resolve", "--path", FILE])["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    lab.json(&[
        "record",
        "--revise",
        "2",
        "--supersedes",
        "1",
        "--evidence",
        "otra",
    ]);
    lab.run(&["review", "--id", "2", "--revision", "3"], "APROBAR\n", 0);
    assert_eq!(
        lab.json(&["history", "--id", "1"])[0]["state"],
        "superseded"
    );
    let db = lab.db();
    db.execute_batch("PRAGMA foreign_keys=ON").unwrap();
    for sql in [
        "INSERT INTO delivery(knowledge_id,revision) VALUES(2,99)",
        "INSERT INTO delivery(knowledge_id,revision) VALUES(2,2)",
        "UPDATE evidence SET declaration='x'",
        "DELETE FROM relation",
        "UPDATE knowledge_revision SET body='x'",
        "UPDATE knowledge_revision SET state='active' WHERE knowledge_id=2 AND revision=2",
    ] {
        assert!(db.execute(sql, []).is_err(), "{sql}");
    }
    db.execute(
        "INSERT INTO delivery(knowledge_id,revision) VALUES(2,3)",
        [],
    )
    .unwrap();
    lab.run(&["forget", "--id", "2"], "OLVIDAR 1\n", 0);
    assert_eq!(lab.json(&["history", "--id", "2"])[2]["state"], "active");
    lab.run(&["forget", "--id", "2"], "OLVIDAR 2\n", 0);
    lab.run(&["history", "--id", "2"], "", 1);
    for table in [
        "knowledge_revision",
        "revision_binding",
        "approval",
        "delivery",
        "relation",
        "evidence",
    ] {
        assert_eq!(
            db.query_row(
                &format!("SELECT count(*) FROM {table} WHERE knowledge_id=2"),
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            0
        );
    }
    assert!(
        !db.prepare("PRAGMA foreign_key_check")
            .unwrap()
            .exists([])
            .unwrap()
    );
}

#[test]
fn other_project() {
    let mut lab = setup();
    git(lab.temp.path(), &["init", "other"]);
    lab.repo = lab.temp.path().join("other");
    lab.json(&["init"]);
    lab.add("otra");
    for cmd in ["review", "history", "forget"] {
        lab.run(&[cmd, "--id", "1"], "", 1);
    }
    lab.run(&["record", "--revise", "2", "--conflicts-with", "1"], "", 1);
    let db = lab.db();
    db.execute_batch("PRAGMA foreign_keys=ON; INSERT INTO knowledge_revision(knowledge_id,revision,kind,force,body) VALUES(2,2,'constraint','must','x')").unwrap();
    assert!(
        db.execute("INSERT INTO relation VALUES(2,2,2,'supersedes',1,1)", [])
            .is_err()
    );
}

#[test]
fn migration() {
    let lab = Lab::new();
    let home = lab.temp.path().join("data");
    fs::create_dir(&home).unwrap();
    let db = lab.db();
    db.execute_batch(include_str!("../migrations/0001.sql"))
        .unwrap();
    db.execute("INSERT INTO project DEFAULT VALUES", [])
        .unwrap();
    db.execute(
        "INSERT INTO project_location VALUES(?,1)",
        [lab.repo
            .join(".git")
            .canonicalize()
            .unwrap()
            .to_str()
            .unwrap()],
    )
    .unwrap();
    db.execute_batch("INSERT INTO knowledge VALUES(1,1);
 INSERT INTO knowledge_revision(knowledge_id,revision,kind,force,body) VALUES(1,1,'constraint','must','Solo modificar selected.');
 INSERT INTO revision_binding VALUES(1,1,'dir','src/forms');
 INSERT INTO approval(knowledge_id,revision,actor) VALUES(1,1,'test');
 UPDATE knowledge_revision SET state='active';").unwrap();

    lab.db().execute_batch("INSERT INTO knowledge VALUES(2,1); INSERT INTO knowledge_revision(knowledge_id,revision,kind,force,body) VALUES(2,1,'constraint','should','pendiente'); INSERT INTO revision_binding VALUES(2,1,'project','');").unwrap();
    lab.run(&["resolve", "--path", FILE], "", 1);
    assert_eq!(lab.json(&["init"])["project_id"], 1);
    lab.json(&["init"]);
    assert_eq!(lab.json(&["history", "--id", "2"])[0]["state"], "proposal");
    let items = lab.json(&["resolve", "--path", FILE]);
    assert_eq!(
        items["items"],
        json!([{"id":1,"revision":1,"kind":"constraint","body":BODY,"force":"must","validity":"not_checkable"}])
    );
    let copies: Vec<_> = fs::read_dir(home)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|s| s == "bak"))
        .collect();
    assert_eq!(copies.len(), 1);
    let saved = Connection::open(&copies[0]).unwrap();
    assert_eq!(
        saved
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        saved
            .query_row("SELECT count(*) FROM knowledge_revision", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        2
    );
    lab.run(&["review", "--id", "2"], "APROBAR\n", 0);
}

#[test]
fn cycles_and_incoming_cleanup() {
    let lab = setup();
    lab.add("Segunda");
    lab.add("Tercera");
    for (a, b) in [("1", "2"), ("2", "3")] {
        lab.json(&["record", "--revise", a, "--supersedes", b]);
    }
    let err = lab.run(&["record", "--revise", "3", "--supersedes", "1"], "", 1);
    assert!(String::from_utf8_lossy(&err.stderr).contains("replacement_cycle"));
    lab.run(&["review", "--id", "1"], "APROBAR\n", 0);
    lab.run(&["forget", "--id", "2"], "OLVIDAR 2\n", 0);
    assert_eq!(
        lab.db()
            .query_row("SELECT count(*) FROM relation", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert_eq!(lab.json(&["history", "--id", "1"])[1]["state"], "active");
}

#[test]
fn activation_rollback_and_stale_target() {
    let lab = setup();
    lab.add("Segunda");
    lab.json(&["record", "--revise", "1", "--supersedes", "2", "nueva"]);
    let db = lab.db();
    db.execute_batch(
        "CREATE TRIGGER interrupt BEFORE UPDATE OF state ON knowledge_revision
 WHEN NEW.state='active' BEGIN SELECT RAISE(ABORT,'fallo'); END;",
    )
    .unwrap();
    lab.run(&["review", "--id", "1"], "APROBAR\n", 1);
    let h = lab.json(&["history", "--id", "1"]);
    assert_eq!(h[0]["state"], "active");
    assert!(h[1]["approved_by"].is_null());
    assert_eq!(lab.json(&["history", "--id", "2"])[0]["state"], "active");
    db.execute_batch("DROP TRIGGER interrupt").unwrap();
    lab.json(&["record", "--revise", "2", "otra"]);
    lab.run(&["review", "--id", "2"], "APROBAR\n", 0);
    let err = lab.run(&["review", "--id", "1"], "APROBAR\n", 1);
    assert!(String::from_utf8_lossy(&err.stderr).contains("revision_conflict"));
    assert!(String::from_utf8_lossy(&err.stdout).contains("otra"));
    assert_eq!(
        lab.json(&["resolve", "--path", FILE])["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn missing_scope_and_initial_proposal() {
    let lab = Lab::new();
    lab.json(&["init"]);
    let cmd = ["record", "--kind", "constraint", "--force", "must"];
    lab.run(&[&cmd[..], &["texto"]].concat(), "", 2);
    lab.run(&["bind", "--id", "1"], "", 2);
    lab.json(&[&cmd[..], &["--project", "texto"]].concat());
    lab.run(&["review", "--id", "1"], "EDITAR\nmodificada\n", 0);
    assert_eq!(lab.json(&["resolve", "--path", FILE])["items"], json!([]));
    lab.run(&["review", "--id", "1"], "APROBAR\n", 0);
    assert_eq!(
        lab.json(&["resolve", "--path", FILE])["items"][0]["revision"],
        2
    );
}
