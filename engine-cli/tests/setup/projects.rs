use crate::common::{BODY, FILE, Lab, git};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Stdio,
};

const HINT: &str = "Los precios usan céntimos";

fn text(output: &[u8]) -> String {
    String::from_utf8(output.to_vec()).unwrap()
}
fn hook_in(lab: &Lab, directory: &Path, name: &str, extra: Value) -> std::process::Output {
    let mut event = json!({"hook_event_name":name,"session_id":"s","cwd":directory});
    event
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    let mut child = lab
        .command(&["claude-hook"])
        .current_dir(directory)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(event.to_string().as_bytes()).unwrap();
    drop(input);
    child.wait_with_output().unwrap()
}
fn hook(lab: &Lab, name: &str, extra: Value) -> String {
    let output = hook_in(lab, &lab.repo, name, extra);
    assert!(output.stderr.is_empty(), "{output:?}");
    text(&output.stdout)
}
/// Answers of one server session to the given calls, after the tool list.
fn server(lab: &Lab, directory: &Path, project: Option<&Path>, calls: &[Value]) -> Vec<Value> {
    let mut command = lab.command(&["mcp"]);
    if let Some(project) = project {
        command.env("CLAUDE_PROJECT_DIR", project);
    }
    let mut child = command
        .current_dir(directory)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let initialize =
        json!({"protocolVersion":"2025-06-18","clientInfo":{"name":"codex","version":"1"}});
    writeln!(
        input,
        "{}",
        json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":initialize})
    )
    .unwrap();
    writeln!(
        input,
        "{}",
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list"})
    )
    .unwrap();
    for (index, call) in calls.iter().enumerate() {
        writeln!(
            input,
            "{}",
            json!({"jsonrpc":"2.0","id":index+2,"method":"tools/call","params":call})
        )
        .unwrap();
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    text(&output.stdout)
        .lines()
        .skip(1)
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}
fn offered(answers: &[Value]) -> usize {
    answers[0]["result"]["tools"].as_array().unwrap().len()
}
fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_folder(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}
fn commit(directory: &Path) {
    git(
        directory,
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
fn recall(lab: &Lab) -> String {
    text(&lab.run(&["recall"], "", 0).stdout)
}
fn move_repository(lab: &mut Lab, name: &str) -> PathBuf {
    let target = lab.temp.path().join(name);
    fs::rename(&lab.repo, &target).unwrap();
    lab.repo = target.clone();
    target
}

#[test]
fn reading_a_new_repository_writes_nothing() {
    let lab = Lab::new();
    assert_eq!(recall(&lab).trim(), "Sin contexto guardado.");
    for read in [
        &["memories"][..],
        &["search", "precios"],
        &["check"],
        &["resolve", "--path", "a.ts"],
    ] {
        lab.run(read, "", 0);
    }
    lab.run(&["resume", "--task", "x"], "", 1);
    assert!(hook(&lab, "SessionStart", json!({"source":"startup"})).is_empty());
    assert!(hook(&lab, "Stop", json!({})).is_empty());
    let calls = [json!({"name":"recall","arguments":{}})];
    assert!(
        server(&lab, &lab.repo, None, &calls)[1]
            .to_string()
            .contains("No saved context.")
    );
    assert!(!lab.temp.path().join("data").exists());
    assert!(!lab.repo.join(".git/memphia-id").exists());
}

#[test]
fn saving_creates_the_project() {
    let mut lab = Lab::new();
    lab.run(&["remember", HINT], "", 0);
    assert!(lab.repo.join(".git/memphia-id").is_file());
    assert!(recall(&lab).contains(HINT));

    git(lab.temp.path(), &["init", "second"]);
    lab.repo = lab.temp.path().join("second");
    assert!(!recall(&lab).contains(HINT));
    let calls =
        [json!({"name":"checkpoint","arguments":{"task":"x","objective":"Revisar el formulario"}})];
    assert_eq!(
        server(&lab, &lab.repo, None, &calls)[1]["result"]["isError"],
        false
    );
    assert!(text(&lab.run(&["resume", "--task", "x"], "", 0).stdout).contains("formulario"));
}

#[test]
fn the_first_edit_enables_the_reminder() {
    let lab = Lab::new();
    assert!(hook(&lab, "SessionStart", json!({"source":"startup"})).is_empty());
    let edit = json!({"tool_name":"Write","tool_input":{"file_path":lab.repo.join("a.ts")}});
    assert!(hook(&lab, "PostToolUse", edit).is_empty());
    assert!(lab.repo.join(".git/memphia-id").is_file());
    assert!(hook(&lab, "Stop", json!({})).contains("remember"));
}

#[test]
fn a_moved_repository_keeps_memories_and_tasks() {
    let mut lab = Lab::new();
    commit(&lab.repo);
    let parent = lab.temp.path().to_owned();
    git(&lab.repo, &["worktree", "add", "-b", "other", "../linked"]);
    lab.run(&["remember", HINT], "", 0);
    lab.add(BODY);
    let checkpoint = ["checkpoint", "--task", "x", "--objective"];
    lab.run(&[&checkpoint[..], &["En el principal"]].concat(), "", 0);
    let main = lab.repo.clone();
    lab.repo = parent.join("linked");
    lab.run(&[&checkpoint[..], &["En el enlazado"]].concat(), "", 0);
    lab.repo = main;

    move_repository(&mut lab, "moved");
    let first = hook(&lab, "SessionStart", json!({"source":"startup"}));
    assert!(
        first.contains("moved to another folder") && first.contains(HINT),
        "{first}"
    );
    assert!(!recall(&lab).contains("ha cambiado de carpeta"));
    assert!(text(&lab.run(&["resume", "--task", "x"], "", 0).stdout).contains("principal"));
    git(&lab.repo, &["worktree", "repair"]);
    lab.repo = parent.join("linked");
    assert!(text(&lab.run(&["resume", "--task", "x"], "", 0).stdout).contains("enlazado"));

    lab.repo = parent.join("moved");
    move_repository(&mut lab, "again");
    let rules = lab.json(&["resolve", "--path", FILE]);
    assert_eq!(rules["items"][0]["body"], BODY);
    let projects = "SELECT count(*) FROM project";
    let projects: i64 = lab.db().query_row(projects, [], |row| row.get(0)).unwrap();
    assert_eq!(projects, 1);
    move_repository(&mut lab, "last");
    let notice = recall(&lab);
    assert!(notice.contains("ha cambiado de carpeta") && notice.contains(HINT));
}

#[test]
fn a_copy_starts_empty() {
    let mut lab = Lab::new();
    lab.run(&["remember", HINT], "", 0);
    let copy = lab.temp.path().join("copy");
    copy_folder(&lab.repo, &copy);
    let original = std::mem::replace(&mut lab.repo, copy);
    assert_eq!(recall(&lab).trim(), "Sin contexto guardado.");
    lab.run(&["remember", "Solo en la copia"], "", 0);
    lab.repo = original;
    let text = recall(&lab);
    assert!(text.contains(HINT) && !text.contains("copia"));
}

#[test]
fn an_unclear_move_waits_for_the_person() {
    let mut lab = Lab::new();
    lab.run(&["remember", HINT], "", 0);
    let copy = lab.temp.path().join("copy");
    copy_folder(&lab.repo, &copy);
    lab.repo = copy;
    lab.run(&["remember", "Solo en la copia"], "", 0);
    move_repository(&mut lab, "moved");

    for refused in [&["recall"][..], &["remember", "Otro"], &["init"]] {
        let error = text(&lab.run(refused, "", 1).stderr);
        assert!(
            error.contains("memphia init --project 2") && error.contains("memphia init --new"),
            "{error}"
        );
    }
    let opening = hook(&lab, "SessionStart", json!({"source":"startup"}));
    assert!(opening.contains("memphia init --project 2"), "{opening}");
    assert!(hook(&lab, "Stop", json!({})).is_empty());

    lab.run(&["init", "--project", "9"], "", 1);
    lab.run(&["init", "--project", "2"], "", 0);
    let text = recall(&lab);
    assert!(text.contains("Solo en la copia") && !text.contains(HINT));

    move_repository(&mut lab, "renamed");
    lab.run(&["recall"], "", 1);
    lab.run(&["init", "--new"], "", 0);
    assert_eq!(recall(&lab).trim(), "Sin contexto guardado.");
}

#[test]
fn git_init_during_chat() {
    use std::{
        io::{BufRead, BufReader},
        sync::mpsc,
        time::Duration,
    };
    let mut lab = Lab::new();
    lab.repo = lab.temp.path().join("new project");
    fs::create_dir(&lab.repo).unwrap();
    let mut child = lab
        .command(&["mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let output = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let read = || -> Value {
        serde_json::from_str(&rx.recv_timeout(Duration::from_secs(8)).unwrap()).unwrap()
    };
    writeln!(
        input,
        "{}",
        json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{}})
    )
    .unwrap();
    assert_eq!(
        read()["result"]["capabilities"]["tools"]["listChanged"],
        true
    );
    writeln!(
        input,
        "{}",
        json!({"jsonrpc":"2.0","method":"notifications/initialized"})
    )
    .unwrap();
    let list = json!({"jsonrpc":"2.0","id":1,"method":"tools/list"});
    writeln!(input, "{list}").unwrap();
    assert_eq!(offered(&[read()]), 0);
    git(&lab.repo, &["init"]);
    assert_eq!(read()["method"], "notifications/tools/list_changed");
    writeln!(input, "{list}").unwrap();
    assert_eq!(offered(&[read()]), 7);
    writeln!(input,"{}",json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"remember","arguments":{"text":HINT,"decision":true}}})).unwrap();
    assert_eq!(read()["result"]["isError"], false);
    drop(input);
    assert!(child.wait().unwrap().success());
    assert!(recall(&lab).contains(HINT));
}

