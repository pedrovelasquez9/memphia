mod common;
use common::*;
use serde_json::{Value, json};
use std::{fs, process::Command, time::Instant};

#[test]
fn acceptance() {
    let lab = Lab::new();
    assert!(
        lab.run(&["--version"], "", 0)
            .stdout
            .starts_with(concat!("memphia ", env!("CARGO_PKG_VERSION")).as_bytes())
    );
    let project = lab.json(&["init"]);
    lab.add(BODY);
    assert_eq!(project, lab.json(&["init"]));
    let args = ["resolve", "--path", FILE, "--json"];
    let bytes = lab.run(&args, "", 0).stdout;
    assert_eq!(lab.run(&args, "", 0).stdout, bytes);
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        value,
        serde_json::from_str::<Value>(include_str!("expected.json")).unwrap()
    );
    assert!(
        String::from_utf8(
            lab.run(&["explain", "--path", FILE, "--id", "1"], "", 0)
                .stdout
        )
        .unwrap()
        .contains("matched_dir")
    );
    for path in ["src/payments/index.ts", "src/forms-old/test.ts"] {
        assert_eq!(lab.json(&["resolve", "--path", path])["items"], json!([]));
        assert_eq!(
            lab.json(&["explain", "--path", path, "--id", "1"])["reason"],
            "out_of_scope"
        );
    }
    lab.run(&["resolve", "--path", "../outside"], "", 1);
    assert!(!lab.repo.join(FILE).exists());
}

#[test]
fn proposal_and_rollback() {
    let lab = Lab::new();
    lab.json(&["init"]);
    let args = [
        "record",
        "--kind",
        "constraint",
        "--force",
        "should",
        "--project",
        "pendiente",
    ];
    assert_eq!(lab.json(&args)["state"], "proposal");
    lab.run(&args, "\n", 0);
    assert_eq!(lab.json(&["resolve", "--path", FILE])["items"], json!([]));
    assert_eq!(
        lab.json(&["explain", "--path", FILE, "--id", "1"])["reason"],
        "inactive"
    );
    let db = lab.db();
    assert!(
        db.execute("UPDATE knowledge_revision SET state='active'", [])
            .is_err()
    );
    db.execute_batch(
        "CREATE TRIGGER fail BEFORE INSERT ON approval BEGIN SELECT RAISE(ABORT,'fallo'); END;",
    )
    .unwrap();
    lab.run(&args, "APROBAR\n", 1);
    for table in ["knowledge", "knowledge_revision", "revision_binding"] {
        assert_eq!(
            db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            2
        );
    }
    db.execute_batch("DROP TRIGGER fail; PRAGMA user_version=13")
        .unwrap();
    lab.run(&["init"], "", 1);
}
#[test]
fn clones_and_worktrees() {
    let mut lab = Lab::new();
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
    for folder in ["a/demo", "b/demo"] {
        git(lab.temp.path(), &["clone", "demo", folder]);
    }
    lab.repo = lab.temp.path().join("a/demo");
    let first = lab.json(&["init"]);
    lab.add(BODY);
    git(&lab.repo, &["worktree", "add", "--detach", "../../tree"]);
    lab.repo = lab.temp.path().join("tree");
    let tree = lab.json(&["init"]);
    assert_ne!(tree["worktree"], first["worktree"]);
    assert_eq!(tree["project_id"], first["project_id"]);
    assert_eq!(
        lab.json(&["resolve", "--path", FILE])["items"][0]["body"],
        BODY
    );
    lab.repo = lab.temp.path().join("b/demo");
    assert_ne!(lab.json(&["init"])["project_id"], first["project_id"]);
    assert_eq!(lab.json(&["resolve", "--path", FILE])["items"], json!([]));
    lab.run(&["explain", "--path", FILE, "--id", "1"], "", 1);
}
#[test]
fn utf8_budget_and_integrity() {
    let lab = Lab::new();
    lab.json(&["init"]);
    lab.add(&"🦀".repeat(400));
    lab.add(&"á".repeat(400));
    let o = lab.run(&["resolve", "--path", FILE, "--json"], "", 0);
    assert!(o.stdout.len() <= 1800);
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["result"]["incomplete"], true);
    assert!(v["result"]["missing_must"].as_u64().unwrap() > 0);
    assert!(v["warnings"][0].as_str().unwrap().contains("must"));
    let db = lab.db();
    for sql in [
        "UPDATE knowledge_revision SET body='otro'",
        "INSERT INTO revision_binding VALUES(1,1,'project','')",
        "DELETE FROM approval",
        "UPDATE revision_binding SET path='a'",
    ] {
        assert!(db.execute(sql, []).is_err());
    }
}
#[test]
fn exact_file_and_invalid_input() {
    let mut lab = Lab::new();
    lab.json(&["init"]);
    fs::create_dir(lab.repo.join("src")).unwrap();
    lab.repo.push("src");
    lab.run(
        &[
            "record",
            "--kind",
            "constraint",
            "--force",
            "should",
            "--file",
            "[á].ts",
            "Revisar",
        ],
        "APROBAR\n",
        0,
    );
    assert_eq!(
        lab.json(&["resolve", "--path", "[á].ts"])["items"][0]["force"],
        "should"
    );
    assert_eq!(
        lab.json(&["resolve", "--path", "[á].tsx"])["items"],
        json!([])
    );
    for body in ["password=prueba", "  ", &"x".repeat(401)] {
        let o = lab.run(
            &[
                "record",
                "--kind",
                "constraint",
                "--force",
                "must",
                "--project",
                body,
            ],
            "",
            2,
        );
        assert!(!String::from_utf8(o.stderr).unwrap().contains(body));
    }
}

