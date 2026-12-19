mod common;
use common::*;
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn setup() -> (Lab, Value) {
    let lab = Lab::new();
    lab.json(&["init"]);
    assert_eq!(
        lab.db()
            .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
            .unwrap(),
        12
    );
    fs::create_dir_all(lab.repo.join("src/forms")).unwrap();
    fs::write(lab.repo.join(FILE), "keepSelected();").unwrap();
    let config: Value =
        serde_json::from_slice(&lab.run(&["orca", "config", "--every", "2"], "", 0).stdout)
            .unwrap();
    (lab, config["mcpServers"]["memphia"].clone())
}

fn server(cfg: &Value, cwd: &Path) -> Command {
    let mut cmd = Command::new(cfg["command"].as_str().unwrap());
    cmd.current_dir(cwd)
        .args(
            cfg["args"]
                .as_array()
                .unwrap()
                .iter()
                .map(|a| a.as_str().unwrap()),
        )
        .env("MEMPHIA_HOME", cfg["env"]["MEMPHIA_HOME"].as_str().unwrap())
        .env("CLAUDE_PROJECT_DIR", "invalid-inherited-path");
    cmd
}

fn session(cfg: &Value, cwd: &Path, client: &str, calls: &[(&str, Value)]) -> Vec<Value> {
    let mut child = server(cfg, cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    writeln!(input,"{}",json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"clientInfo":{"name":client},"protocolVersion":"2025-06-18"}})).unwrap();
    for (index, (name, args)) in calls.iter().enumerate() {
        writeln!(input,"{}",json!({"jsonrpc":"2.0","id":index+1,"method":"tools/call","params":{"name":name,"arguments":args}})).unwrap();
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{output:?}"
    );
    let rows: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|l| {
            let row: Value = serde_json::from_str(l).unwrap();
            assert!(row.get("error").is_none(), "{row}");
            row["result"].clone()
        })
        .collect();
    assert_eq!(rows.len(), calls.len() + 1);
    rows
}

#[test]
fn both_orca_accounts_receive_a_rule_before_the_first_write() {
    for (from, to) in [
        ("codex-account-A", "claude-account-B"),
        ("claude-account-A", "codex-account-B"),
    ] {
        let (lab, cfg) = setup();
        lab.add(BODY);
        let first = session(
            &cfg,
            &lab.repo,
            from,
            &[(
                "checkpoint",
                json!({"objective":"Terminar formulario","pending":["Validar campo"]}),
            )],
        );
        assert_eq!(first[1]["isError"], false);
        let path = "src/forms/new.ts";
        let next = session(
            &cfg,
            &lab.repo,
            to,
            &[
                ("recall", json!({})),
                ("recall", json!({"path":path})),
                ("explain", json!({"id":1,"path":path})),
            ],
        );
        assert!(
            next[0]["instructions"]
                .as_str()
                .unwrap()
                .contains("before creating")
        );
        assert!(next[1].to_string().contains("Validar campo"));
        assert!(next[2].to_string().contains(BODY));
        assert!(next[3].to_string().contains("matched_dir"));
        assert!(!lab.repo.join(path).exists());
        fs::write(lab.repo.join(path), "form.selected = value;").unwrap();
    }
}

