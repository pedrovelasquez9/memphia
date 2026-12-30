mod common;
use common::*;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

const NOTES: &str = include_str!("fixtures/forms-21.json");
const SAVE: &[&str] = &["checkpoint", "--task", "forms-21", "--stdin", "--json"];
const RESUME: &[&str] = &["resume", "--task", "forms-21"];
fn setup() -> Lab {
    let lab = Lab::new();
    lab.json(&["init"]);
    fs::create_dir_all(lab.repo.join("src/forms")).unwrap();
    fs::write(lab.repo.join(FILE), "v1").unwrap();
    fs::write(lab.repo.join("src/forms/legacy.ts"), "legacy").unwrap();
    lab
}
fn commit(lab: &Lab) {
    git(
        &lab.repo,
        &[
            "-c",
            "user.name=MEMPHIA",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--allow-empty",
            "-m",
            "base",
        ],
    );
}
fn save(lab: &Lab, extra: &[&str]) -> Value {
    let o = lab.run(&[SAVE, extra].concat(), NOTES, 0);
    serde_json::from_slice::<Value>(&o.stdout).unwrap()["result"].clone()
}
fn error(lab: &Lab, args: &[&str], input: &str, code: &str) {
    let o = lab.run(&[args, &["--json"]].concat(), input, 1);
    let value: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(value["result"].is_null());
    assert_eq!(value["warnings"][0], code);
    assert!(!String::from_utf8_lossy(&o.stderr).contains("selected"));
}

#[test]
fn full_refs_are_distinct_and_detached_requires_an_id() {
    let lab = setup();
    commit(&lab);
    lab.json(&[
        "checkpoint",
        "--task",
        "feature-forms",
        "--objective",
        "legacy",
    ]);
    let prefix = "a".repeat(100);
    let branches = [
        "feature/forms",
        "feature-forms",
        &format!("{prefix}x"),
        &format!("{prefix}y"),
    ];
    let mut ids = std::collections::BTreeSet::new();
    for branch in branches {
        git(&lab.repo, &["checkout", "-b", branch]);
        error(&lab, &["resume"], "", "task_not_found");
        let saved = lab.json(&["checkpoint", "--objective", branch]);
        assert!(ids.insert(saved["task"].as_str().unwrap().to_string()));
    }
    for branch in branches {
        git(&lab.repo, &["checkout", branch]);
        assert_eq!(lab.json(&["resume"])["objective"], branch);
    }
    git(&lab.repo, &["checkout", "--detach"]);
    error(
        &lab,
        &["checkpoint", "--objective", "lost"],
        "",
        "detached_head_use_task",
    );
    error(&lab, &["resume"], "", "detached_head_use_task");
    assert_eq!(
        lab.json(&["resume", "--task", "feature-forms"])["objective"],
        "legacy"
    );
    lab.json(&[
        "checkpoint",
        "--task",
        "detached-id",
        "--objective",
        "detached",
    ]);
    assert_eq!(
        lab.json(&["resume", "--task", "detached-id"])["objective"],
        "detached"
    );
}

#[test]
fn tasks_acceptance() {
    let lab = setup();
    lab.add(BODY);
    git(&lab.repo, &["add", "src"]);
    commit(&lab);
    let saved = save(&lab, &[]);
    assert_eq!(saved["version"], 1);
    assert_eq!(
        saved["expires_at"].as_i64().unwrap() - saved["updated_at"].as_i64().unwrap(),
        90 * 86400
    );
    assert!(saved["base_commit"].is_string() && saved["author"].is_string());
    let before = lab.json(RESUME);
    assert_eq!(before["status"], "pending_verification");
    assert_eq!(before["commit_changed"], false);
    assert_eq!(before["path_changes"], json!({}));
    fs::write(lab.repo.join("other"), "ignored").unwrap();
    assert_eq!(before, lab.json(RESUME));
    fs::write(lab.repo.join(FILE), "v2").unwrap();
    fs::write(lab.repo.join("src/forms/new.ts"), "new").unwrap();
    fs::remove_file(lab.repo.join("src/forms/legacy.ts")).unwrap();
    let resumed = lab.json(RESUME);
    assert_eq!(resumed["commit_changed"], false);
    assert_eq!(
        resumed["path_changes"],
        json!({"src/forms/product.ts":"modified","src/forms/new.ts":"created","src/forms/legacy.ts":"deleted"})
    );
    let notes: Value = serde_json::from_str(NOTES).unwrap();
    for field in [
        "objective",
        "progress",
        "pending",
        "blockers",
        "discarded",
        "checks",
    ] {
        assert_eq!(resumed[field], notes[field]);
    }
    assert_eq!(resumed["checks_to_repeat"], notes["checks"]);
    assert_eq!(
        lab.json(&["resolve", "--path", FILE])["items"][0]["body"],
        BODY
    );
    let text = String::from_utf8(lab.run(RESUME, "", 0).stdout).unwrap();
    assert!(
        text.contains("Pendientes")
            && text.contains("Comprobaciones que repetir")
            && text.contains(FILE)
    );
    git(&lab.repo, &["add", "src"]);
    commit(&lab);
    let changed = lab.json(RESUME);
    assert_eq!(changed["commit_changed"], true);
    assert_eq!(changed["base_commit"], saved["base_commit"]);
    assert_ne!(changed["current_commit"], changed["base_commit"]);
    let updated = save(&lab, &["--expected-version", "1"]);
    assert_eq!(updated["version"], 2);
    commit(&lab);
    let only_commit = lab.json(RESUME);
    assert_eq!(only_commit["path_changes"], json!({}));
    assert_eq!(only_commit["commit_changed"], true);
    assert_eq!(only_commit["checks_to_repeat"], notes["checks"]);
}

