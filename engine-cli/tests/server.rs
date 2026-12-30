mod common;
use common::*;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, ChildStdout, Stdio},
};

const HINT: &str = "Usa $selected, \"comillas\" y {llaves}";

struct Server {
    child: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
}

impl Server {
    fn start(lab: &Lab, directory: &str) -> Self {
        let mut child = lab
            .command(&["mcp"])
            .current_dir(lab.repo.join(directory))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        Self {
            input: child.stdin.take(),
            output: BufReader::new(child.stdout.take().unwrap()),
            child,
        }
    }
    fn connect(lab: &Lab) -> Self {
        Self::as_client(lab, "claude-code")
    }
    fn as_client(lab: &Lab, client: &str) -> Self {
        let mut server = Self::start(lab, "");
        let answer = server.request(
            "initialize",
            json!({"protocolVersion":"2025-06-18","clientInfo":{"name":client}}),
        );
        assert_eq!(answer["result"]["protocolVersion"], "2025-06-18");
        server
    }
    fn send(&mut self, line: &str) {
        writeln!(self.input.as_mut().unwrap(), "{line}").unwrap();
    }
    fn receive(&mut self) -> Value {
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }
    fn request(&mut self, method: &str, params: Value) -> Value {
        self.send(&json!({"jsonrpc":"2.0","id":7,"method":method,"params":params}).to_string());
        let answer = self.receive();
        assert_eq!(
            (&answer["jsonrpc"], &answer["id"]),
            (&json!("2.0"), &json!(7))
        );
        answer
    }
    fn call(&mut self, tool: &str, arguments: Value) -> (String, bool) {
        let answer = self.request("tools/call", json!({"name":tool,"arguments":arguments}));
        let result = &answer["result"];
        (
            result["content"][0]["text"].as_str().unwrap().into(),
            result["isError"].as_bool().unwrap(),
        )
    }
    fn accepted(&mut self, tool: &str, arguments: Value) -> String {
        let (text, failed) = self.call(tool, arguments);
        assert!(!failed, "{text}");
        text
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.input.take();
        self.child.wait().unwrap();
    }
}

fn setup() -> Lab {
    let lab = Lab::new();
    lab.json(&["init"]);
    fs::create_dir_all(lab.repo.join("src/forms")).unwrap();
    fs::write(lab.repo.join(FILE), "keepSelected();\n").unwrap();
    lab
}

#[test]
fn both_clients_receive_the_form_rule_before_creating_a_file() {
    for (from, to) in [("claude-code", "codex"), ("codex", "claude-code")] {
        let lab = setup();
        lab.add(BODY);
        let mut first = Server::as_client(&lab, from);
        first.accepted(
            "checkpoint",
            json!({"objective":"Terminar formulario","pending":["Validar campo"]}),
        );
        drop(first);
        let mut next = Server::as_client(&lab, to);
        assert!(next.accepted("recall", json!({})).contains("Validar campo"));
        let path = "src/forms/new/order.ts";
        assert!(!lab.repo.join(path).exists());
        let before = next.accepted("recall", json!({"path":path}));
        assert!(before.contains(BODY) && before.contains("matched_dir"));
        assert_eq!(before, lab.json(&["recall", "--path", path])["context"]);
        assert!(
            next.accepted("explain", json!({"id":1,"path":path}))
                .contains("matched_dir")
        );
        fs::create_dir_all(lab.repo.join("src/forms/new")).unwrap();
        fs::write(lab.repo.join(path), "form.selected = value;").unwrap();
    }
}

#[test]
fn session_explanation_tracks_pre_edit_delivery_compaction_and_withdrawal() {
    let lab = setup();
    lab.add(BODY);
    let path = "src/forms/new.ts";
    let state = |session: &str| {
        lab.json(&["explain", "--path", path, "--id", "1", "--session", session])["delivery"]
            .clone()
    };
    let mut server = Server::connect(&lab);
    assert_eq!(state("s"), "not_emitted");
    let before = prompt(&lab, "s", "a", &format!("Crea @{path}"));
    assert!(before.contains(BODY) && before.contains("matched_dir"));
    assert_eq!(state("s"), "already_emitted");
    assert_eq!(state("other"), "not_emitted");
    assert!(
        server
            .accepted("explain", json!({"session":"s","path":path,"id":1}))
            .contains("already_emitted")
    );
    fs::write(lab.repo.join(path), "form.selected = value;").unwrap();
    let edit = json!({"hook_event_name":"PostToolUse","session_id":"s","tool_name":"Write","tool_input":{"file_path":path}});
    assert!(hook_event(&lab, edit.clone()).is_empty());
    lab.json(&["record", "--revise", "1", "Conservar selected"]);
    lab.run(&["review", "--id", "1"], "APROBAR\n", 0);
    assert_eq!(state("s"), "outdated");
    hook_event(
        &lab,
        json!({"hook_event_name":"SessionStart","session_id":"s","source":"compact"}),
    );
    assert_eq!(state("s"), "not_emitted");
    let fresh = prompt(&lab, "s", "b", &format!("Revisa @{path}"));
    assert!(fresh.contains("Conservar selected") && !fresh.contains(BODY));
    lab.json(&["bind", "--id", "1", "--dir", "elsewhere"]);
    lab.run(&["review", "--id", "1"], "APROBAR\n", 0);
    assert!(hook_event(&lab, edit).contains("withdrawn"));
    assert_eq!(state("s"), "withdrawn");
}

