mod common;
use common::*;
use serde_json::{Value, json};
use std::{
    fs,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

fn setup() -> Lab {
    let lab = Lab::new();
    lab.json(&["init"]);
    lab
}
fn sample(lab: &Lab, index: usize) -> Value {
    let mut v: Vec<Value> =
        serde_json::from_str(include_str!("fixtures/claude-2.1.198.json")).unwrap();
    let mut e = v.remove(index);
    e["cwd"] = json!(lab.repo);
    e
}
fn read(lab: &Lab, path: &str) -> Value {
    let mut e = sample(lab, 3);
    e["tool_input"]["file_path"] = json!(path);
    e["tool_response"]["file"]["filePath"] = json!(path);
    e
}
fn hook(lab: &Lab, event: &Value) -> String {
    let o = lab.run(&["claude-hook"], &event.to_string(), 0);
    assert!(o.stderr.is_empty(), "{o:?}");
    if o.stdout.is_empty() {
        return String::new();
    }
    assert!(o.stdout.len() <= 1800);
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v.as_object().unwrap().len(), 1);
    assert_eq!(
        v["hookSpecificOutput"]["hookEventName"],
        event["hook_event_name"]
    );
    delivered(
        v["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap(),
    )
}
fn project(lab: &Lab) {
    lab.run(
        &[
            "record",
            "--kind",
            "constraint",
            "--force",
            "must",
            "--project",
            "proyecto",
        ],
        "APROBAR\n",
        0,
    );
}

/// Synthetic envelopes exercise the installed hook contract. Host/version are
/// test metadata only. A matching turn key does not identify a human author.
#[test]
fn capture_examples_only_deliver_existing_context() {
    let lab = setup();
    lab.add(BODY);
    let examples: Vec<Value> =
        serde_json::from_str(include_str!("fixtures/capture-events.json")).unwrap();
    for example in examples {
        let mut events = example["events"].as_array().unwrap().clone();
        let key = match example["client"].as_str().unwrap() {
            "Claude Code" => "prompt_id",
            "Codex" => "turn_id",
            other => panic!("unknown client {other}"),
        };
        assert_eq!(events[0]["session_id"], events[1]["session_id"]);
        if example["host"] == "Orca" {
            assert!(example["version"].is_null());
            assert!(events.iter().all(|event| event.get(key).is_none()));
        } else {
            assert!(events[0][key].is_string());
            assert_eq!(events[0][key], events[1][key]);
        }
        for event in &mut events {
            event["cwd"] = json!(lab.repo);
        }
        let first = hook(&lab, &events[0]);
        if events[0]["prompt_id"].is_string() {
            assert!(first.contains("capture="));
        } else {
            assert!(first.is_empty());
        }
        let context = hook(&lab, &events[1]);
        assert!(context.contains(BODY), "{example}: {context}");
        assert!(!context.contains("Usa any."));
    }
    let db = lab.db();
    for (table, count) in [("memory", 0), ("knowledge_revision", 1), ("work_state", 0)] {
        let actual: i64 = db
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(actual, count, "{table}");
    }
}

#[test]
fn ordinary_prompt_delivers_paths_and_procedures_before_any_tool() {
    let lab = setup();
    lab.add(BODY);
    lab.run(
        &[
            "record",
            "--kind",
            "procedure",
            "--force",
            "must",
            "--command",
            "pnpm test",
            "Preparar datos locales",
        ],
        "APROBAR\n",
        0,
    );
    let mut prompt = sample(&lab, 1);
    prompt["prompt"] = json!("Crea src/forms/new.ts y ejecuta `pnpm test --filter forms`.");
    let context = hook(&lab, &prompt);
    assert!(
        context.contains(BODY) && context.contains("Preparar datos locales"),
        "{context}"
    );
    assert!(hook(&lab, &prompt).is_empty());
    assert!(!lab.repo.join("src/forms/new.ts").exists());
    prompt["session_id"] = json!("different");
    prompt["prompt"] = json!("Ejecuta pnpm test");
    assert!(hook(&lab, &prompt).contains("matched_command"));
    prompt["session_id"] = json!("unsupported");
    prompt["prompt"] = json!("Ejecuta pnpm test && mkdir unexpected");
    assert!(hook(&lab, &prompt).is_empty());
    assert!(!lab.repo.join("unexpected").exists());
}

#[test]
fn thirty_reads() {
    let lab = setup();
    lab.add(BODY);
    let mut emitted = 0;
    let mut times = vec![];
    for n in 0..30 {
        let e = read(&lab, &format!("src/forms/{n}.ts"));
        let start = Instant::now();
        let out = hook(&lab, &e);
        times.push(start.elapsed());
        if !out.is_empty() {
            assert!(out.contains(BODY));
            emitted += 1;
        }
    }
    times.sort();
    println!(
        "30 lecturas · mediana {:?} · p95 {:?}",
        (times[14] + times[15]) / 2,
        times[28]
    );
    assert_eq!(emitted, 1);
    assert_eq!(
        lab.db()
            .query_row("SELECT count(*) FROM delivery", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert!(hook(&lab, &read(&lab, "other.ts")).is_empty());
    assert!(hook(&lab, &read(&lab, FILE)).is_empty());
    assert_eq!(
        lab.json(&["resolve", "--path", FILE])["items"][0]["body"],
        BODY
    );
}

#[test]
fn transitions_and_withdrawals() {
    let lab = setup();
    let path = lab.repo.join("policy");
    fs::write(&path, "OK").unwrap();
    lab.run(
        &[
            "record",
            "--kind",
            "constraint",
            "--force",
            "must",
            "--dir",
            "src/forms",
            "--fragment",
            "policy",
            "OK",
            BODY,
        ],
        "APROBAR\n",
        0,
    );
    let e = read(&lab, FILE);
    assert!(hook(&lab, &e).contains("current"));
    fs::write(&path, "otra").unwrap();
    assert!(hook(&lab, &e).contains("needs_review"));
    assert!(hook(&lab, &e).is_empty());
    fs::write(&path, "OK").unwrap();
    assert!(hook(&lab, &e).contains("current"));
    lab.json(&["record", "--revise", "1", "texto actualizado"]);
    assert!(hook(&lab, &e).is_empty());
    lab.run(&["review", "--id", "1"], "APROBAR\n", 0);
    assert!(hook(&lab, &e).contains("texto actualizado"));
    lab.json(&["bind", "--id", "1", "--dir", "elsewhere"]);
    lab.run(&["review", "--id", "1"], "APROBAR\n", 0);
    let withdrawal = hook(&lab, &e);
    assert!(withdrawal.contains("\"state\":\"withdrawn\"") && !withdrawal.contains("actualizado"));
    assert!(hook(&lab, &e).is_empty());
    let e = read(&lab, "elsewhere/new");
    assert!(hook(&lab, &e).contains("actualizado"));
    lab.run(&["forget", "--id", "1"], "OLVIDAR 1\n", 0);
    let out = hook(&lab, &e);
    assert!(out.contains("\"state\":\"withdrawn\"") && !out.contains("actualizado"));
    assert!(hook(&lab, &e).is_empty());
}

#[test]
fn epochs_and_agents() {
    let lab = setup();
    project(&lab);
    lab.add(BODY);
    let mut start = sample(&lab, 0);
    assert!(hook(&lab, &start).contains("proyecto"));
    start["source"] = json!("resume");
    assert!(hook(&lab, &start).is_empty());
    let mut prompt = sample(&lab, 1);
    prompt["prompt"] = json!("sin ruta ni datos");
    assert!(hook(&lab, &prompt).is_empty());
    prompt["prompt"] = json!("revisa @src/forms/a.ts y @src/forms/b.ts");
    assert_eq!(hook(&lab, &prompt).matches(BODY).count(), 1);
    for source in ["compact", "clear", "desconocido"] {
        start["source"] = json!(source);
        assert!(hook(&lab, &start).contains("proyecto"));
        assert!(hook(&lab, &prompt).contains(BODY));
    }
    let mut e = read(&lab, FILE);
    assert!(hook(&lab, &e).is_empty());
    e["agent_type"] = json!("Explore");
    for _ in 0..2 {
        assert!(hook(&lab, &e).contains(BODY));
    }
    for agent in ["sub-a", "sub-b"] {
        e["agent_id"] = json!(agent);
        assert!(hook(&lab, &e).contains(BODY));
        assert!(hook(&lab, &e).is_empty());
    }
    e["session_id"] = json!("different");
    assert!(hook(&lab, &e).contains(BODY));
}

#[test]
fn worktrees_and_race() {
    let mut lab = setup();
    lab.add(BODY);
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
    git(&lab.repo, &["worktree", "add", "--detach", "../b"]);
    let e = read(&lab, FILE);
    let count = std::thread::scope(|s| {
        let a = s.spawn(|| hook(&lab, &e));
        let b = s.spawn(|| hook(&lab, &e));
        [a.join().unwrap(), b.join().unwrap()]
            .iter()
            .filter(|v| v.contains(BODY))
            .count()
    });
    assert_eq!(count, 1);
    lab.repo = lab.temp.path().join("b");
    assert!(hook(&lab, &read(&lab, FILE)).contains(BODY));
}

#[test]
fn fail_open() {
    let lab = setup();
    lab.add(BODY);
    assert!(hook(&lab, &sample(&lab, 2)).is_empty());
    let mut event = read(&lab, FILE);
    event["tool_response"] = json!({"error":"private-marker"});
    for input in [
        "{private-marker".into(),
        event.to_string(),
        read(&lab, "../outside").to_string(),
    ] {
        let out = lab.run(&["claude-hook"], &input, 0);
        assert!(out.stdout.is_empty() && !out.stderr.is_empty());
        assert!(!String::from_utf8_lossy(&out.stderr).contains("private-marker"));
    }
    let db = lab.db();
    db.execute_batch("BEGIN IMMEDIATE").unwrap();
    let out = lab.run(&["claude-hook"], &read(&lab, FILE).to_string(), 0);
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());
    db.execute_batch("ROLLBACK").unwrap();
    let start = Instant::now();
    let child = Command::new(env!("CARGO_BIN_EXE_memphia"))
        .arg("claude-hook")
        .current_dir(&lab.repo)
        .env("MEMPHIA_HOME", lab.temp.path().join("data"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut child = child;
    let _hold = child.stdin.take().unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success() && out.stdout.is_empty() && !out.stderr.is_empty());
    assert!(start.elapsed() < Duration::from_secs(5));
    assert!(hook(&lab, &read(&lab, FILE)).contains(BODY));
}

#[test]
fn overflow_and_persistence_failure() {
    let lab = setup();
    for i in 0..6 {
        lab.add(&format!("item{i} {}", "x".repeat(350)));
    }
    let db = lab.db();
    db.execute_batch("CREATE TRIGGER interrupt BEFORE INSERT ON delivery BEGIN SELECT RAISE(ABORT,'fallo'); END;").unwrap();
    let e = read(&lab, FILE);
    let o = lab.run(&["claude-hook"], &e.to_string(), 0);
    assert!(!o.stdout.is_empty() && !o.stderr.is_empty());
    db.execute_batch("DROP TRIGGER interrupt").unwrap();
    let mut joined = String::new();
    for _ in 0..6 {
        joined.push_str(&hook(&lab, &e));
    }
    assert!(joined.contains("Incomplete"));
    for i in 0..6 {
        assert_eq!(joined.matches(&format!("item{i} ")).count(), 1);
    }
    assert!(hook(&lab, &e).is_empty());
}

#[test]
fn migration_v3() {
    let lab = Lab::new();
    let home = lab.temp.path().join("data");
    fs::create_dir(&home).unwrap();
    let db = lab.db();
    for sql in [
        include_str!("../migrations/0001.sql"),
        include_str!("../migrations/0002.sql"),
        include_str!("../migrations/0003.sql"),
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
 INSERT INTO knowledge_revision(knowledge_id,revision,kind,force,body) VALUES(1,1,'procedure','must','Solo modificar selected.');
 INSERT INTO revision_binding VALUES(1,1,'command','pnpm test');
 INSERT INTO evidence_fragment VALUES(1,1,'policy','OK');
 INSERT INTO approval(knowledge_id,revision,actor) VALUES(1,1,'test');
 UPDATE knowledge_revision SET state='active';").unwrap();

    let out = lab.run(&["claude-hook"], &sample(&lab, 0).to_string(), 0);
    assert!(out.stdout.is_empty() && !out.stderr.is_empty());
    assert_eq!(
        lab.db()
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        3
    );
    lab.json(&["init"]);
    fs::write(lab.repo.join("policy"), "OK").unwrap();
    assert_eq!(
        lab.json(&["resolve", "--shell", "pnpm test"])["items"][0]["validity"],
        "current"
    );
}
#[test]
#[ignore = "medición con el binario release"]
fn thousand_units() {
    let lab = setup();
    lab.add(BODY);
    let db = lab.db();
    db.execute_batch(
        "BEGIN;
 WITH RECURSIVE n(i) AS (VALUES(2) UNION ALL SELECT i+1 FROM n WHERE i<1000)
 INSERT INTO knowledge SELECT i,1 FROM n;
 INSERT INTO knowledge_revision(knowledge_id,revision,kind,force,body)
 SELECT id,1,'constraint','must','Otra regla' FROM knowledge WHERE id>1;
 INSERT INTO revision_binding SELECT id,1,'dir','other/'||id FROM knowledge WHERE id>1;
 INSERT INTO approval(knowledge_id,revision,actor) SELECT id,1,'test' FROM knowledge WHERE id>1;
 UPDATE knowledge_revision SET state='active' WHERE knowledge_id>1;
 COMMIT;",
    )
    .unwrap();
    drop(db);
    let mut times = vec![];
    for i in 0..30 {
        let mut e = read(&lab, FILE);
        e["session_id"] = json!(format!("test-{i}"));
        let start = Instant::now();
        assert!(hook(&lab, &e).contains(BODY));
        times.push(start.elapsed());
    }
    times.sort();
    println!(
        "1000 unidades, 30 sesiones · mediana {:?} · p95 {:?}",
        (times[14] + times[15]) / 2,
        times[28]
    );
}

#[test]
fn should_withdraw_and_return() {
    let lab = setup();
    fs::write(lab.repo.join("p"), "OK").unwrap();
    lab.run(
        &[
            "record",
            "--kind",
            "constraint",
            "--force",
            "should",
            "--project",
            "--fragment",
            "p",
            "OK",
            BODY,
        ],
        "APROBAR\n",
        0,
    );
    let e = read(&lab, FILE);
    assert!(hook(&lab, &e).contains(BODY));
    fs::write(lab.repo.join("p"), "otra").unwrap();
    let notice = hook(&lab, &e);
    assert!(notice.contains("withdrawn") && !notice.contains(BODY));
    assert!(hook(&lab, &e).is_empty());
    fs::write(lab.repo.join("p"), "OK").unwrap();
    assert!(hook(&lab, &e).contains(BODY));
}
