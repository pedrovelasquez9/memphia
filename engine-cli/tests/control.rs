mod common;
use common::*;
use serde_json::{Value, json};
use std::fs;

#[test]
fn undo_is_versioned_and_reindexes_without_erasing_history() {
    let lab = Lab::new();
    lab.json(&["init"]);
    lab.add("SQLite");
    lab.json(&["record", "--revise", "1", "PostgreSQL"]);
    lab.run(&["review", "--id", "1"], "APROBAR\n", 0);
    let event = json!({"hook_event_name":"UserPromptSubmit","cwd":lab.repo,"session_id":"a","prompt":format!("Edit {FILE}")});
    let hook = || {
        delivered(
            &String::from_utf8(lab.run(&["claude-hook"], &event.to_string(), 0).stdout).unwrap(),
        )
    };
    assert!(hook().contains("PostgreSQL"));
    lab.run(&["undo", "--id", "1", "--expected-version", "1"], "", 1);
    assert_eq!(
        lab.json(&["undo", "--id", "1", "--expected-version", "2"])["revision"],
        3
    );
    assert!(hook().contains("SQLite"));
    assert!(!hook().contains("SQLite"));
    assert_eq!(lab.json(&["search", "PostgreSQL"])["items"], json!([]));
    assert_eq!(lab.json(&["search", "SQLite"])["items"][0]["revision"], 3);
    let rows = lab.json(&["history", "--id", "1"]);
    assert_eq!(rows[2]["base"], 2);
    assert_eq!(rows[2]["origin"], "undo:1");
    assert_eq!(rows[1]["state"], "superseded");
    assert_eq!(lab.json(&["rules"])[0]["body"], "SQLite");
    assert_eq!(lab.json(&["status"])["rules"], 1);
    let shown = |args: &[&str]| String::from_utf8(lab.run(args, "", 0).stdout).unwrap();
    assert!(shown(&["status"]).contains("Reglas activas: 1 → memphia rules"));
    let rules = shown(&["rules"]);
    assert!(
        rules.starts_with("#1 r3 [") && rules.contains("] SQLite · origen: undo:1"),
        "{rules}"
    );
    assert!(
        String::from_utf8(lab.command(&["doctor"]).output().unwrap().stdout)
            .unwrap()
            .contains("reglas: 1 · recuerdos: 0")
    );
    assert!(shown(&["conflicts"]).contains("Sin discrepancias"));
    lab.run(&["undo", "--id", "1", "--expected-version", "2"], "", 1);
}

#[test]
fn consistent_snapshot_restores_tasks_history_and_rejects_overwrites() {
    let lab = Lab::new();
    lab.json(&["init"]);
    lab.add(BODY);
    lab.json(&["record", "--revise", "1", "pending"]);
    lab.json(&["checkpoint", "--objective", "Test restore"]);
    lab.json(&["backup", "../snapshot.db"]);
    lab.run(&["backup", "../snapshot.db"], "", 1);
    lab.run(&["restore", "../snapshot.db"], "", 1);
    let home = lab.temp.path().join("restored");
    let restored = |args: &[&str]| {
        let out = lab
            .command(args)
            .arg("--json")
            .env("MEMPHIA_HOME", &home)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice::<Value>(&out.stdout).unwrap()["result"].clone()
    };
    fs::write(lab.temp.path().join("bad.db"), "no database").unwrap();
    assert!(
        !lab.command(&["restore", "../bad.db"])
            .env("MEMPHIA_HOME", &home)
            .status()
            .unwrap()
            .success()
    );
    assert!(!home.join("memphia.db").exists());
    let bad = lab.temp.path().join("altered.db");
    fs::copy(lab.temp.path().join("snapshot.db"), &bad).unwrap();
    rusqlite::Connection::open(bad)
        .unwrap()
        .execute_batch("CREATE TABLE unrelated(n)")
        .unwrap();
    assert!(
        !lab.command(&["restore", "../altered.db"])
            .env("MEMPHIA_HOME", &home)
            .output()
            .unwrap()
            .status
            .success()
    );
    restored(&["restore", "../snapshot.db"]);
    for args in [
        &["tasks"][..],
        &["resume"],
        &["rules"],
        &["history", "--id", "1"],
        &["pending"],
        &["search", "selected"],
    ] {
        assert_eq!(restored(args), lab.json(args));
    }
    assert_eq!(restored(&["tasks"])[0]["objective"], "Test restore");
}