#[test]
fn anticipate_a_procedure_without_executing_any_command() {
    let lab = setup();
    let body = "Revisar el entorno local";
    lab.run(
        &[
            "record",
            "--kind",
            "procedure",
            "--force",
            "must",
            "--command",
            "pnpm test",
            "--fragment",
            FILE,
            "keepSelected",
            body,
        ],
        "APROBAR\n",
        0,
    );
    let mut server = Server::connect(&lab);
    let shell = "pnpm test --filter forms";
    let received = server.accepted("recall", json!({"shell":shell}));
    assert!(received.contains(body) && received.contains("matched_command"));
    assert_eq!(received, lab.json(&["recall", "--shell", shell])["context"]);
    assert_eq!(
        lab.json(&["resolve", "--shell", shell])["items"][0]["body"],
        body
    );
    assert!(
        server
            .accepted("explain", json!({"shell":shell,"id":1}))
            .contains("matched_command")
    );
    assert!(
        !server
            .accepted("recall", json!({"shell":"pnpm testamento"}))
            .contains(body)
    );
    assert!(
        server
            .call("recall", json!({"shell":"pnpm test && mkdir unexpected"}))
            .1
    );
    assert!(!lab.repo.join("unexpected").exists());
    for name in ["recall", "explain"] {
        let mut args = json!({"shell":shell,"path":FILE});
        if name == "explain" {
            args["id"] = json!(1);
        }
        assert_eq!(
            server.request("tools/call", json!({"name":name,"arguments":args}))["error"]["code"],
            -32602
        );
    }
}

#[test]
fn direct_rule_precedes_observed_patterns_and_current_task_survives_compaction() {
    let lab = setup();
    let mut agent = Server::connect(&lab);
    let rule = "Nunca uses any en este proyecto";
    agent.accepted("remember", direct_args(&lab, "main", "t", rule));
    agent.accepted("checkpoint", json!({"objective":"Validar formulario"}));
    agent.accepted(
        "checkpoint",
        json!({"task":"other","objective":"Otro trabajo"}),
    );
    for i in 0..12 {
        lab.json(&["remember", &format!("Observation {i} {}", "x".repeat(200))]);
    }
    for source in ["startup", "compact"] {
        let context = hook_event(
            &lab,
            json!({"hook_event_name":"SessionStart","session_id":"fresh","source":source}),
        );
        assert!(context.find(rule).unwrap() < context.find("Validar formulario").unwrap());
        assert!(context.find("Validar formulario").unwrap() < context.find("Observation").unwrap());
        assert!(!context.contains("Otro trabajo"));
        assert_eq!(context.matches("\"force\":\"must\"").count(), 1);
        assert!(context.contains("Unverified hints"));
        assert!(context.len() <= 4200);
    }
    assert!(lab.run(&["recall", "--json"], "", 0).stdout.len() <= 4200);
}