#[test]
#[ignore = "medición local con binario release"]
fn timings() {
    for n in [1, 100, 1000] {
        let lab = Lab::new();
        lab.json(&["init"]);
        lab.add(BODY);
        let mut db = lab.db();
        let tx = db.transaction().unwrap();
        for id in 2..=n {
            tx.execute_batch(&format!("INSERT INTO knowledge VALUES({id},1);
 INSERT INTO knowledge_revision(knowledge_id,revision,kind,force,body) VALUES({id},1,'constraint','must','Solo modificar selected.');
 INSERT INTO revision_binding VALUES({id},1,'dir','src/forms');
 INSERT INTO approval(knowledge_id,revision,actor) VALUES({id},1,'test');
 UPDATE knowledge_revision SET state='active' WHERE knowledge_id={id};")).unwrap();
        }
        tx.commit().unwrap();
        drop(db);
        for args in [&["--version"][..], &["resolve", "--path", FILE, "--json"]] {
            let mut times = vec![];
            for _ in 0..21 {
                let start = Instant::now();
                let out = lab.run(args, "", 0);
                times.push(start.elapsed().as_secs_f64() * 1000.);
                if args[0] == "resolve" {
                    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
                    assert_eq!(
                        v["result"]["items"].as_array().unwrap().len() as u64
                            + v["result"]["omitted"].as_u64().unwrap(),
                        n
                    );
                }
            }
            let first = times.remove(0);
            times.sort_by(f64::total_cmp);
            println!(
                "{n} {} ms primera {first:.2} mediana {:.2} p95 {:.2}",
                args[0],
                (times[9] + times[10]) / 2.,
                times[18]
            );
        }
    }
}

#[test]
fn external_paths_and_untrusted_text() {
    let lab = Lab::new();
    assert_eq!(lab.json(&["resolve", "--path", FILE])["items"], json!([]));
    lab.json(&["init"]);
    let external = lab.temp.path().join("outside");
    fs::create_dir(&external).unwrap();
    lab.run(
        &[
            "record",
            "--kind",
            "constraint",
            "--force",
            "must",
            "--dir",
            external.to_str().unwrap(),
            "Texto",
        ],
        "",
        1,
    );
    let path = lab
        .repo
        .join("src/forms")
        .join("a".repeat(180))
        .join("b".repeat(180));
    lab.add("echo test > marker");
    assert_eq!(
        lab.json(&["resolve", "--path", path.to_str().unwrap()])["items"][0]["body"],
        "echo test > marker"
    );
    assert!(!lab.repo.join("marker").exists());
    let output = Command::new(env!("CARGO_BIN_EXE_memphia"))
        .arg("init")
        .current_dir(&lab.repo)
        .env("MEMPHIA_HOME", lab.repo.join("local"))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(!lab.repo.join("local").exists());
}