#[test]
fn silent_outside_git() {
    let lab = Lab::new();
    let folder = lab.temp.path().join("plain");
    fs::create_dir(&folder).unwrap();
    let edit = json!({"tool_name":"Write","tool_input":{"file_path":folder.join("a.ts")}});
    for (name, extra) in [
        ("SessionStart", json!({"source":"startup"})),
        ("PostToolUse", edit),
        ("Stop", json!({})),
    ] {
        let output = hook_in(&lab, &folder, name, extra);
        assert!(output.status.success() && output.stdout.is_empty() && output.stderr.is_empty());
    }
    assert_eq!(offered(&server(&lab, &folder, None, &[])), 0);
    assert!(!lab.temp.path().join("data").exists());
}

#[test]
fn the_server_starts_from_a_subfolder() {
    let lab = Lab::new();
    let folder = lab.repo.join("src/forms");
    fs::create_dir_all(&folder).unwrap();
    let calls = [json!({"name":"remember","arguments":{"text":HINT,"decision":true}})];
    let answers = server(&lab, &folder, Some(&folder), &calls);
    assert_eq!(offered(&answers), 7);
    assert_eq!(answers[1]["result"]["isError"], false);
    assert!(recall(&lab).contains(HINT));
}

#[test]
fn an_excluded_repository_keeps_its_memory_without_agents() {
    let mut lab = Lab::new();
    commit(&lab.repo);
    git(&lab.repo, &["worktree", "add", "-b", "other", "../linked"]);
    lab.run(&["remember", HINT], "", 0);
    lab.run(&["off"], "", 0);
    lab.run(&["off"], "", 0);
    assert!(text(&lab.run(&["memories"], "", 0).stdout).contains(HINT));
    lab.run(&["remember", "Otro"], "", 1);
    let calls = [json!({"name":"recall","arguments":{}})];
    let main = lab.repo.clone();
    for directory in [main.clone(), lab.temp.path().join("linked")] {
        lab.repo = directory;
        assert!(hook(&lab, "SessionStart", json!({"source":"startup"})).is_empty());
        let answers = server(&lab, &lab.repo, None, &calls);
        assert_eq!(offered(&answers), 0);
        assert!(!answers[1].to_string().contains(HINT));
    }
    lab.repo = main;
    lab.run(&["memories", "--delete", "m1"], "", 0);
    lab.run(&["on"], "", 0);
    lab.run(&["remember", "Otro"], "", 0);
    assert_eq!(offered(&server(&lab, &lab.repo, None, &calls)), 7);
}