#[test]
fn handoff_between_subscriptions_preserves_tasks_and_removes_account_names() {
    let (lab, cfg) = setup();
    lab.add(BODY);
    let record = json!({"text":"Decisión de prueba","decision":true});
    let first = session(
        &cfg,
        &lab.repo.join("src"),
        "claude-account@example.invalid",
        &[
            ("remember", record.clone()),
            (
                "checkpoint",
                json!({"task":"forms","objective":"Terminar formulario","pending":["Validar campo"],"path":[FILE]}),
            ),
        ],
    );
    assert!(first[2].to_string().contains("version 1"));
    assert_eq!(
        lab.json(&["resume", "--task", "forms"])["author"],
        "orca-claude"
    );
    fs::write(lab.repo.join(FILE), "changed").unwrap();
    let next = session(
        &cfg,
        &lab.repo,
        "codex-subscription-B",
        &[
            ("recall", json!({})),
            ("resume", json!({"task":"forms"})),
            (
                "checkpoint",
                json!({"task":"forms","expected_version":1,"progress":["Validado"],"pending":[]}),
            ),
            ("remember", record),
            ("recall", json!({"path":FILE})),
        ],
    );
    assert!(
        next[0]["instructions"]
            .as_str()
            .unwrap()
            .contains("With changes: 1")
    );
    assert!(!next[0].to_string().contains("Validar campo"));
    assert!(
        next[1].to_string().contains("Validar campo")
            && next[1].to_string().contains("Decisión de prueba")
    );
    assert!(next[2].to_string().contains(FILE));
    assert!(next[3].to_string().contains("version 2"));
    assert!(next[4].to_string().contains("renewed"));
    assert!(next[5].to_string().contains(BODY));
    let stored = lab.json(&["memories"]);
    assert_eq!(stored["items"].as_array().unwrap().len(), 1);
    assert!(
        stored["items"][0]["origin"]
            .as_str()
            .unwrap()
            .starts_with("orca-codex")
    );
    assert!(!stored.to_string().contains("subscription"));
    let third = session(
        &cfg,
        &lab.repo,
        "another",
        &[
            (
                "checkpoint",
                json!({"task":"forms","expected_version":1,"objective":"Antiguo"}),
            ),
            ("resume", json!({"task":"forms"})),
        ],
    );
    assert!(third[1]["isError"] == true && third[1].to_string().contains("task_conflict"));
    assert!(third[2].to_string().contains("Validado"));
    let report = lab.json(&["orca", "status"]);
    assert_eq!(report["pilot"]["sessions"], 3);
    assert_eq!(report["pilot"]["checkpoints"], 2);
    assert_eq!(report["pilot"]["calls"], 8);
    assert_eq!(report["pilot"]["resumes"], 2);
    assert!(!report.to_string().contains("Validado"));
}

