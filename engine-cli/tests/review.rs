//! Decisions can come in any message or answer, from a repository or from the folder around several.
#[allow(dead_code)]
mod common;
use common::*;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Stdio,
};

const ADVICE: &str = "if this message decides";
const REVIEW: &str = "Before you finish, review";

struct Chat<'a> {
    lab: &'a Lab,
    folder: PathBuf,
    session: &'static str,
}
impl Chat<'_> {
    fn event(&self, name: &str, extra: Value) -> String {
        let mut event = json!({"hook_event_name":name,"session_id":self.session,"cwd":self.folder});
        let extra = extra.as_object().unwrap().clone();
        event.as_object_mut().unwrap().extend(extra);
        run(self.lab, &self.folder, &["claude-hook"], &event.to_string())
    }
    fn says(&self, prompt: &str) -> String {
        self.event("UserPromptSubmit", json!({"prompt":prompt}))
    }
    fn stops(&self) -> String {
        self.event("Stop", json!({"stop_hook_active":false}))
    }
    fn uses(&self, tool: &str) -> String {
        self.event("PostToolUse", json!({"tool_name":tool,"tool_input":{}}))
    }
    fn reads(&self, file: &Path) -> String {
        self.event(
            "PostToolUse",
            json!({"tool_name":"Read","tool_input":{"file_path":file},
                "tool_response":{"type":"text","file":{"filePath":file}}}),
        )
    }
    /// Saves through the server, like an agent.
    fn saves(&self, arguments: Value) -> bool {
        let call = json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
            "params":{"name":"remember","arguments":arguments}});
        let answer = run(self.lab, &self.folder, &["mcp"], &format!("{call}\n"));
        let answer: Value = serde_json::from_str(answer.lines().next().unwrap()).unwrap();
        answer["result"]["isError"] == false
    }
}
fn run(lab: &Lab, folder: &Path, arguments: &[&str], input: &str) -> String {
    let mut child = lab
        .command(arguments)
        .current_dir(folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), input.as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{output:?}"
    );
    String::from_utf8(output.stdout).unwrap()
}
fn chat<'a>(lab: &'a Lab, folder: &Path, session: &'static str) -> Chat<'a> {
    Chat {
        lab,
        folder: folder.to_owned(),
        session,
    }
}
/// A folder with two repositories that already keep one memory each.
fn several(lab: &Lab) -> PathBuf {
    let folder = lab.temp.path().join("several");
    for name in ["api", "web"] {
        let repository = folder.join(name);
        fs::create_dir_all(&repository).unwrap();
        git(&repository, &["init", "-q"]);
        fs::write(repository.join("a.ts"), "x\n").unwrap();
        run(
            lab,
            &repository,
            &["remember", &format!("General de {name}")],
            "",
        );
    }
    folder
}

#[test]
fn every_message_asks_for_decisions_in_any_folder() {
    let lab = Lab::new();
    let one = chat(&lab, &lab.repo, "one");
    assert!(one.says("sigue").contains(ADVICE));
    assert!(!lab.temp.path().join("data").exists());
    let folder = several(&lab);
    let many = chat(&lab, &folder, "many");
    for chat in [&one, &many] {
        for text in ["sigue", "sí, hazlo", "Usaremos Ocre. ¿Lo ves?"] {
            let shown = chat.says(text);
            assert!(shown.contains(ADVICE) && !shown.contains("Ocre"), "{shown}");
            assert_eq!(
                shown.contains("Say where in repository"),
                chat.session == "many"
            );
        }
        for text in ["No guardes esto. Usaremos Ocre", "Usaremos token=abc"] {
            assert!(!chat.says(text).contains(ADVICE), "{text}");
        }
    }
    let stored = fs::read(lab.temp.path().join("data/memphia.db")).unwrap();
    assert!(!stored.windows(4).any(|bytes| bytes == b"Ocre"));
}

#[test]
fn an_unsaved_decision_is_reviewed_once_before_finishing() {
    let lab = Lab::new();
    let folder = several(&lab);
    for (folder, session) in [(&folder.join("web"), "one"), (&folder, "many")] {
        let chat = chat(&lab, folder, session);
        chat.says("me quedo con Circuit Board");
        let stop = chat.stops();
        assert!(stop.contains(REVIEW), "{stop}");
        assert!(chat.stops().is_empty());

        chat.says("hazlo siempre");
        assert!(chat.uses("mcp__memphia__remember").is_empty());
        assert!(chat.stops().is_empty());

        chat.says("prefiero Astro");
        let arguments = if session == "one" {
            json!({"text":"Astro","decision":true,"session":session})
        } else {
            json!({"text":"Astro","decision":true,"session":session,"repository":"api"})
        };
        assert!(chat.saves(arguments));
        assert!(chat.stops().is_empty());
    }
}