#[test]
fn hooks_use_the_given_data_folder() {
    let lab = Lab::new();
    lab.run(&["remember", HINT], "", 0);
    let event = json!({"hook_event_name":"SessionStart","session_id":"s","cwd":lab.repo,"source":"startup"});
    let mut child = lab
        .command(&["claude-hook", "--home"])
        .arg(lab.temp.path().join("data"))
        .env("MEMPHIA_HOME", lab.temp.path().join("wrong"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(event.to_string().as_bytes()).unwrap();
    drop(input);
    assert!(text(&child.wait_with_output().unwrap().stdout).contains(HINT));
}

#[test]
fn nothing_is_saved_while_it_is_off() {
    let lab = Lab::new();
    lab.run(&["remember", "Uno"], "", 0);
    lab.run(&["off"], "", 0);
    for save in [
        &["promote", "--memory", "m1", "--project"][..],
        &["bind", "--id", "1", "--project"],
        &["review", "--id", "1"],
    ] {
        let output = lab.run(save, "", 1);
        assert!(text(&output.stderr).contains("memphia on"), "{output:?}");
    }
    let proposals: i64 = lab
        .db()
        .query_row("SELECT count(*) FROM knowledge", [], |row| row.get(0))
        .unwrap();
    assert_eq!(proposals, 0);
}

#[test]
fn doctor_does_not_move_saved_data() {
    let mut lab = Lab::new();
    lab.run(&["remember", "Uno"], "", 0);
    let place = |lab: &Lab| -> String {
        lab.db()
            .query_row("SELECT common_dir FROM project_location", [], |row| {
                row.get(0)
            })
            .unwrap()
    };
    let before = place(&lab);
    move_repository(&mut lab, "moved");
    let output = lab.command(&["doctor"]).output().unwrap();
    let shown = text(&output.stdout);
    assert!(
        shown.contains("ha cambiado de carpeta") && shown.contains("recuerdos: 1"),
        "{shown}"
    );
    assert_eq!(place(&lab), before);
    assert!(recall(&lab).contains("ha cambiado de carpeta"));
}

#[test]
fn a_known_repository_rejects_another_project() {
    let lab = Lab::new();
    lab.run(&["init"], "", 0);
    lab.run(&["init", "--project", "1"], "", 0);
    for other in [&["init", "--new"][..], &["init", "--project", "5"]] {
        let output = lab.run(other, "", 1);
        assert!(text(&output.stderr).contains("ya usa el proyecto 1"));
    }
}

#[test]
fn silent_in_the_repository_that_contains_the_data() {
    let lab = Lab::new();
    let inside = lab.repo.join(".memphia");
    let output = lab
        .command(&["doctor"])
        .env("MEMPHIA_HOME", &inside)
        .output()
        .unwrap();
    assert!(text(&output.stdout).contains("contiene su carpeta de datos"));
    for (arguments, input) in [
        (
            &["claude-hook"][..],
            json!({"hook_event_name":"SessionStart","session_id":"s1","source":"startup","cwd":lab.repo}),
        ),
        (
            &["mcp"],
            json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}),
        ),
    ] {
        let mut child = lab
            .command(arguments)
            .env("MEMPHIA_HOME", &inside)
            .env_remove("CLAUDE_PROJECT_DIR")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        std::io::Write::write_all(
            &mut child.stdin.take().unwrap(),
            format!("{input}\n").as_bytes(),
        )
        .unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success() && output.stderr.is_empty(),
            "{output:?}"
        );
        assert!(!text(&output.stdout).contains("remember"));
    }
    assert!(!inside.exists());
}

