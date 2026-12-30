mod common;
use common::*;
use serde_json::{Value, json};
use std::fs;

fn record(lab: &Lab, force: &str, extra: &[&str]) {
    let mut args = vec!["record", "--kind", "constraint", "--force", force];
    args.extend(extra);
    args.push(BODY);
    lab.run(&args, "APROBAR\n", 0);
}
fn check(lab: &Lab) -> Value {
    lab.json(&["check"])["items"].clone()
}

#[test]
fn worktrees() {
    let mut lab = Lab::new();
    let a = lab.repo.clone();
    fs::write(a.join("policy[1].txt"), "inicio\r\n  espacio final \r\n").unwrap();
    git(&a, &["add", "--", "policy[1].txt"]);
    git(
        &a,
        &[
            "-c",
            "user.name=MEMPHIA",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-m",
            "base",
        ],
    );
    git(&a, &["worktree", "add", "--detach", "../b"]);
    lab.json(&["init"]);
    let extra = [
        "--dir",
        "src/forms",
        "--fragment",
        "policy[1].txt",
        "inicio\n  espacio final ",
        "--fragment",
        "policy[1].txt",
        "final ",
    ];
    record(&lab, "must", &extra);
    record(&lab, "should", &extra);
    let reader = lab.db();
    let version = || {
        reader
            .query_row("PRAGMA data_version", [], |row| row.get::<_, i64>(0))
            .unwrap()
    };
    let before = version();
    let resolve = ["resolve", "--path", FILE];
    assert_eq!(check(&lab)[0]["validity"], "current");
    assert_eq!(lab.json(&resolve)["items"].as_array().unwrap().len(), 2);
    lab.repo = lab.temp.path().join("b");
    let path = lab.repo.join("policy[1].txt");
    fs::write(&path, "inicio\n  espacio final\n").unwrap();
    let result = lab.run(&["resolve", "--path", FILE, "--json"], "", 0);
    let v: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(v["result"]["items"].as_array().unwrap().len(), 1);
    assert_eq!(v["result"]["items"][0]["issue"], "missing_fragment");
    assert_eq!(v["result"]["withheld"], 1);
    assert!(!v["warnings"].as_array().unwrap().is_empty());
    assert_eq!(
        lab.json(&["explain", "--path", FILE, "--id", "2"])["reason"],
        "evidence_changed"
    );
    assert_eq!(check(&lab)[0]["validity"], "needs_review");
    let b = lab.repo.clone();
    lab.repo = a;
    assert_eq!(check(&lab)[0]["validity"], "current");
    lab.repo = b;
    git(
        &lab.repo,
        &[
            "--literal-pathspecs",
            "checkout",
            "HEAD",
            "--",
            "policy[1].txt",
        ],
    );
    assert_eq!(check(&lab)[0]["validity"], "current");
    fs::create_dir_all(lab.repo.join("src/forms")).unwrap();
    fs::write(lab.repo.join(FILE), "distinto").unwrap();
    assert_eq!(lab.json(&resolve)["items"][0]["validity"], "current");
    assert_eq!(before, version());
}