#[test]
fn budget_explains_the_same_omissions_across_clients() {
    let lab = setup();
    for i in 1..=8 {
        lab.add(&format!("Regla {i} {}", "🦀".repeat(75)));
    }
    lab.json(&["remember", "--dir", "src/forms", "Pista sin prioridad"]);
    let mut agent = Server::connect(&lab);
    let context = agent.accepted("recall", json!({"path":FILE}));
    let decision = lab.json(&["resolve", "--path", FILE]);
    assert!(context.contains("Incomplete context") && !context.contains("Pista sin prioridad"));
    assert!(decision["missing_must"].as_u64().unwrap() > 0);
    let explanation = agent.accepted("explain", json!({"id":8,"path":FILE}));
    assert!(explanation.contains("over_budget"));
    assert_eq!(
        lab.json(&["explain", "--id", "8", "--path", FILE])["reason"],
        "over_budget"
    );
    for id in 1..=8 {
        let included = decision["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == id);
        assert_eq!(context.contains(&format!("Regla {id} ")), included);
    }
    let out = lab.run(&["recall", "--path", FILE, "--json"], "", 0);
    assert!(out.stdout.len() <= 4200);
}

fn hook_event(lab: &Lab, mut event: Value) -> String {
    event["cwd"] = json!(lab.repo);
    let output = lab.run(&["claude-hook"], &event.to_string(), 0);
    assert!(output.stderr.is_empty(), "{output:?}");
    if output.stdout.is_empty() {
        return String::new();
    }
    let out: Value = serde_json::from_slice(&output.stdout).unwrap();
    out["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .or_else(|| out["reason"].as_str())
        .unwrap()
        .into()
}
fn memory_only(lab: &Lab, event: Value) -> String {
    delivered(&hook_event(lab, event))
}

fn prompt(lab: &Lab, session: &str, turn: &str, text: &str) -> String {
    hook_event(
        lab,
        json!({"hook_event_name":"UserPromptSubmit","session_id":session,"prompt_id":turn,"prompt":text}),
    )
}

fn ticket(message: &str) -> &str {
    let start = message
        .split_once("capture=")
        .unwrap_or_else(|| panic!("{message}"))
        .1;
    &start[..32]
}

#[test]
fn conversation_without_edits_survives_a_client_change() {
    let lab = Lab::new();
    let rule = "Nunca uses any en este proyecto";
    let decision = "Preferimos SQLite para evitar un servidor";
    let text = format!("{rule}. {decision}.");
    let first = prompt(&lab, "one", "p1", &text);
    assert!(!first.contains("SQLite"));
    let token = ticket(&first);
    assert_eq!(ticket(&prompt(&lab, "one", "p1", &text)), token);
    let mut server = Server::connect(&lab);
    let args = |body: &str| json!({"text":body,"session":"one","turn":"p1","capture":token});
    assert!(server.call("remember", args("Siempre usa any")).1);
    assert!(server.accepted("remember", args(rule)).contains("active"));
    assert!(
        server
            .accepted("remember", args(rule))
            .contains("duplicate")
    );
    let saved = lab.json(&[
        "remember",
        "--session",
        "one",
        "--turn",
        "p1",
        "--capture",
        token,
        decision,
    ]);
    assert_eq!(saved["state"], "active");
    drop(server);
    assert!(hook_event(&lab, json!({"session_id":"one","hook_event_name":"Stop"})).is_empty());
    let next = hook_event(
        &lab,
        json!({"session_id":"two","hook_event_name":"SessionStart","source":"startup"}),
    );
    for expected in [rule, decision, "must", "should", "direct", "claude-code"] {
        assert!(next.contains(expected), "{next}");
    }
    assert!(!next.contains(token));
    let history = lab.json(&["history", "--id", "2"]);
    assert_eq!(history[0]["justification"], "evitar un servidor");
    assert_eq!(history[0]["activation"]["turn_ref"], "p1");
    assert_eq!(history[0]["activation"]["intent"], "decision");
    assert!(history[0]["approved_by"].is_null());
    assert_eq!(
        lab.json(&["resolve", "--path", FILE])["items"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(lab.json(&["memories"])["items"], json!([]));
}

#[test]
fn turns_are_scoped_expire_and_remind_once() {
    let lab = setup();
    let body = "Always preserve the layout";
    let request =
        json!({"session_id":"s","turn_id":"t","hook_event_name":"UserPromptSubmit","prompt":body});
    let message = hook_event(&lab, request.clone());
    let token = ticket(&message);
    let stop = json!({"hook_event_name":"Stop","session_id":"s","turn_id":"t"});
    assert_eq!(ticket(&hook_event(&lab, stop.clone())), token);
    assert!(hook_event(&lab, stop).is_empty());
    let mut server = Server::connect(&lab);
    let args = |session: &str, turn: &str| json!({"session":session,"turn":turn,"capture":token,"text":body});
    let other = prompt(&lab, "other", "t", body);
    assert_ne!(ticket(&other), token);
    assert!(server.call("remember", args("other", "t")).1);
    assert!(server.call("remember", args("s", "wrong")).1);
    let folder = lab.temp.path().join("another");
    git(lab.temp.path(), &["init", "another"]);
    let mut elsewhere = Server::start(&lab, folder.to_str().unwrap());
    assert!(elsewhere.call("remember", args("s", "t")).1);
    git(
        &lab.repo,
        &[
            "-c",
            "user.name=A",
            "-c",
            "user.email=a@example.com",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "init",
        ],
    );
    git(&lab.repo, &["worktree", "add", "--detach", "../linked"]);
    let mut linked = Server::start(&lab, "../linked");
    assert!(linked.call("remember", args("s", "t")).1);
    lab.db()
        .execute(
            "UPDATE capture_turn SET expires=unixepoch()-1 WHERE ticket=?",
            [token],
        )
        .unwrap();
    assert!(server.call("remember", args("s", "t")).1);
    assert!(memory_only(&lab, request.clone()).is_empty());
    prompt(&lab, "other", "later", "Revisa esto");
    assert!(
        server
            .call(
                "remember",
                json!({"text":body,"session":"other","turn":"t","capture":ticket(&other)})
            )
            .1
    );
    assert_eq!(lab.json(&["resolve", "--path", FILE])["items"], json!([]));
    lab.run(&["off"], "", 0);
    assert!(hook_event(&lab, request).is_empty());
    assert!(server.call("remember", args("s", "t")).1);
}

#[test]
fn mixed_requests_prompt_for_hints_without_granting_authority() {
    let lab = Lab::new();
    for (field, body) in [
        (
            "turn_id",
            "Para todo el proyecto usaremos Ocre. Crea README.md.",
        ),
        (
            "prompt_id",
            "Create a file. We will use Ocre for this project.",
        ),
    ] {
        let output = hook_event(
            &lab,
            json!({"hook_event_name":"UserPromptSubmit","session_id":"mixed",field:"t1","prompt":body}),
        );
        assert!(output.contains("memphia remember --decision"));
        assert!(!output.contains("capture=") && !output.contains("Ocre"));
    }
    let long = format!("Usaremos Astro, {}", "contenido ".repeat(60));
    assert!(prompt(&lab, "mixed", "long", &long).contains("decision=true"));
    assert!(!lab.temp.path().join("data").exists());
    for text in [
        "Usaremos AKIA1234567890123456",
        "Usaremos token=abc",
        "No guardes esto. Usaremos Ocre.",
    ] {
        assert!(prompt(&lab, "mixed", "t2", text).is_empty(), "{text}");
    }
    assert!(
        prompt(&lab, "mixed", "t3", "Usaremos Ocre. Crea README.md.").contains("decision=true")
    );
    assert!(lab.json(&["rules"]).as_array().unwrap().is_empty());
}

#[test]
fn weak_or_excluded_turns_do_not_activate() {
    let lab = setup();
    let mut server = Server::connect(&lab);
    let body = "Preferimos SQLite";
    let weak = hook_event(
        &lab,
        json!({"session_id":"s","hook_event_name":"UserPromptSubmit","prompt":body}),
    );
    assert!(weak.contains("unverified"));
    server.accepted("remember", json!({"text":body,"decision":true}));
    assert_eq!(lab.json(&["resolve", "--path", FILE])["items"], json!([]));
    for text in [
        "Dice «Nunca uses SQL»",
        "Nunca uses SQL en pagos",
        "Nunca uses SQL en src/forms",
        "Siempre usa Redis si hay caché",
        "Esta vez omite las pruebas",
        "Nunca uses SQL por ahora",
        "Preferimos token=abc",
        "No guardes esto. Preferimos PostgreSQL.",
    ] {
        assert!(!prompt(&lab, "s", "t", text).contains("capture="));
    }
    assert!(
        server
            .call(
                "remember",
                json!({"text":"PostgreSQL","decision":true,"session":"s"})
            )
            .1
    );
    assert!(
        server
            .call(
                "checkpoint",
                json!({"objective":"PostgreSQL","session":"s"})
            )
            .1
    );
    lab.db()
        .execute(
            "UPDATE capture_turn SET expires=unixepoch()-1 WHERE state='blocked'",
            [],
        )
        .unwrap();
    assert!(
        server
            .call(
                "remember",
                json!({"text":"PostgreSQL","decision":true,"session":"s"})
            )
            .1
    );
    assert!(hook_event(&lab, json!({"hook_event_name":"Stop","session_id":"s"})).is_empty());
    assert_eq!(
        lab.json(&["memories"])["items"].as_array().unwrap().len(),
        1
    );
}

#[test]
fn possible_replacement_cannot_displace_current_decision() {
    let lab = setup();
    let mut server = Server::connect(&lab);
    for (turn, body, failed) in [
        ("a", "Preferimos SQLite", false),
        ("b", "Preferimos PostgreSQL", true),
    ] {
        let message = prompt(&lab, "s", turn, body);
        let result = server.call(
            "remember",
            json!({"text":body,"session":"s","turn":turn,"capture":ticket(&message)}),
        );
        assert_eq!(result.1, failed, "{result:?}");
    }
    assert!(
        server
            .call(
                "remember",
                json!({"text":"Preferimos PostgreSQL","decision":true})
            )
            .1
    );
    let recalled = server.accepted("recall", json!({}));
    assert!(recalled.contains("SQLite") && !recalled.contains("PostgreSQL"));
    assert_eq!(lab.json(&["search", "PostgreSQL"])["items"], json!([]));
}

#[test]
fn independent_rules_accumulate_but_an_opposite_rule_is_withheld() {
    let lab = setup();
    let mut server = Server::connect(&lab);
    for (turn, text, failed) in [
        ("a", "Never use Go", false),
        ("b", "Always run tests", false),
        ("c", "Always use Go", true),
    ] {
        let message = prompt(&lab, "s", turn, text);
        let args = json!({"session":"s","turn":turn,"capture":ticket(&message),"text":text});
        assert_eq!(server.call("remember", args).1, failed);
    }
    let context = server.accepted("recall", json!({}));
    assert!(context.contains("Never use Go") && context.contains("Always run tests"));
    assert!(!context.contains("Always use Go"));
}

#[test]
fn two_clients_can_preserve_distinct_fields_without_weakening_prohibitions() {
    for (first, second, opposite, qualified) in [
        (
            "Siempre conserva el campo selNube47",
            "Siempre conserva el campo selRio83",
            "Nunca conserves el campo selNube47",
            "Siempre conserva el campo selOtro exclusivamente",
        ),
        (
            "Always keep the field order_id",
            "Always keep the field product_id",
            "Never keep the field order_id",
            "Always keep the field status instead",
        ),
    ] {
        let lab = setup();
        let mut server = Server::connect(&lab);
        let observed = prompt(&lab, "claude", "first", first);
        server.accepted(
            "remember",
            json!({"session":"claude","turn":"first","capture":ticket(&observed),"text":first}),
        );
        for (turn, text, failed) in [
            ("second", second, false),
            ("third", opposite, true),
            ("fourth", qualified, true),
        ] {
            let observed = hook_event(
                &lab,
                json!({"hook_event_name":"UserPromptSubmit","session_id":"codex","turn_id":turn,"prompt":text}),
            );
            let args =
                json!({"session":"codex","turn":turn,"capture":ticket(&observed),"text":text});
            assert_eq!(server.call("remember", args).1, failed, "{text}");
        }
        let rules = lab.json(&["rules"]);
        assert_eq!(rules.as_array().unwrap().len(), 2);
        assert_eq!(rules[0]["activation"]["client"], "claude-code");
        assert_eq!(rules[1]["activation"]["client"], "codex");
        let fresh = hook_event(
            &lab,
            json!({"hook_event_name":"SessionStart","session_id":"fresh","source":"startup"}),
        );
        assert!(fresh.contains(first) && fresh.contains(second));
        assert!(!fresh.contains(opposite) && !fresh.contains(qualified));
    }
}

#[test]
fn ambiguous_preferences_in_one_turn_do_not_both_activate() {
    let lab = setup();
    let mut server = Server::connect(&lab);
    let message = prompt(&lab, "s", "p", "Preferimos SQLite. Preferimos PostgreSQL.");
    let args =
        |text: &str| json!({"session":"s","turn":"p","capture":ticket(&message),"text":text});
    server.accepted("remember", args("Preferimos SQLite"));
    assert!(server.call("remember", args("Preferimos PostgreSQL")).1);
    assert_eq!(lab.json(&["search", "PostgreSQL"])["items"], json!([]));
}

#[test]
fn two_preferences_one_turn_and_retry_after_failed_commit() {
    let lab = setup();
    let first = "We prefer SQLite for storage";
    let second = "We prefer Rust for development";
    let event = json!({"hook_event_name":"UserPromptSubmit","session_id":"x","turn_id":"t","prompt":format!("{first}. {second}.")});
    let message = hook_event(&lab, event);
    let token = ticket(&message);
    let args = |text: &str| json!({"session":"x","turn":"t","capture":token,"text":text});
    let mut server = Server::connect(&lab);
    let db = lab.db();
    db.execute_batch("CREATE TRIGGER interrupt BEFORE UPDATE OF unit ON capture_item BEGIN SELECT RAISE(ABORT,'test'); END;").unwrap();
    assert!(server.call("remember", args(first)).1);
    assert_eq!(lab.json(&["search", "SQLite"])["items"], json!([]));
    db.execute_batch("DROP TRIGGER interrupt").unwrap();
    let mut clients = [Server::connect(&lab), Server::connect(&lab)];
    for client in &mut clients {
        client.send(&json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"remember","arguments":args(first)}}).to_string());
    }
    let receipts = clients.each_mut().map(|client| {
        client.receive()["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_owned()
    });
    assert_eq!(receipts.iter().filter(|s| s.contains("active")).count(), 1);
    assert_eq!(
        receipts.iter().filter(|s| s.contains("duplicate")).count(),
        1
    );
    let stop = json!({"hook_event_name":"Stop","session_id":"x","turn_id":"t"});
    assert_eq!(ticket(&hook_event(&lab, stop.clone())), token);
    server.accepted("remember", args(second));
    assert!(hook_event(&lab, stop).is_empty());
    let context = server.accepted("recall", json!({}));
    assert!(context.contains(first) && context.contains(second) && context.contains("codex"));
}

#[test]
fn opt_out_and_changed_prompts_invalidate_tickets() {
    let lab = setup();
    let body = "Never use any";
    let mut server = Server::connect(&lab);
    let args =
        |turn: &str, token: &str| json!({"session":"s","turn":turn,"capture":token,"text":body});
    let first = prompt(&lab, "s", "same", body);
    assert!(!prompt(&lab, "s", "same", "Always use any").contains("capture="));
    assert!(server.call("remember", args("same", ticket(&first))).1);
    let second = prompt(&lab, "s", "other", body);
    prompt(&lab, "s", "private", "Do not save this");
    assert!(server.call("remember", args("other", ticket(&second))).1);
    let third = prompt(&lab, "s", "fresh", body);
    lab.run(&["off"], "", 0);
    lab.run(&["on"], "", 0);
    assert!(server.call("remember", args("fresh", ticket(&third))).1);
    assert_eq!(lab.json(&["resolve", "--path", FILE])["items"], json!([]));
}

#[test]
fn speaks_the_protocol() {
    let lab = setup();
    let mut server = Server::start(&lab, "");
    let answer = server.request("initialize", json!({"protocolVersion":"1999-01-01"}));
    assert_eq!(answer["result"]["protocolVersion"], "2025-11-25");
    server.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    server.send("");
    assert_eq!(server.request("ping", json!({}))["result"], json!({}));
    let tools = server.request("tools/list", json!({}))["result"]["tools"].clone();
    let names: Vec<_> = tools
        .as_array()
        .unwrap()
        .iter()
        .map(|t| &t["name"])
        .collect();
    assert_eq!(
        names,
        [
            "remember",
            "checkpoint",
            "recall",
            "search",
            "resume",
            "explain",
            "propose"
        ]
    );
    assert_eq!(server.request("other", json!({}))["error"]["code"], -32601);
    for params in [
        json!({"name":"forget","arguments":{}}),
        json!({"name":"remember","arguments":{"text":"a","json":true}}),
        json!({"name":"explain","arguments":{"id":1}}),
    ] {
        assert_eq!(
            server.request("tools/call", params)["error"]["code"],
            -32602
        );
    }
    let wrong = server.request(
        "tools/call",
        json!({"name":"search","arguments":{"query":"a"}}),
    );
    let reason = wrong["error"]["message"].as_str().unwrap();
    assert!(reason.contains("Required: text."), "{reason}");
    server.send("{broken");
    assert_eq!(server.receive()["error"]["code"], -32700);
}

#[test]
fn saves_and_recalls_like_the_command_line() {
    let lab = setup();
    let mut server = Server::connect(&lab);
    let evidence = format!("{FILE}:1");
    server.accepted(
        "remember",
        json!({"text":HINT,"dir":"src/forms","evidence":[evidence]}),
    );
    server.accepted("remember", json!({"text":"--project","decision":true}));
    let origins: Vec<String> = lab
        .db()
        .prepare("SELECT origin FROM memory")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(
        origins
            .iter()
            .all(|origin| origin.starts_with("claude-code · "))
    );

    lab.add(BODY);
    for path in [Some(FILE), None] {
        let mut arguments = vec!["recall"];
        arguments.extend(path.map(|_| "--path"));
        arguments.extend(path);
        let printed = lab.json(&arguments)["context"].clone();
        let recalled = server.accepted("recall", json!({"path":path}));
        assert_eq!(recalled, printed);
        assert_eq!(recalled.contains("--project"), path.is_none());
        assert!(recalled.contains(HINT));
        assert_eq!(recalled.contains(BODY), path.is_some());
    }
    assert!(
        server
            .accepted("search", json!({"text":"llaves"}))
            .contains(HINT)
    );
    assert!(
        server
            .accepted("explain", json!({"id":1,"path":FILE}))
            .contains("r1")
    );
}

#[test]
fn a_task_passes_from_one_client_to_another() {
    let lab = setup();
    let mut first = Server::connect(&lab);
    first.accepted(
        "checkpoint",
        json!({"objective":"Arreglar formulario","pending":["Falta clave"],"path":[FILE]}),
    );
    drop(first);
    let mut second = Server::start(&lab, "src/forms");
    assert!(second.accepted("recall", json!({})).contains("Falta clave"));
    assert!(
        second
            .accepted("resume", json!({}))
            .contains("Arreglar formulario")
    );
    let (_, failed) = second.call(
        "checkpoint",
        json!({"expected_version":1,"done":true,"pending":["Falta clave"]}),
    );
    assert!(failed);
    second.accepted(
        "checkpoint",
        json!({"expected_version":1,"done":true,"pending":[],"check":["Pasa"]}),
    );
    assert!(!second.accepted("recall", json!({})).contains("Falta clave"));
}

#[test]
fn proposals_wait_for_a_person() {
    let lab = setup();
    let mut server = Server::connect(&lab);
    let proposal = json!({"text":"Regla nueva","kind":"constraint","force":"must","project":true});
    assert!(server.accepted("propose", proposal).contains("proposal"));
    assert!(!server.accepted("recall", json!({})).contains("Regla nueva"));
}

#[test]
fn failures_reach_the_client_and_the_server_goes_on() {
    let lab = Lab::new();
    let mut server = Server::connect(&lab);
    assert_eq!(server.accepted("recall", json!({})), "No saved context.");
    let (_, failed) = server.call(
        "remember",
        json!({"text":"a","decision":true,"dir":"../outside"}),
    );
    assert!(failed);
    let (_, failed) = server.call("remember", json!({"text":"a","replace":"nothing"}));
    assert!(failed);
    server.accepted("remember", json!({"text":"Sirve","decision":true}));
}

#[test]
fn codex_edits_are_reminded_once() {
    let lab = setup();
    let hook = |name: &str, extra: Value| {
        let mut event =
            json!({"hook_event_name":name,"session_id":"s","cwd":lab.repo,"turn_id":"t"});
        event
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        String::from_utf8(lab.run(&["claude-hook"], &event.to_string(), 0).stdout).unwrap()
    };
    assert!(hook("SessionStart", json!({"source":"startup"})).is_empty());
    let patch = json!({"tool_name":"apply_patch","tool_input":{"command":"*** Begin Patch"},"tool_response":"ok"});
    assert!(hook("PostToolUse", patch).is_empty());
    let reminder = hook("Stop", json!({"stop_hook_active":false}));
    let reminder: Value = serde_json::from_str(&reminder).unwrap();
    assert_eq!(reminder["decision"], "block");
    assert!(
        reminder["reason"]
            .as_str()
            .unwrap()
            .contains("memphia tool remember")
    );
    assert!(hook("Stop", json!({"stop_hook_active":false})).is_empty());
}

#[test]
fn default_data_folder_is_shared_by_every_client() {
    let lab = Lab::new();
    let user = lab.temp.path().join("user");
    fs::create_dir(&user).unwrap();
    let status = lab
        .command(&["init"])
        .env_remove("MEMPHIA_HOME")
        .env("LOCALAPPDATA", lab.temp.path().join("private"))
        .env(if cfg!(windows) { "USERPROFILE" } else { "HOME" }, &user)
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    assert!(user.join(".memphia/memphia.db").is_file());
}

#[test]
fn mcp_refuses_missing_project_and_indirect_deletion() {
    let lab = setup();
    let output = lab
        .command(&["mcp"])
        .env("CLAUDE_PROJECT_DIR", lab.repo.join("missing"))
        .output()
        .unwrap();
    assert!(!output.status.success());
    let mut server = Server::connect(&lab);
    assert!(
        server
            .call("remember", json!({"text":"El formulario usa save"}))
            .1
    );
    server.accepted(
        "remember",
        json!({"decision":true,"text":"Mantener compatibilidad"}),
    );
    assert!(
        server
            .call(
                "remember",
                json!({"decision":true,"text":"Otro","replace":"m1"})
            )
            .1
    );
    assert_eq!(
        lab.json(&["memories"])["items"][0]["body"],
        "Mantener compatibilidad"
    );
}

#[test]
fn mcp_clears_only_explicit_lists() {
    let lab = setup();
    let mut server = Server::connect(&lab);
    server.accepted("checkpoint",json!({"objective":"Terminar","pending":["Paso antiguo"],"blocker":["Acceso"],"check":["Verificado"]}));
    server.accepted(
        "checkpoint",
        json!({"expected_version":1,"pending":[],"blocker":[]}),
    );
    let resumed = server.accepted("resume", json!({}));
    assert!(
        resumed.contains("Verificado")
            && !resumed.contains("Paso antiguo")
            && !resumed.contains("Acceso")
    );
}

#[test]
fn unidentified_mcp_save_cannot_silence_a_different_session() {
    let lab = setup();
    let hook = |event: &str| {
        lab.run(&["claude-hook"],&json!({"cwd":lab.repo,"hook_event_name":event,"session_id":"A","tool_name":"apply_patch"}).to_string(),0)
    };
    hook("PostToolUse");
    let mut server = Server::connect(&lab);
    server.accepted("remember", json!({"text":"Decisión de B","decision":true}));
    assert!(!hook("Stop").stdout.is_empty());
}

fn direct_args(lab: &Lab, session: &str, turn: &str, text: &str) -> Value {
    let message = prompt(lab, session, turn, text);
    json!({"session":session,"turn":turn,"text":text,"capture":ticket(&message)})
}

#[test]
fn correction_preserves_history_and_renews_a_duplicate_once() {
    let lab = setup();
    let mut server = Server::connect(&lab);
    let first = "Preferimos SQLite para evitar un servidor";
    server.accepted("remember", direct_args(&lab, "a", "p1", first));
    let again = direct_args(&lab, "a", "p2", first);
    server.accepted("remember", again.clone());
    server.accepted("remember", again);
    let change = direct_args(
        &lab,
        "b",
        "p1",
        "Cambiamos de SQLite a PostgreSQL porque necesitamos concurrencia",
    );
    let mut forged = change.clone();
    forged["text"] = json!("Cambiamos de SQLite a MySQL");
    assert!(server.call("remember", forged).1);
    server.accepted("remember", change.clone());
    server.accepted("remember", change);
    let history = lab.json(&["history", "--id", "1"]);
    assert_eq!(history.as_array().unwrap().len(), 2);
    assert_eq!(history[0]["state"], "superseded");
    assert_eq!(history[0]["reaffirmations"]["count"], 1);
    assert_eq!(history[1]["base"], 1);
    assert_eq!(history[1]["justification"], "necesitamos concurrencia");
    assert_eq!(history[1]["activation"]["cause"], "direct");
    assert_eq!(lab.json(&["search", "SQLite"])["items"], json!([]));
    assert_eq!(
        lab.json(&["search", "PostgreSQL"])["items"][0]["revision"],
        2
    );
    let context = server.accepted("recall", json!({}));
    assert!(context.contains("PostgreSQL") && !context.contains("SQLite"));
}

#[test]
fn concurrent_corrections_share_the_same_base_and_only_one_wins() {
    let lab = setup();
    let mut servers = [Server::connect(&lab), Server::connect(&lab)];
    servers[0].accepted(
        "remember",
        direct_args(&lab, "start", "a", "Preferimos SQLite"),
    );
    let changes = [
        direct_args(&lab, "one", "b", "Cambiamos de SQLite a PostgreSQL"),
        direct_args(&lab, "two", "b", "Cambiamos de SQLite a MySQL"),
    ];
    for (client, args) in servers.iter_mut().zip(changes) {
        client.send(&json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"remember","arguments":args}}).to_string());
    }
    let errors = servers
        .each_mut()
        .map(|s| s.receive()["result"]["isError"].as_bool().unwrap());
    assert_ne!(errors[0], errors[1]);
    let history = lab.json(&["history", "--id", "1"]);
    assert_eq!(history.as_array().unwrap().len(), 2);
    assert_eq!(lab.json(&["conflicts"])[0]["reason"], "stale_base");
    let loser = if errors[0] { "PostgreSQL" } else { "MySQL" };
    assert_eq!(lab.json(&["search", loser])["items"], json!([]));
}