/// A folder with two repositories next to another folder.
fn workspace(lab: &Lab) -> PathBuf {
    let folder = lab.temp.path().join("several");
    for name in ["api", "web"] {
        let repository = folder.join(name);
        fs::create_dir_all(repository.join("src")).unwrap();
        git(&repository, &["init", "-q"]);
    }
    fs::create_dir(folder.join("notes")).unwrap();
    folder
}
fn call(name: &str, arguments: Value) -> Value {
    json!({"name":name,"arguments":arguments})
}
fn content(answer: &Value) -> &str {
    answer["result"]["content"][0]["text"].as_str().unwrap()
}

#[test]
fn workspace_anticipates_a_new_form_only_in_the_selected_repository() {
    let mut lab = Lab::new();
    let folder = workspace(&lab);
    lab.repo = folder.join("web");
    lab.json(&["init"]);
    lab.add(BODY);
    let path = "src/forms/new.ts";
    let answers = server(
        &lab,
        &folder,
        None,
        &[
            call("recall", json!({"repository":"web","path":path})),
            call("recall", json!({"repository":"api","path":path})),
            call(
                "recall",
                json!({"repository":"web","path":"../api/src/forms/new.ts"}),
            ),
        ],
    );
    assert!(content(&answers[1]).contains(BODY));
    assert!(!content(&answers[2]).contains(BODY));
    assert_eq!(answers[3]["result"]["isError"], true);
    assert!(!lab.repo.join(path).exists());
    fs::create_dir_all(lab.repo.join("src/forms")).unwrap();
    fs::write(lab.repo.join(path), "form.selected = value;").unwrap();
}