#[test]
fn messages_without_a_clear_signal_do_not_cost_another_turn() {
    let lab = Lab::new();
    let folder = several(&lab);
    let chat = chat(&lab, &folder, "s");
    for _ in 0..6 {
        assert!(chat.says("sigue").contains(ADVICE));
        assert!(chat.stops().is_empty());
    }
}

#[test]
fn notices_of_the_client_are_not_messages_of_the_person() {
    let lab = Lab::new();
    let folder = several(&lab);
    for (folder, session) in [(&folder.join("web"), "one"), (&folder, "many")] {
        let chat = chat(&lab, folder, session);
        let notice = "<task-notification>\nYou must always decide\n</task-notification>";
        assert!(!chat.says(notice).contains(ADVICE));
        assert!(chat.stops().is_empty());
        assert!(chat.says("hazlo siempre").contains(ADVICE));
        chat.says(notice);
        assert!(chat.stops().contains(REVIEW));
    }
}

#[test]
fn an_answer_to_the_agent_counts_as_a_message() {
    let lab = Lab::new();
    let folder = several(&lab);
    let chat = chat(&lab, &folder, "s");
    for tool in ["AskUserQuestion", "ExitPlanMode"] {
        assert!(chat.uses(tool).contains("the user has just answered"));
        assert!(chat.stops().contains(REVIEW));
    }
    chat.says("no guardes nada de esto");
    assert!(chat.uses("AskUserQuestion").is_empty());
    assert!(chat.stops().is_empty());
}

#[test]
fn asking_not_to_save_holds_in_the_whole_folder() {
    let lab = Lab::new();
    let folder = several(&lab);
    let chat = chat(&lab, &folder, "s");
    chat.says("No guardes esto. Siempre usa Ocre");
    for extra in [json!({"session":"s"}), json!({})] {
        let mut arguments = json!({"text":"Ocre","decision":true,"repository":"web"});
        let extra = extra.as_object().unwrap().clone();
        arguments.as_object_mut().unwrap().extend(extra);
        assert!(!chat.saves(arguments));
    }
    assert!(chat.stops().is_empty());
    let elsewhere = self::chat(&lab, &lab.repo, "other");
    assert!(elsewhere.saves(json!({"text":"Otro","decision":true})));

    chat.says("ahora sí, sigue");
    assert!(chat.saves(json!({"text":"Azul","decision":true,"repository":"web"})));
}

#[test]
fn a_compacted_chat_reviews_its_summary() {
    let lab = Lab::new();
    let folder = several(&lab);
    for (folder, session) in [
        (&lab.repo, "empty"),
        (&folder.join("web"), "one"),
        (&folder, "many"),
    ] {
        let chat = chat(&lab, folder, session);
        for (source, expected) in [("startup", false), ("compact", true)] {
            let shown = chat.event("SessionStart", json!({"source":source}));
            assert_eq!(shown.contains("this chat was compacted"), expected);
        }
    }
}

#[test]
fn a_folder_opens_with_the_memory_of_the_last_repository() {
    let lab = Lab::new();
    let folder = several(&lab);
    let start = |session| {
        let chat = chat(&lab, &folder, session);
        let shown = chat.event("SessionStart", json!({"source":"startup"}));
        assert!(shown.contains("[\\\"api\\\",\\\"web\\\"]"), "{shown}");
        (chat, shown)
    };
    let (first, shown) = start("a");
    assert!(shown.contains("last worked in \\\"web\\\""), "{shown}");
    assert!(shown.contains("General de web") && !shown.contains("General de api"));
    assert!(first.reads(&folder.join("web/a.ts")).is_empty());
    let other = first.reads(&folder.join("api/a.ts"));
    assert!(other.contains("General de api"));

    lab.db()
        .execute(
            "UPDATE hook_epoch SET touched=touched+9 WHERE project_id=1",
            [],
        )
        .unwrap();
    let (_, shown) = start("b");
    assert!(shown.contains("last worked in \\\"api\\\"") && shown.contains("General de api"));
}