#[test]
fn commands() {
    let lab = Lab::new();
    lab.json(&["init"]);
    lab.add("Solo rutas");
    for prefix in ["pnpm", "pnpm test"] {
        record(&lab, "must", &["--command", prefix]);
    }
    let args = [
        "resolve",
        "--json",
        "--command",
        "--",
        "pnpm",
        "test",
        "--filter",
        "web",
    ];
    let o = lab.run(&args, "", 0);
    let result: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(result["result"]["items"][0]["id"], 3);
    assert_eq!(result["result"]["items"].as_array().unwrap().len(), 2);
    assert_eq!(
        lab.json(&["resolve", "--shell", "pnpm testamento"])["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        lab.json(&["explain", "--shell", "pnpm test", "--id", "3"])["reason"],
        "matched_command"
    );
    assert_eq!(
        lab.json(&["resolve", "--path", FILE])["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let o = lab.run(
        &[
            "resolve",
            "--command",
            "--",
            "pnpm",
            "test",
            "--filter",
            "web",
        ],
        "",
        0,
    );
    assert!(String::from_utf8_lossy(&o.stdout).contains(BODY));
    for text in [
        "pnpm test && echo x > marker",
        "echo $(test)",
        "pnpm test; echo x",
        "pnpm test | more",
        "pnpm 'test'",
    ] {
        let out = lab.run(&["resolve", "--shell", text, "--json"], "", 1);
        assert!(String::from_utf8_lossy(&out.stdout).contains("unsupported_command"));
    }
    assert!(!lab.repo.join("marker").exists());
    lab.json(&["bind", "--id", "1", "--command", "git status"]);
    assert_eq!(
        lab.json(&["resolve", "--shell", "git status"])["items"],
        json!([])
    );
    lab.run(&["review", "--id", "1"], "APROBAR\n", 0);
    assert_eq!(
        lab.json(&["resolve", "--shell", "git status"])["items"][0]["revision"],
        2
    );
}

#[test]
fn observations_and_revisions() {
    let lab = Lab::new();
    lab.json(&["init"]);
    record(&lab, "must", &["--project", "--evidence", "acuerdo"]);
    assert_eq!(check(&lab)[0]["validity"], "not_checkable");
    lab.json(&[
        "record",
        "--revise",
        "1",
        "--fragment",
        "a",
        "exacto",
        "--fragment",
        "b",
        "otra",
    ]);
    assert_eq!(check(&lab)[0]["validity"], "not_checkable");
    assert_eq!(
        lab.json(&["review", "--id", "1"])["proposal"]["fragments"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    lab.run(&["review", "--id", "1"], "APROBAR\n", 0);
    fs::write(lab.repo.join("a"), "exacto").unwrap();
    let failure = || check(&lab)[0]["failures"][0][1].clone();
    assert_eq!(failure(), "missing_file");
    let file = lab.repo.join("b");
    fs::write(&file, [0xff]).unwrap();
    assert_eq!(failure(), "invalid_utf8");
    fs::write(&file, vec![b'a'; 1024 * 1024 + 1]).unwrap();
    assert_eq!(failure(), "file_too_large");
    fs::write(&file, "otra").unwrap();
    assert_eq!(check(&lab)[0]["validity"], "current");
    let db = lab.db();
    for sql in [
        "INSERT INTO evidence_fragment VALUES(1,2,'a','algo')",
        "UPDATE evidence_fragment SET literal='otra'",
        "DELETE FROM evidence_fragment",
    ] {
        assert!(db.execute(sql, []).is_err());
    }
    lab.run(&["forget", "--id", "1"], "OLVIDAR 1\n", 0);
    assert_eq!(
        db.query_row("SELECT count(*) FROM evidence_fragment", [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn paths_and_links() {
    let lab = Lab::new();
    lab.json(&["init"]);
    record(
        &lab,
        "must",
        &["--dir", "src/[Dir]", "--fragment", "docs/base", "externa"],
    );
    let insensitive = lab.repo.join(".GIT").exists();
    let path = if cfg!(windows) {
        r"src\[Dir]\nuevo.ts"
    } else {
        "src/[Dir]/nuevo.ts"
    };
    assert_eq!(lab.json(&["resolve", "--path", path])["items"][0]["id"], 1);
    assert_eq!(
        !lab.json(&["resolve", "--path", "SRC/[dir]/nuevo.ts"])["items"]
            .as_array()
            .unwrap()
            .is_empty(),
        insensitive
    );
    let outside = lab.temp.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("base"), "externa").unwrap();
    #[cfg(windows)]
    {
        let o=std::process::Command::new("powershell.exe").current_dir(&lab.repo).env("MEMPHIA_TEST_OUT",&outside)
 .args(["-NoProfile","-NonInteractive","-Command","New-Item -ItemType Junction -Path docs -Target $env:MEMPHIA_TEST_OUT -ErrorAction Stop"]).output().unwrap();
        assert!(o.status.success(), "{o:?}");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, lab.repo.join("docs")).unwrap();
    let items = check(&lab);
    assert_eq!(items[0]["validity"], "needs_review", "{items}");
    lab.run(&["resolve", "--path", "docs/new"], "", 1);
    for path in ["docs/base", "../outside/base", ".git/config"] {
        lab.run(
            &["record", "--revise", "1", "--fragment", path, "externa"],
            "",
            1,
        );
    }
}

#[test]
fn from_v2() {
    let lab = Lab::new();
    let home = lab.temp.path().join("data");
    fs::create_dir(&home).unwrap();
    let db = lab.db();
    db.execute_batch(include_str!("../migrations/0001.sql"))
        .unwrap();
    db.execute_batch(include_str!("../migrations/0002.sql"))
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
 INSERT INTO revision_binding VALUES(1,1,'project','');
 INSERT INTO evidence VALUES(1,1,'acuerdo');
 INSERT INTO approval(knowledge_id,revision,actor) VALUES(1,1,'test');
 UPDATE knowledge_revision SET state='active';
 INSERT INTO knowledge_revision(knowledge_id,revision,base,kind,force,body) VALUES(1,2,1,'constraint','must','nuevo');
 INSERT INTO revision_binding VALUES(1,2,'project','');").unwrap();

    lab.run(&["check"], "", 1);
    assert_eq!(lab.json(&["init"])["project_id"], 1);
    assert_eq!(check(&lab)[0]["validity"], "not_checkable");
    let h = lab.json(&["history", "--id", "1"]);
    assert_eq!(h[0]["evidence"], "acuerdo");
    assert_eq!(h[1]["state"], "proposal");
    assert_eq!(
        lab.json(&["resolve", "--path", FILE])["items"][0]["body"],
        BODY
    );
    assert!(fs::read_dir(home).unwrap().any(|e| {
        e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("memphia-v2-")
    }));
}

#[test]
fn procedures_that_cite_many_files_stay_current() {
    let lab = Lab::new();
    lab.json(&["init"]);
    for group in 0..5 {
        let mut args = vec![
            "record",
            "--kind",
            "procedure",
            "--force",
            "must",
            "--command",
            "pnpm test",
        ];
        let paths: Vec<_> = (0..8).map(|i| format!("file-{}", group * 8 + i)).collect();
        for path in &paths {
            fs::write(lab.repo.join(path), "presente").unwrap();
            args.extend(["--fragment", path, "presente"]);
        }
        args.push("Verificar el entorno.");
        lab.run(&args, "APROBAR\n", 0);
    }
    let items = check(&lab);
    assert_eq!(items[3]["validity"], "current");
    assert_eq!(items[4]["validity"], "current");
    let result = lab.json(&["resolve", "--shell", "pnpm test"]);
    assert_eq!(result["items"][0]["kind"], "procedure");
    assert_eq!(result["items"][4]["validity"], "current");
    lab.run(
        &[
            "record",
            "--revise",
            "1",
            "--kind",
            "constraint",
            "--clear-evidence",
        ],
        "",
        0,
    );
    assert_eq!(
        lab.json(&["resolve", "--shell", "pnpm test"])["items"][0]["kind"],
        "procedure"
    );
    lab.run(&["review", "--id", "1"], "APROBAR\n", 0);
    assert_eq!(check(&lab)[0]["validity"], "not_checkable");
    let h = lab.json(&["history", "--id", "1"]);
    assert_eq!(h[0]["kind"], "procedure");
    assert_eq!(h[1]["kind"], "constraint");
    assert!(
        lab.db()
            .execute("UPDATE knowledge_revision SET kind='constraint'", [])
            .is_err()
    );
}