#[test]
fn a_folder_with_several_repositories_keeps_each_memory_apart() {
    let lab = Lab::new();
    let folder = workspace(&lab);
    let remember = json!({"text":HINT,"decision":true,"repository":"web","dir":"src"});
    let calls = [
        call("remember", remember),
        call("recall", json!({"repository":"web","path":"src/a.ts"})),
        call("recall", json!({"repository":"api","path":"src/a.ts"})),
        call("recall", json!({"path":"src/a.ts"})),
        call("recall", json!({"repository":"../several/web"})),
        call("recall", json!({"repository":"notes"})),
        call("search", json!({"text":"precios","repository":"web"})),
    ];
    let answers = server(&lab, &folder, None, &calls);
    let tools = answers[0]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 7);
    for tool in tools {
        let schema = &tool["inputSchema"];
        assert_eq!(
            schema["properties"]["repository"]["enum"],
            json!(["api", "web"])
        );
        assert!(
            schema["required"]
                .as_array()
                .unwrap()
                .contains(&json!("repository"))
        );
    }
    assert_eq!(answers[1]["result"]["isError"], false, "{}", answers[1]);
    assert!(content(&answers[2]).contains(HINT));
    assert_eq!(content(&answers[3]), "No saved context.");
    for refused in &answers[4..7] {
        assert_eq!(refused["result"]["isError"], true);
        assert!(content(refused).contains("api, web"));
    }
    assert!(content(&answers[7]).contains(HINT));

    let one = server(&lab, &folder.join("web"), None, &[]);
    assert!(!one[0].to_string().contains("repository\""));
}