#[test]
fn reject_foreign_project_wrong_home_or_missing_git() {
    let (lab, cfg) = setup();
    lab.run(&["orca", "config", "--every", "0"], "", 2);
    assert!(lab.json(&["orca", "status"])["pilot"].is_null());
    let other = lab.temp.path().join("foreign");
    git(lab.temp.path(), &["init", "foreign"]);
    assert!(
        lab.command(&["init"])
            .current_dir(&other)
            .output()
            .unwrap()
            .status
            .success()
    );
    for path in [other.as_path(), lab.temp.path()] {
        let out = server(&cfg, path).output().unwrap();
        assert!(!out.status.success() && out.stdout.is_empty());
    }
    let different = lab.temp.path().join("private");
    assert!(
        lab.command(&["init"])
            .env("MEMPHIA_HOME", &different)
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(
        !server(&cfg, &lab.repo)
            .env("MEMPHIA_HOME", different)
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn separate_worktrees_share_memory_but_not_tasks_or_counters() {
    let (lab, cfg) = setup();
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
    session(
        &cfg,
        &lab.repo,
        "Claude",
        &[
            ("checkpoint", json!({"task":"todo","objective":"Privado"})),
            ("remember", json!({"text":"Compartido","decision":true})),
        ],
    );
    let other = session(
        &cfg,
        &lab.temp.path().join("b"),
        "Codex",
        &[("recall", json!({})), ("resume", json!({"task":"todo"}))],
    );
    assert!(
        other[1].to_string().contains("Compartido") && !other[1].to_string().contains("Privado")
    );
    assert_eq!(other[2]["isError"], true);
    assert_eq!(lab.json(&["orca", "status"])["pilot"]["sessions"], 1);
}

#[test]
fn cadence_skips_failed_calls_and_resets_at_checkpoint() {
    let (lab, cfg) = setup();
    let result = session(
        &cfg,
        &lab.repo,
        "other",
        &[
            ("recall", json!({})),
            ("resume", json!({"task":"absent"})),
            ("checkpoint", json!({"task":"a","objective":"Continuar"})),
            ("recall", json!({})),
            ("search", json!({"text":"forms"})),
        ],
    );
    assert_eq!(result[2]["isError"], true);
    assert_eq!(result[4]["content"].as_array().unwrap().len(), 1);
    assert!(
        result[5]["content"][1]["text"]
            .as_str()
            .unwrap()
            .contains("checkpoint")
    );
    let status = lab.json(&["orca", "status"]);
    assert_eq!(status["pilot"]["periodic_checks"], 1);
    assert_eq!(status["pilot"]["snapshot"]["pending"], 1);
    assert_eq!(status["pilot"]["snapshot"]["unchecked"], 1);
    assert_eq!(lab.json(&["resume", "--task", "a"])["version"], 1);
}

#[test]
fn periodic_snapshot_and_recovery_do_not_overwrite_user_notes() {
    let (lab, cfg) = setup();
    lab.json(&[
        "checkpoint",
        "--task",
        "forms",
        "--objective",
        "Terminar formulario",
        "--path",
        FILE,
    ]);
    fs::write(lab.repo.join(FILE), "changed").unwrap();
    let result = session(
        &cfg,
        &lab.repo,
        "Codex",
        &[
            ("search", json!({"text":"test"})),
            ("search", json!({"text":"test"})),
        ],
    );
    assert!(
        result[1]["content"][1]["text"]
            .as_str()
            .unwrap()
            .contains("Terminar formulario")
    );
    assert!(!result[2].to_string().contains("Terminar formulario"));
    let status = lab.json(&["orca", "status"]);
    let snapshot = &status["pilot"]["snapshot"];
    assert_eq!(snapshot["tasks"][0]["version"], 1);
    assert_eq!(snapshot["tasks"][0]["changed_paths"], 1);
    assert!(!status.to_string().contains(FILE));
    assert_eq!(lab.json(&["resume", "--task", "forms"])["version"], 1);
}

#[test]
fn two_clients_renew_one_memory_and_keep_one_winning_checkpoint() {
    let (lab, cfg) = setup();
    lab.json(&["checkpoint", "--task", "t", "--objective", "Continuar"]);
    let answers = std::thread::scope(|scope| {
        let run = |client: &str| {
            session(
                &cfg,
                &lab.repo,
                client,
                &[
                    ("remember", json!({"text":"No duplicar","decision":true})),
                    (
                        "checkpoint",
                        json!({"task":"t","expected_version":1,"progress":[client]}),
                    ),
                ],
            )
        };
        let a = scope.spawn(move || run("codex"));
        let b = scope.spawn(move || run("claude"));
        [a.join().unwrap(), b.join().unwrap()]
    });
    assert!(answers.iter().all(|a| a[1]["isError"] == false));
    assert_eq!(
        answers.iter().filter(|a| a[2]["isError"] == false).count(),
        1
    );
    assert_eq!(
        lab.json(&["memories"])["items"].as_array().unwrap().len(),
        1
    );
    assert_eq!(lab.json(&["resume", "--task", "t"])["version"], 2);
    assert_eq!(lab.json(&["orca", "status"])["pilot"]["sessions"], 2);
}

#[test]
fn memphia_cli_and_orca_use_the_same_name() {
    let (lab, cfg) = setup();
    let out = lab.run(&["--version"], "", 0);
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        concat!("memphia ", env!("CARGO_PKG_VERSION"))
    );
    assert!(cfg["env"]["MEMPHIA_HOME"].is_string());
    let messages = session(&cfg, &lab.repo, "codex", &[]);
    assert_eq!(messages[0]["serverInfo"]["name"], "memphia");
}