#[test]
fn temporary_exception_follows_only_the_active_branch_task() {
    let lab = setup();
    git(
        &lab.repo,
        &[
            "-c",
            "user.name=A",
            "-c",
            "user.email=a@example.com",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "init",
        ],
    );
    let mut server = Server::connect(&lab);
    let rule = "Siempre ejecuta las pruebas";
    server.accepted("remember", direct_args(&lab, "s", "a", rule));
    let skip = "Esta vez omite las pruebas";
    assert!(!prompt(&lab, "s", "b", skip).contains("capture="));
    git(&lab.repo, &["checkout", "-b", "feature/forms"]);
    lab.json(&["checkpoint", "--objective", "demo"]);
    let stale = direct_args(&lab, "s", "old", skip);
    lab.json(&[
        "checkpoint",
        "--expected-version",
        "1",
        "--progress",
        "progress",
    ]);
    assert!(server.call("remember", stale).1);
    assert_eq!(lab.json(&["conflicts"])[0]["reason"], "stale_base");
    let args = direct_args(&lab, "s", "c", skip);
    server.accepted("remember", args);
    assert_eq!(lab.json(&["resolve", "--path", FILE])["items"], json!([]));
    assert_eq!(
        lab.json(&["explain", "--id", "1", "--path", FILE])["reason"],
        "task_exception"
    );
    let shown = || String::from_utf8(lab.run(&["rules"], "", 0).stdout).unwrap();
    assert_eq!(
        shown().trim_end(),
        format!("#1 r1 {rule} · en pausa en esta rama hasta terminar la tarea")
    );
    assert_eq!(lab.json(&["rules"]), json!([]));
    assert!(!server.accepted("recall", json!({})).contains(rule));
    git(&lab.repo, &["worktree", "add", "--detach", "../peer"]);
    let mut other = Server::start(&lab, "../peer");
    assert!(other.accepted("recall", json!({})).contains(rule));
    git(&lab.repo, &["checkout", "-b", "feature-forms"]);
    assert!(server.accepted("recall", json!({})).contains(rule));
    git(&lab.repo, &["checkout", "feature/forms"]);
    assert!(!server.accepted("recall", json!({})).contains(rule));
    lab.json(&["checkpoint", "--done", "--expected-version", "2"]);
    assert!(shown().starts_with("#1 r1 [must"));
    assert!(server.accepted("recall", json!({})).contains(rule));
    assert_eq!(
        lab.json(&["history", "--id", "1"])
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn ambiguous_or_manual_targets_are_kept_and_explained() {
    let lab = setup();
    let mut server = Server::connect(&lab);
    for (turn, reason) in [("a", "insufficient_authority"), ("b", "ambiguous_target")] {
        lab.run(
            &[
                "record",
                "--kind",
                "constraint",
                "--force",
                "should",
                "--project",
                &format!("Preferimos SQLite para {turn}"),
            ],
            "APROBAR\n",
            0,
        );
        let args = direct_args(&lab, "s", turn, "Cambiamos de SQLite a PostgreSQL");
        assert!(server.call("remember", args.clone()).1);
        assert!(server.call("remember", args).1);
        let conflicts = lab.json(&["conflicts"]);
        assert_eq!(conflicts[0]["reason"], reason);
        assert_eq!(
            conflicts.as_array().unwrap().len(),
            if turn == "a" { 1 } else { 2 }
        );
        assert_eq!(lab.json(&["search", "PostgreSQL"])["items"], json!([]));
        assert_eq!(lab.json(&["history", "--id", "1"])[0]["state"], "active");
    }
}