fn previous_profile(lab: &Lab, name: &str) {
    let home = lab.temp.path().join("user/.memphia");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("previous-profile"), name).unwrap();
}

#[test]
fn previous_profile_cannot_escape_the_user_folder() {
    let lab = Lab::new();
    for invalid in [
        "",
        "../outside",
        "memphia",
        "/root",
        "drive:folder",
        "line\nname",
    ] {
        previous_profile(&lab, invalid);
        lab.run(&["init"], "", 1);
    }
    assert!(!lab.temp.path().join("data/memphia.db").exists());
}

#[test]
fn legacy_project_keeps_its_memory_exclusion_and_export() {
    let lab = Lab::new();
    lab.json(&["init"]);
    lab.add(BODY);
    lab.json(&["export", "../legacy.json"]);
    previous_profile(&lab, "sample");
    let file = lab.temp.path().join("legacy.json");
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("memphia_export"));
    fs::write(&file, text.replace("memphia_export", "sample_export")).unwrap();
    let other = Lab::new();
    previous_profile(&other, "sample");
    other.json(&["init"]);
    assert_eq!(
        other.json(&["import", file.to_str().unwrap()])["proposals"],
        json!([1])
    );
    assert_eq!(other.json(&["rules"]), json!([]));

    let data = lab.temp.path().join("data");
    let git = lab.repo.join(".git");
    fs::rename(data.join("memphia.db"), data.join("sample.db")).unwrap();
    fs::rename(git.join("memphia-id"), git.join("sample-id")).unwrap();
    fs::write(git.join("sample-off"), "").unwrap();
    assert_eq!(lab.json(&["status"])["enabled"], false);
    lab.json(&["on"]);
    assert_eq!(lab.json(&["status"])["enabled"], true);
    assert_eq!(lab.json(&["rules"])[0]["body"], BODY);
    assert!(!data.join("memphia.db").exists());
    let old = lab
        .command(&["rules"])
        .env_remove("MEMPHIA_HOME")
        .env("SAMPLE_HOME", data)
        .output()
        .unwrap();
    assert!(old.status.success() && String::from_utf8_lossy(&old.stdout).contains(BODY));
}

#[test]
fn two_blocks_keep_hints_out_of_rules() {
    let lab = Lab::new();
    lab.json(&["init"]);
    lab.add(BODY);
    lab.db()
        .execute_batch(
            "WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<200)
 INSERT INTO memory(project_id,scope,path,body,author,origin,expires_at)
 SELECT 1,'dir','d'||i,'zafiro'||i,'a','b',unixepoch()+1000 FROM n;",
        )
        .unwrap();
    let receipt = lab.json(&["export", "../package.json"]);
    assert_eq!(receipt["exported"], 201);
    let path = lab.temp.path().join("package.json");
    let package: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(package["blocks"].as_array().unwrap().len(), 2);
    assert_eq!(package["blocks"][0][1]["force"], "hint");
    let other = Lab::new();
    other.json(&["init"]);
    let input = path.to_str().unwrap();
    let imported = other.json(&["import", input]);
    assert_eq!(imported["proposals"], json!([1]));
    assert_eq!(imported["hints"], 200);
    assert_eq!(other.json(&["import", input])["already_known"], 201);
    assert_eq!(other.json(&["pending"]).as_array().unwrap().len(), 201);
    assert_eq!(other.json(&["rules"]), json!([]));
    assert_eq!(other.json(&["search", "zafiro1"])["items"], json!([]));
    assert_eq!(other.json(&["memories"])["items"], json!([]));
    assert_eq!(other.json(&["status"])["quarantined_hints"], 200);
    assert_eq!(lab.json(&["remember", "one more"])["evicted"], "m1");
    assert_eq!(lab.json(&["rules"])[0]["body"], BODY);
}