#[test]
fn a_folder_with_several_repositories_is_announced() {
    let lab = Lab::new();
    let folder = workspace(&lab);
    let start = |source: &str| {
        let output = hook_in(&lab, &folder, "SessionStart", json!({"source":source}));
        assert!(output.stderr.is_empty(), "{output:?}");
        text(&output.stdout)
    };
    let shown = start("startup");
    assert!(shown.contains("web") && shown.contains("repository") && !shown.contains("notes"));
    assert!(start("resume").is_empty());
    let prompt = hook_in(&lab, &folder, "UserPromptSubmit", json!({"prompt":"x"}));
    assert!(quiet(prompt).contains("Say where in repository"));

    let off = lab
        .command(&["off"])
        .current_dir(folder.join("api"))
        .output()
        .unwrap();
    assert!(off.status.success());
    assert!(!start("startup").contains("api"));
    let calls = [call("recall", json!({"repository":"api"}))];
    let answers = server(&lab, &folder, None, &calls);
    assert_eq!(answers[1]["result"]["isError"], true);

    let doctor = |directory: &Path| {
        let mut command = lab.command(&["doctor"]);
        text(&command.current_dir(directory).output().unwrap().stdout)
    };
    assert!(doctor(&folder).contains("· Esta carpeta contiene varios repositorios"));
    assert!(doctor(&folder.join("notes")).contains("no tienen memoria"));
    assert!(!lab.temp.path().join("data").exists());
}

#[test]
fn a_session_starts_with_several_memories_and_names_the_rest() {
    let lab = Lab::new();
    for index in 1..=25 {
        let body = format!("Tema{index} {}", "palabra ".repeat(40));
        lab.run(&["remember", &body], "", 0);
    }
    let start = hook(&lab, "SessionStart", json!({"source":"startup"}));
    for (shown, scope, omitted, more) in [
        (recall(&lab), "[proyecto", "omitidos", "Búscalos con search"),
        (start, "[project", "left out", "Find them with search"),
    ] {
        let whole = shown.matches(scope).count();
        let titles = shown.matches('…').count();
        assert!(whole >= 4 && titles == 10, "{shown}");
        let rest = 25 - whole - titles;
        assert!(shown.contains(&format!("{omitted}: {rest}.")), "{shown}");
        assert!(shown.contains(more));
        assert!(shown.len() <= 4200, "{}", shown.len());
    }
}

fn read_event(file: &Path) -> Value {
    json!({"tool_name":"Read","tool_input":{"file_path":file},
        "tool_response":{"type":"text","file":{"filePath":file}}})
}
fn save(lab: &Lab, repository: &Path, arguments: &[&str]) {
    let output = lab
        .command(arguments)
        .current_dir(repository)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}
/// A workspace where both repositories have memories.
fn remembered(lab: &Lab) -> PathBuf {
    let folder = workspace(lab);
    let web = folder.join("web");
    save(lab, &web, &["remember", "General de web"]);
    save(lab, &web, &["remember", "--dir", "src", "Carpeta de web"]);
    save(
        lab,
        &web,
        &["checkpoint", "--task", "t", "--objective", "Tarea de web"],
    );
    save(lab, &folder.join("api"), &["remember", "General de api"]);
    for name in ["api", "web"] {
        for file in ["a.ts", "b.ts"] {
            fs::write(folder.join(name).join("src").join(file), "x\n").unwrap();
        }
    }
    folder
}
fn quiet(output: std::process::Output) -> String {
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{output:?}"
    );
    text(&output.stdout)
}

#[test]
fn the_first_file_brings_the_memory_of_its_repository() {
    let lab = Lab::new();
    let folder = remembered(&lab);
    let event = |name: &str, extra: Value| quiet(hook_in(&lab, &folder, name, extra));
    let read = |file: &str| event("PostToolUse", read_event(&folder.join(file)));

    let first = read("web/src/a.ts");
    for expected in ["General de web", "Carpeta de web", "Tarea de web"] {
        assert!(first.contains(expected), "{first}");
    }
    assert!(!first.contains("de api"));
    assert!(read("web/src/b.ts").is_empty());
    assert!(read("notes/x.md").is_empty());
    let other = read("api/src/a.ts");
    assert!(other.contains("General de api") && !other.contains("de web"));

    assert!(event("SessionStart", json!({"source":"compact"})).contains("api"));
    assert!(read("web/src/a.ts").contains("General de web"));

    let mut subagent = read_event(&folder.join("api/src/a.ts"));
    subagent["agent_id"] = json!("helper");
    subagent["agent_type"] = json!("Explore");
    assert!(!event("PostToolUse", subagent).contains("General"));
}