#[test]
fn expiry_and_reuse() {
    let lab = setup();
    let saved = save(&lab, &["--ttl-days", "2"]);
    assert!(saved["base_commit"].is_null());
    let updated = save(&lab, &["--expected-version", "1"]);
    assert_eq!(updated["ttl_days"], 2);
    lab.db()
        .execute("UPDATE work_state SET expires_at=unixepoch()", [])
        .unwrap();
    error(&lab, RESUME, "", "task_expired");
    let shown = |args: &[&str]| String::from_utf8(lab.run(args, "", 1).stderr).unwrap();
    assert!(shown(RESUME).starts_with("Esta tarea ya terminó o caducó."));
    assert!(shown(&["resume", "--task", "other"]).starts_with("No hay ninguna tarea guardada"));
    assert!(lab.db().query_row("SELECT author IS NULL AND progress IS NULL AND fingerprints IS NULL FROM work_state",[],|row|row.get::<_,bool>(0)).unwrap());
    error(
        &lab,
        &[
            "promote",
            "--task",
            "forms-21",
            "--expected-version",
            "2",
            "--item",
            "objective",
            "--project",
        ],
        "",
        "task_expired",
    );
    assert_eq!(save(&lab, &[])["version"], 3);
    error(
        &lab,
        &[
            "checkpoint",
            "--task",
            "forms-21",
            "--stdin",
            "--expected-version",
            "2",
        ],
        NOTES,
        "task_conflict",
    );
    assert_eq!(lab.json(RESUME)["version"], 3);
}