#[test]
fn codex_receives_the_review_in_its_own_format() {
    let lab = Lab::new();
    let folder = several(&lab);
    let chat = chat(&lab, &folder, "s");
    let prompt = json!({"prompt":"me quedo con Astro","turn_id":"t"});
    assert!(chat.event("UserPromptSubmit", prompt).contains("session=s"));
    let stop = chat.event("Stop", json!({"turn_id":"t"}));
    let stop: Value = serde_json::from_str(&stop).unwrap();
    assert_eq!(stop["decision"], "block");
    assert!(stop["reason"].as_str().unwrap().contains("session=s"));
}

#[test]
fn advice_arrives_when_the_memory_cannot_be_read() {
    let lab = Lab::new();
    let folder = several(&lab);
    let db = lab.db();
    db.execute_batch("BEGIN EXCLUSIVE").unwrap();
    for (name, extra, expected) in [
        (
            "SessionStart",
            json!({"source":"startup"}),
            "contains several",
        ),
        (
            "UserPromptSubmit",
            json!({"prompt":"mira @web/a.ts"}),
            ADVICE,
        ),
    ] {
        let mut event = json!({"hook_event_name":name,"session_id":"s","cwd":folder});
        let extra = extra.as_object().unwrap().clone();
        event.as_object_mut().unwrap().extend(extra);
        let mut child = lab
            .command(&["claude-hook"])
            .current_dir(&folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        std::io::Write::write_all(&mut input, event.to_string().as_bytes()).unwrap();
        drop(input);
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success() && !output.stderr.is_empty());
        let shown: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert!(shown.to_string().contains(expected), "{shown}");
    }
}

#[test]
fn a_start_that_cannot_finish_still_brings_the_memories() {
    let lab = Lab::new();
    lab.json(&["remember", "Las pruebas usan pnpm"]);
    let db = lab.db();
    db.execute_batch("BEGIN IMMEDIATE").unwrap();
    let event = json!({"hook_event_name":"SessionStart","session_id":"s","cwd":lab.repo,"source":"startup"});
    let output = lab.run(&["claude-hook"], &event.to_string(), 0);
    let shown = String::from_utf8(output.stdout).unwrap();
    assert!(shown.contains("Las pruebas usan pnpm"), "{shown}");
    assert!(!output.stderr.is_empty());
    db.execute_batch("ROLLBACK").unwrap();
    let next = chat(&lab, &lab.repo, "s").says("sigue");
    assert!(next.contains("Las pruebas usan pnpm"), "{next}");
}

#[test]
fn a_memory_with_old_evidence_is_named_until_it_is_renewed_or_corrected() {
    let lab = Lab::new();
    let file = lab.repo.join("a.ts");
    fs::write(&file, "const color = 'ocre'\nconst size = 10\n").unwrap();
    let chat = chat(&lab, &lab.repo, "s");
    for (body, line) in [
        ("El color es ocre", "a.ts:1"),
        ("El ancho es fijo", "a.ts:2"),
    ] {
        assert!(chat.saves(json!({"text":body,"evidence":[line]})));
    }
    let start = || chat.event("SessionStart", json!({"source":"startup"}));
    assert!(!start().contains("held back"));
    let replace =
        |evidence| json!({"text":"El color es azul","evidence":[evidence],"replace":"m1"});
    assert!(!chat.saves(replace("a.ts:1")));

    fs::write(&file, "const color = 'azul'\nconst size = 20\n").unwrap();
    let shown = start();
    assert!(
        shown.contains("changed: 2.") && shown.contains("- m1 El color"),
        "{shown}"
    );
    assert!(!chat.saves(json!({"text":"El color es azul","decision":true,"replace":"m1"})));
    assert!(chat.saves(replace("a.ts:1")));
    assert!(chat.saves(json!({"text":"El ancho es fijo","evidence":["a.ts:2"]})));
    let shown = start();
    assert!(
        !shown.contains("held back") && !shown.contains("ocre"),
        "{shown}"
    );
    assert!(shown.contains("El color es azul") && shown.contains("El ancho es fijo"));
}

#[test]
fn tasks_without_changes_ask_whether_they_are_finished() {
    let lab = Lab::new();
    for task in ["old", "new"] {
        lab.json(&["checkpoint", "--task", task, "--objective", "Probar"]);
    }
    let chat = chat(&lab, &lab.repo, "s");
    let start = || chat.event("SessionStart", json!({"source":"startup"}));
    assert!(!start().contains("No changes in"));
    lab.db()
        .execute(
            "UPDATE work_state SET updated_at=updated_at-8*86400 WHERE task='old'",
            [],
        )
        .unwrap();
    assert!(start().contains("No changes in 7 days: old."));
}