#[test]
fn prompts_and_patches_also_tell_the_repository() {
    let lab = Lab::new();
    let folder = remembered(&lab);
    let event = |session: &str, name: &str, mut extra: Value| {
        extra["session_id"] = json!(session);
        quiet(hook_in(&lab, &folder, name, extra))
    };
    let prompt = json!({"prompt":"mira @web/src/a.ts"});
    assert!(event("p", "UserPromptSubmit", prompt).contains("Carpeta de web"));
    let unknown = json!({"prompt":"mira @otra/a.ts y @../fuera.ts"});
    assert!(!event("p", "UserPromptSubmit", unknown).contains("de web"));

    let patch = "*** Begin Patch\n*** Update File: web/src/a.ts\n@@\n-x\n+y\n*** Add File: api/src/new/c.ts\n+z\n*** End Patch\n";
    let patch = json!({"tool_name":"apply_patch","tool_input":{"command":patch},"turn_id":"1"});
    let delivered = event("c", "PostToolUse", patch.clone());
    assert!(delivered.contains("General de web") && !delivered.contains("General de api"));
    let stop = event("c", "Stop", json!({"turn_id":"1"}));
    let stop: Value = serde_json::from_str(&stop).unwrap();
    let reason = stop["reason"].as_str().unwrap();
    assert!(reason.contains("[\"api\",\"web\"]"), "{reason}");
    assert!(event("c", "Stop", json!({"turn_id":"1"})).is_empty());
}

#[test]
fn the_reminder_names_only_what_was_not_saved() {
    let lab = Lab::new();
    let folder = remembered(&lab);
    let event = |name: &str, extra: Value| quiet(hook_in(&lab, &folder, name, extra));
    let edit = |file: &str| {
        let file = folder.join(file);
        json!({"tool_name":"Edit","tool_input":{"file_path":file}})
    };
    assert!(event("Stop", json!({})).is_empty());
    assert!(event("PostToolUse", edit("web/src/a.ts")).contains("General de web"));
    assert!(event("PostToolUse", edit("web/src/b.ts")).is_empty());
    event("PostToolUse", edit("api/src/a.ts"));
    event("SessionStart", json!({"source":"compact"}));
    let saved = json!({"text":"Nuevo","decision":true,"session":"s","repository":"web"});
    let answers = server(&lab, &folder, None, &[call("remember", saved)]);
    assert_eq!(answers[1]["result"]["isError"], false, "{}", answers[1]);
    let stop = event("Stop", json!({}));
    assert!(stop.contains("[\\\"api\\\"]"), "{stop}");
    assert!(event("Stop", json!({})).is_empty());

    save(&lab, &folder.join("api"), &["off"]);
    let after = event("PostToolUse", read_event(&folder.join("api/src/a.ts")));
    assert!(after.is_empty());
}

#[test]
fn a_session_that_moves_into_a_repository_keeps_its_folder() {
    let lab = Lab::new();
    let folder = remembered(&lab);
    let web = folder.join("web");
    let run = |opened: &Path| {
        let mut event = read_event(&web.join("src/a.ts"));
        event["hook_event_name"] = json!("PostToolUse");
        event["session_id"] = json!(opened.file_name().unwrap().to_str().unwrap());
        event["cwd"] = json!(web);
        let mut child = lab
            .command(&["claude-hook"])
            .current_dir(&web)
            .env("CLAUDE_PROJECT_DIR", opened)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        input.write_all(event.to_string().as_bytes()).unwrap();
        drop(input);
        quiet(child.wait_with_output().unwrap())
    };
    assert!(run(&folder).contains("General de web"));
    for opened in [&web, &web.join("src"), &folder.join("api")] {
        let shown = run(opened);
        assert!(shown.contains("Carpeta de web"), "{shown}");
    }
}