#[test]
fn concurrent_checkpoints() {
    let lab = setup();
    save(&lab, &[]);
    let spawn = || {
        Command::new(env!("CARGO_BIN_EXE_memphia"))
            .args(SAVE)
            .args(["--expected-version", "1"])
            .current_dir(&lab.repo)
            .env("MEMPHIA_HOME", lab.temp.path().join("data"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    };
    let mut a = spawn();
    let mut b = spawn();
    a.stdin
        .take()
        .unwrap()
        .write_all(br#"{"objective":"A"}"#)
        .unwrap();
    b.stdin
        .take()
        .unwrap()
        .write_all(br#"{"objective":"B"}"#)
        .unwrap();
    let results = [a.wait_with_output().unwrap(), b.wait_with_output().unwrap()];
    assert_eq!(
        results.iter().filter(|o| o.status.success()).count(),
        1,
        "{results:?}"
    );
    let loser = results.iter().find(|o| !o.status.success()).unwrap();
    assert!(String::from_utf8_lossy(&loser.stderr).contains("task_conflict"));
    let latest = lab.json(RESUME);
    assert_eq!(latest["version"], 2);
    assert_eq!(
        latest["objective"],
        if results[0].status.success() {
            "A"
        } else {
            "B"
        }
    );
}

#[test]
fn explicit_transfer_and_isolation() {
    let mut lab = setup();
    git(&lab.repo, &["add", "src"]);
    commit(&lab);
    git(&lab.repo, &["worktree", "add", "--detach", "../b"]);
    git(lab.temp.path(), &["init", "other"]);
    let a = lab.repo.clone();
    let b = lab.temp.path().join("b");
    let other = lab.temp.path().join("other");
    let saved = save(&lab, &[]);
    for dir in [&b, &other] {
        lab.repo = dir.to_path_buf();
        lab.json(&["init"]);
        error(&lab, RESUME, "", "task_not_found");
    }
    lab.repo = a.clone();
    let transfer = [
        "transfer",
        "--task",
        "forms-21",
        "--expected-version",
        "1",
        "--to",
    ];
    error(
        &lab,
        &[&transfer[..], &["../other"]].concat(),
        "",
        "invalid_worktree",
    );
    let args = [&transfer[..], &["../b"]].concat();
    lab.json(&args);
    error(&lab, &args, "", "task_conflict");
    assert_eq!(lab.json(RESUME)["version"], 1);
    lab.repo = b;
    fs::write(lab.repo.join(FILE), "cambio en b").unwrap();
    let dest = lab.json(RESUME);
    assert_eq!(dest["expires_at"], saved["expires_at"]);
    assert_eq!(dest["path_changes"][FILE], "modified");
    lab.repo = a;
    assert_eq!(lab.json(RESUME)["path_changes"], json!({}));
}

#[test]
fn untrusted_progress_and_promotion() {
    let lab = setup();
    for invalid in [
        json!({"objective":"selected","promote":true}),
        json!({"objective":"selected","approved":true}),
        json!({"objective":"token = selected"}),
        json!({"objective":"selected","paths":["../outside"]}),
        json!({"objective":"selected","paths":[".git/config"]}),
        json!({"objective":"selected","paths":["/outside"]}),
    ] {
        error(
            &lab,
            &["checkpoint", "--task", "forms-21", "--stdin"],
            &invalid.to_string(),
            "invalid_checkpoint",
        );
    }
    let notes = json!({"objective":"prueba","progress":["Respetar el ámbito del formulario."],"checks":["echo test > marker"]});
    lab.run(SAVE, &notes.to_string(), 0);
    lab.json(RESUME);
    assert!(!lab.repo.join("marker").exists());
    let resolve = ["resolve", "--path", FILE];
    assert_eq!(lab.json(&resolve)["items"], json!([]));
    assert_eq!(
        lab.db()
            .query_row("SELECT count(*) FROM knowledge", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
    let proposed = lab.json(&[
        "promote",
        "--task",
        "forms-21",
        "--expected-version",
        "1",
        "--item",
        "progress:1",
        "--dir",
        "src/forms",
    ]);
    assert_eq!(proposed["state"], "proposal");
    assert_eq!(lab.json(&resolve)["items"], json!([]));
    let review = lab.json(&["review", "--id", "1"]);
    assert_eq!(
        review["proposal"]["origin"],
        "checkpoint forms-21 v1 progress:1"
    );
    lab.run(&["review", "--id", "1"], "APROBAR\n", 0);
    assert_eq!(lab.json(&resolve)["items"][0]["body"], notes["progress"][0]);
    assert_eq!(lab.json(RESUME)["version"], 1);
}

#[test]
fn unreadable_and_binary_files() {
    let lab = setup();
    let file = lab.repo.join(FILE);
    fs::write(&file, [0xff, 0, 1]).unwrap();
    save(&lab, &[]);
    assert_eq!(lab.json(RESUME)["path_changes"], json!({}));
    fs::write(&file, vec![0; 1024 * 1024 + 1]).unwrap();
    assert_eq!(lab.json(RESUME)["path_changes"][FILE], "file_too_large");
    assert_eq!(lab.json(RESUME)["version"], 1);
}

#[test]
fn migration_v4() {
    let lab = Lab::new();
    let home = lab.temp.path().join("data");
    fs::create_dir(&home).unwrap();
    let db = lab.db();
    for sql in [
        include_str!("../migrations/0001.sql"),
        include_str!("../migrations/0002.sql"),
        include_str!("../migrations/0003.sql"),
        include_str!("../migrations/0004.sql"),
    ] {
        db.execute_batch(sql).unwrap();
    }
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
 INSERT INTO revision_binding VALUES(1,1,'project','');
 INSERT INTO approval(knowledge_id,revision,actor) VALUES(1,1,'test');
 UPDATE knowledge_revision SET state='active';").unwrap();

    lab.db()
        .execute_batch(
            "INSERT INTO hook_epoch(project_id,tree,session) VALUES(1,'tree','session');
 INSERT INTO hook_event(epoch,agent,name) VALUES(1,'main','SessionStart');
 INSERT INTO delivery(knowledge_id,revision,event_id,validity) VALUES(1,1,1,'not_checkable');
 INSERT INTO hook_last VALUES(1,'main',1,1);",
        )
        .unwrap();
    lab.run(RESUME, "", 1);
    lab.json(&["init"]);
    lab.json(&["init"]);
    assert_eq!(
        lab.json(&["resolve", "--path", FILE])["items"][0]["body"],
        BODY
    );
    let db = lab.db();
    assert_eq!(
        db.query_row("SELECT count(*) FROM hook_last", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        13
    );
    assert_eq!(
        fs::read_dir(home)
            .unwrap()
            .filter(|e| e
                .as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("memphia-v4-"))
            .count(),
        1
    );
    save(&lab, &[]);
}
