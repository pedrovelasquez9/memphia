//! `--no-path` is in every call: no test may change the PATH of the person running it.
use crate::common::{Lab, git};
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    process::{Output, Stdio},
};

const CLAUDE_SETTINGS: &str = "{\n  \"model\": \"x\",\n  \"hooks\": {\n    \"Stop\": [\n      {\"hooks\": [{\"type\": \"command\", \"command\": \"other\"}]}\n    ]\n  },\n  \"permissions\": {\"allow\": [\"Bash(ls *)\"], \"deny\": [\"Read(.env)\"]}\n}\n";
const CODEX_HOOKS: &str = "{\n  \"hooks\": {\n    \"SessionStart\": [\n      {\n        \"hooks\": [\n          {\"type\": \"command\", \"command\": \"orca-hook.cmd\"}\n        ]\n      }\n    ]\n  }\n}\n";
const CODEX_CONFIG: &str = "model = 'x'\n[hooks.state]\n[features]\nhooks = true\n";

#[test]
fn legacy_clients_must_be_disconnected_before_installation() {
    for (name, value) in [
        (
            "codex/config.toml",
            "# sample:begin\n[mcp_servers.sample]\n# sample:end\n",
        ),
        (
            "claude/.claude.json",
            r#"{"mcpServers":{"sample":{"args":["mcp"]}}}"#,
        ),
    ] {
        let clients = Clients::new();
        fs::create_dir_all(clients.path("user/.memphia")).unwrap();
        clients.write("user/.memphia/previous-profile", "sample");
        clients.write(name, value);
        let guidance = clients.setup(&[], 1);
        assert!(guidance.contains("setup --remove") && guidance.contains("memphia setup"));
        assert_eq!(clients.read(name), value);
        assert!(!clients.program().exists());
    }
}

struct Clients {
    lab: Lab,
}
impl Clients {
    fn new() -> Self {
        let lab = Lab::new();
        for folder in ["claude", "codex", "user"] {
            fs::create_dir(lab.temp.path().join(folder)).unwrap();
        }
        Self { lab }
    }
    fn path(&self, name: &str) -> PathBuf {
        self.lab.temp.path().join(name)
    }
    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap()
    }
    fn value(&self, name: &str) -> Value {
        serde_json::from_str(&self.read(name)).unwrap()
    }
    fn write(&self, name: &str, text: &str) {
        fs::write(self.path(name), text).unwrap();
    }
    fn setup(&self, extra: &[&str], code: i32) -> String {
        self.plain_setup(&[&["--install", "--allow-tools"], extra].concat(), code)
    }
    fn plain_setup(&self, extra: &[&str], code: i32) -> String {
        let arguments = [&["setup", "--no-path", "--yes"], extra].concat();
        shown(&self.lab.run(&arguments, "", code))
    }
    fn program(&self) -> PathBuf {
        self.path("user/.memphia/bin").join(if cfg!(windows) {
            "memphia.exe"
        } else {
            "memphia"
        })
    }
    fn command(&self) -> String {
        self.program().to_str().unwrap().replace('\\', "/")
    }
    fn calls(&self) -> String {
        fs::read_to_string(self.path("bin/calls.txt")).unwrap_or_default()
    }
    /// What the real client leaves after `claude mcp add`.
    fn registered(&self, command: &str) {
        let data = self.path("data").to_str().unwrap().replace('\\', "/");
        let server =
            json!({"type":"stdio","command":command,"args":["mcp"],"env":{"MEMPHIA_HOME":data}});
        self.write(
            "claude/.claude.json",
            &json!({"mcpServers":{"memphia":server}}).to_string(),
        );
    }
    fn doctor(&self, code: i32) -> String {
        shown(&self.lab.run(&["doctor"], "", code))
    }
}
fn shown(output: &Output) -> String {
    String::from_utf8([&output.stdout[..], &output.stderr].concat()).unwrap()
}

#[test]
fn installs_updates_and_restores() {
    let clients = Clients::new();
    clients.write("claude/settings.json", CLAUDE_SETTINGS);
    clients.write("codex/hooks.json", CODEX_HOOKS);
    clients.write("codex/config.toml", CODEX_CONFIG);
    let shown = clients.setup(&[], 0);
    assert!(
        shown.contains("✓ Claude Code") && shown.contains("✓ Codex") && shown.contains("/hooks")
    );
    assert!(clients.program().is_file() && clients.path("data/memphia.db").is_file());
    let calls = clients.calls();
    assert!(
        calls.contains("mcp add --scope user memphia -e") && calls.contains("MEMPHIA_HOME="),
        "{calls}"
    );

    let settings = clients.value("claude/settings.json");
    let tools = [
        "remember",
        "checkpoint",
        "recall",
        "search",
        "resume",
        "explain",
    ];
    let allowed = settings["permissions"]["allow"].as_array().unwrap();
    assert_eq!(allowed[0], "Bash(ls *)");
    let expected = tools.map(|tool| json!(format!("mcp__memphia__{tool}")));
    assert_eq!(allowed[1..], expected);
    assert_eq!(settings["hooks"]["Stop"][0]["hooks"][0]["command"], "other");
    let command = settings["hooks"]["Stop"][1]["hooks"][0]["command"].clone();
    let command = command.as_str().unwrap();
    assert!(command.starts_with(&format!("\"{}\" claude-hook --home \"", clients.command())));
    assert_eq!(
        settings["hooks"]["PostToolUse"][0]["matcher"],
        "Read|Write|Edit|AskUserQuestion|ExitPlanMode|mcp__memphia__remember"
    );

    let config = clients.read("codex/config.toml");
    assert!(config.starts_with(CODEX_CONFIG) && !config.contains("[[hooks."));
    assert_eq!(config.matches("approval_mode = 'approve'").count(), 6);
    assert!(!config.contains("propose"));
    assert!(!config.contains("cwd ="));
    let hooks = clients.value("codex/hooks.json");
    let start = &hooks["hooks"]["SessionStart"];
    assert_eq!(start[0]["hooks"][0]["command"], "orca-hook.cmd");
    assert!(
        start[1]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .contains("claude-hook")
    );

    clients.registered(&clients.command());
    let files = [
        "claude/settings.json",
        "codex/config.toml",
        "codex/hooks.json",
    ];
    let before = files.map(|file| clients.read(file));
    clients.setup(&[], 0);
    assert_eq!(files.map(|file| clients.read(file)), before);
    assert_eq!(clients.calls(), calls);

    clients.setup(&["--remove"], 0);
    assert_eq!(clients.read("claude/settings.json"), CLAUDE_SETTINGS);
    assert_eq!(clients.read("codex/hooks.json"), CODEX_HOOKS);
    assert_eq!(clients.read("codex/config.toml"), CODEX_CONFIG);
    assert!(clients.calls().contains("mcp remove memphia --scope user"));
    assert!(clients.program().is_file() && clients.path("data/memphia.db").is_file());
    let copies = fs::read_dir(clients.path("data/client-backups")).unwrap();
    assert_eq!(copies.count(), 6);
}

#[test]
fn upgrades_codex_without_pinning_the_installation_repository() {
    let clients = Clients::new();
    let other = "[mcp_servers.other]\ncommand = 'other'\ncwd = 'other-root'\n";
    clients.write("codex/config.toml", other);
    clients.write("codex/hooks.json", CODEX_HOOKS);
    clients.setup(&[], 0);
    clients.registered(&clients.command());
    let updated = clients.read("codex/config.toml");
    let hooks = clients.read("codex/hooks.json");
    let legacy = updated.replace("args = ['mcp']\n", "args = ['mcp']\ncwd = '.'\n");
    assert_ne!(legacy, updated);
    clients.write("codex/config.toml", &legacy);
    clients.doctor(1);
    clients.setup(&[], 0);
    assert_eq!(clients.read("codex/config.toml"), updated);
    assert_eq!(clients.read("codex/hooks.json"), hooks);
    clients.doctor(0);
    clients.setup(&["--remove"], 0);
    assert_eq!(clients.read("codex/config.toml"), other);
}

#[test]
fn updates_in_place_without_moving_other_hooks() {
    let clients = Clients::new();
    let own = |extra: &str| json!({"hooks":[{"type":"command","command":format!("& \"{}\" claude-hook{extra}", clients.command()),"timeout":9}]});
    let other = json!({"hooks":[{"type":"command","command":"orca-hook.cmd"}]});
    clients.write(
        "codex/hooks.json",
        &json!({"hooks":{"Stop":[own(" --old"),other,own("")],"PreToolUse":[own("")]}}).to_string(),
    );
    clients.setup(&[], 0);
    let hooks = clients.value("codex/hooks.json")["hooks"].clone();
    assert_eq!(hooks["Stop"].as_array().unwrap().len(), 2);
    assert_eq!(hooks["Stop"][0]["hooks"][0]["timeout"], 3);
    assert_eq!(hooks["Stop"][1], other);
    assert!(hooks["PreToolUse"].is_null());
}

#[test]
fn new_files_are_created_and_then_removed() {
    let clients = Clients::new();
    clients.setup(&[], 0);
    clients.setup(&["--remove"], 0);
    for file in [
        "claude/settings.json",
        "codex/config.toml",
        "codex/hooks.json",
    ] {
        assert!(!clients.path(file).exists(), "{file}");
    }
}

#[test]
fn codex_hooks_stay_where_the_person_keeps_them() {
    let clients = Clients::new();
    let config = "[[hooks.Stop]]\n[[hooks.Stop.hooks]]\ntype = 'command'\ncommand = 'other'\n";
    clients.write("codex/config.toml", config);
    clients.setup(&[], 0);
    clients.setup(&[], 0);
    assert!(!clients.path("codex/hooks.json").exists());
    let installed = clients.read("codex/config.toml");
    assert!(installed.starts_with(config));
    assert_eq!(installed.matches("claude-hook").count(), 4);
    clients.setup(&["--remove"], 0);
    assert_eq!(clients.read("codex/config.toml"), config);
}

#[test]
fn what_it_does_not_understand_stays_untouched() {
    for (file, text) in [
        ("claude/settings.json", "{ // note\n}"),
        (
            "claude/settings.json",
            "{\"permissions\":{\"allow\":\"private-value\"}}",
        ),
        ("codex/hooks.json", "{\"hooks\":{\"Stop\":{}}}"),
        ("codex/config.toml", "mcp_servers = {}\n"),
        (
            "codex/config.toml",
            "[mcp_servers.memphia]\ncommand = 'x'\n",
        ),
        ("codex/config.toml", "hooks = {}\n"),
    ] {
        let clients = Clients::new();
        clients.write(file, text);
        let shown = clients.setup(&[], 1);
        assert_eq!(clients.read(file), text);
        assert!(
            shown.contains("Añade esto") && shown.contains("claude-hook"),
            "{shown}"
        );
        assert!(!shown.contains("private-value"));
        let (failed, done) = if file.starts_with("claude") {
            ("✗ Claude Code", "✓ Codex")
        } else {
            ("✗ Codex", "✓ Claude Code")
        };
        assert!(shown.contains(failed) && shown.contains(done), "{shown}");
        assert!(!file.starts_with("claude") || clients.calls().is_empty());
    }
}

#[test]
fn a_failed_registration_leaves_claude_as_it_was() {
    let clients = Clients::new();
    clients.write("claude/settings.json", CLAUDE_SETTINGS);
    clients.write("bin/error.txt", "broken");
    assert!(clients.setup(&[], 1).contains("broken"));
    assert_eq!(clients.read("claude/settings.json"), CLAUDE_SETTINGS);
    fs::remove_file(clients.path("bin/error.txt")).unwrap();

    clients.registered("someone-else");
    let calls = clients.calls();
    assert!(clients.setup(&[], 1).contains("otro servidor"));
    assert_eq!(clients.calls(), calls);
    assert_eq!(clients.read("claude/settings.json"), CLAUDE_SETTINGS);
}

#[test]
fn tables_that_codex_writes_inside_the_block_are_kept() {
    let clients = Clients::new();
    clients.write("codex/config.toml", CODEX_CONFIG);
    clients.setup(&[], 0);
    let other =
        "\n[mcp_servers.other]\ncommand = \"foo\"\n\n[projects.x]\ntrust_level = \"trusted\"\n";
    let saved = clients
        .read("codex/config.toml")
        .replace("# memphia:end\n", &format!("{other}# memphia:end\n"));
    clients.write("codex/config.toml", &saved);
    clients.setup(&[], 0);
    assert_eq!(clients.read("codex/config.toml"), saved);

    clients.write(
        "codex/config.toml",
        &saved.replacen("approval_mode = 'approve'", "approval_mode = 'prompt'", 1),
    );
    clients.setup(&[], 0);
    let updated = clients.read("codex/config.toml");
    assert!(updated.contains(other) && !updated.contains("'prompt'"));
    clients.setup(&["--remove"], 0);
    assert_eq!(
        clients.read("codex/config.toml"),
        format!("{CODEX_CONFIG}{other}")
    );
}

#[test]
fn an_update_keeps_the_data_folder() {
    let clients = Clients::new();
    clients.setup(&[], 0);
    clients.registered(&clients.command());
    let files = [
        "claude/settings.json",
        "codex/config.toml",
        "codex/hooks.json",
    ];
    let before = files.map(|file| clients.read(file));
    let calls = clients.calls();
    let without_variable = |arguments: &[&str]| {
        clients
            .lab
            .command(arguments)
            .env_remove("MEMPHIA_HOME")
            .env("LOCALAPPDATA", clients.path("user"))
            .output()
            .unwrap()
    };
    let output = without_variable(&["setup", "--no-path", "--yes"]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(files.map(|file| clients.read(file)), before);
    assert_eq!(clients.calls(), calls);
    assert!(!clients.path("user/.memphia/memphia.db").exists());
    let output = without_variable(&["doctor"]);
    assert!(output.status.success(), "{output:?}");
    assert!(shown(&output).contains("define MEMPHIA_HOME="));

    let config = clients.read("codex/config.toml");
    let moved = config.replace("/data' }", "/elsewhere' }");
    assert_ne!(config, moved);
    clients.write("codex/config.toml", &moved);
    let output = without_variable(&["setup", "--no-path", "--yes"]);
    assert!(!output.status.success() && shown(&output).contains("carpetas de datos distintas"));
    assert_eq!(clients.read("codex/config.toml"), moved);
}

#[test]
fn needs_a_person_or_an_explicit_yes() {
    let clients = Clients::new();
    // setup rejects redirected input before reading it. Preload it to avoid a pipe race.
    clients.write("input.txt", "\n");
    let output = clients
        .lab
        .command(&["setup", "--no-path"])
        .stdin(fs::File::open(clients.path("input.txt")).unwrap())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(shown(&output).contains("--yes"));
    assert!(!clients.path("data").exists() && !clients.program().exists());
}

#[cfg(unix)]
#[test]
fn links_to_the_settings_are_kept() {
    let clients = Clients::new();
    clients.write("dotfiles.json", CLAUDE_SETTINGS);
    let link = clients.path("claude/settings.json");
    std::os::unix::fs::symlink(clients.path("dotfiles.json"), &link).unwrap();
    clients.setup(&[], 0);
    assert!(link.symlink_metadata().unwrap().is_symlink());
    assert!(clients.read("dotfiles.json").contains("claude-hook"));
}

#[test]
fn replaces_the_program_while_it_runs() {
    let clients = Clients::new();
    clients.setup(&[], 0);
    let program = clients.program();
    let older = [&fs::read(&program).unwrap()[..], b"older"].concat();
    fs::remove_file(&program).unwrap();
    fs::write(&program, &older).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut running = std::process::Command::new(&program)
        .arg("mcp")
        .current_dir(&clients.lab.repo)
        .env("MEMPHIA_HOME", clients.path("data"))
        .env_remove("CLAUDE_PROJECT_DIR")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    clients.setup(&[], 0);
    assert!(running.try_wait().unwrap().is_none());
    assert_eq!(
        fs::metadata(&program).unwrap().len() as usize,
        older.len() - 5
    );
    drop(running.stdin.take());
    running.wait().unwrap();
    clients.setup(&[], 0);
    let files = fs::read_dir(program.parent().unwrap()).unwrap();
    assert_eq!(files.count(), 1);
}

#[test]
fn doctor_names_the_fix() {
    let clients = Clients::new();
    let before = clients.doctor(1);
    assert!(before.contains("no está registrado") && before.contains("→ memphia setup"));
    assert!(!clients.path("data").exists());

    clients.setup(&[], 0);
    clients.registered(&clients.command());
    let healthy = clients.doctor(0);
    assert!(
        !healthy.contains('✗') && healthy.contains("El servidor responde"),
        "{healthy}"
    );
    assert!(healthy.contains("sin recuerdos"));
    assert!(healthy.contains("· Codex · acepta los hooks de memphia con /hooks"));
    clients.lab.run(&["remember", "Uno"], "", 0);
    assert!(clients.doctor(0).contains("recuerdos: 1"));

    let outside = clients
        .lab
        .command(&["doctor"])
        .current_dir(clients.path("user"))
        .output()
        .unwrap();
    assert!(outside.status.success(), "{outside:?}");
    clients.lab.run(&["off"], "", 0);
    assert!(clients.doctor(0).contains("memphia on"));
    clients.lab.run(&["on"], "", 0);

    let hooks = clients.read("codex/hooks.json");
    clients.write("codex/hooks.json", CODEX_HOOKS);
    let lost = clients.doctor(1);
    assert!(
        lost.contains("✗ Codex") && lost.contains("✓ Claude Code"),
        "{lost}"
    );
    clients.write("codex/hooks.json", &hooks);
    clients.write("claude/.claude.json", "{}");
    assert!(clients.doctor(1).contains("no está registrado"));
}

#[test]
fn people_read_their_language_and_others_read_english() {
    let lab = Lab::new();
    let show = |locale: &str, arguments: &[&str]| {
        let output = lab.command(arguments).env("LC_ALL", locale).output();
        shown(&output.unwrap())
    };
    for (locale, about, missing, search) in [
        ("es_ES.UTF-8", "Cada día", "Every day", "Busca palabras"),
        ("en_US.UTF-8", "Every day", "Cada día", "Search words"),
        ("fr_FR.UTF-8", "Every day", "Cada día", "Search words"),
    ] {
        let help = show(locale, &["--help"]);
        assert!(help.contains(about) && !help.contains(missing), "{help}");
        assert!(show(locale, &["search", "--help"]).contains(search));
    }
    assert!(show("es", &["memories"]).contains("Sin recuerdos"));
    assert!(show("en", &["memories"]).contains("No memories"));

    lab.json(&[
        "record",
        "--kind",
        "constraint",
        "--force",
        "must",
        "--project",
        "x",
    ]);
    let rejected = lab.run(&["review", "--id", "1"], "EDITAR\n\n", 1);
    assert!(shown(&rejected).contains("caracteres visibles"));
}

#[test]
fn says_what_to_do_next() {
    let clients = Clients::new();
    let empty = shown(&clients.lab.run(&[], "", 0));
    assert!(empty.contains("Siguiente paso: memphia setup"), "{empty}");
    let wrong = shown(&clients.lab.run(&["instal"], "", 2));
    assert!(
        wrong.contains("no existe") && wrong.contains("memphia --help"),
        "{wrong}"
    );
    assert!(shown(&clients.lab.run(&["doctr"], "", 2)).contains("doctor"));
    let secret = format!("sk-{}", "x".repeat(36));
    let secret = secret.as_str();
    for arguments in [
        &["remember", secret][..],
        &["remember", "--unknown", secret],
        &["memories", secret],
    ] {
        let code = if arguments.len() == 2 && arguments[0] == "remember" {
            clients.lab.command(arguments).output().unwrap()
        } else {
            clients.lab.run(arguments, "", 2)
        };
        assert!(!code.status.success() && !shown(&code).contains(secret));
    }
    git(&clients.lab.repo, &["status"]);
}

#[test]
fn unusual_user_folders_and_marked_files_still_install() {
    let clients = Clients::new();
    let marked = format!("\u{feff}{CLAUDE_SETTINGS}");
    clients.write("claude/settings.json", &marked);
    let install = |user: &str, extra: &[&str]| {
        let folder = clients.path(user);
        fs::create_dir_all(&folder).unwrap();
        let arguments = [&["setup", "--no-path", "--yes", "--install"], extra].concat();
        let output = clients
            .lab
            .command(&arguments)
            .env("USERPROFILE", &folder)
            .env("HOME", &folder)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", shown(&output));
    };
    let program = if cfg!(windows) {
        "memphia.exe"
    } else {
        "memphia"
    };

    install("o'brien", &[]);
    assert!(clients.path("o'brien/.memphia/bin").join(program).is_file());
    let config = clients.read("codex/config.toml");
    assert!(
        config.contains("command = \"") && config.contains("o'brien/.memphia/bin"),
        "{config}"
    );
    let settings = clients.read("claude/settings.json");
    let settings = settings.strip_prefix('\u{feff}').unwrap();
    let settings: Value = serde_json::from_str(settings).unwrap();
    let command = settings["hooks"]["Stop"][1]["hooks"][0]["command"].clone();
    assert!(command.as_str().unwrap().contains("o'brien"));
    install("o'brien", &["--remove"]);
    assert_eq!(clients.read("claude/settings.json"), marked);

    install("us$er", &[]);
    assert!(clients.path("data/bin").join(program).is_file());
    assert!(!clients.path("us$er/.memphia").exists());
}

const FILES: [&str; 3] = [
    "claude/settings.json",
    "codex/config.toml",
    "codex/hooks.json",
];

#[test]
fn by_default_it_runs_in_place_and_the_tools_still_ask() {
    let clients = Clients::new();
    let shown = clients.plain_setup(&[], 0);
    assert!(shown.contains("--allow-tools"), "{shown}");
    assert!(!clients.program().exists());
    let program = fs::canonicalize(env!("CARGO_BIN_EXE_memphia")).unwrap();
    let program = program.to_str().unwrap().replace('\\', "/");
    let program = program.trim_start_matches("//?/");
    let [settings, config, hooks] = FILES.map(|file| clients.read(file));
    assert!(settings.contains(program) && config.contains(program) && hooks.contains(program));
    assert!(!settings.contains("permissions") && !config.contains("approval_mode"));
    clients.registered(program);
    let healthy = clients.doctor(0);
    assert!(!healthy.contains('✗'), "{healthy}");

    // Codex may save the choice of the person outside the block.
    let chosen = "[mcp_servers.memphia.tools.recall]\napproval_mode = \"approve\"\n";
    clients.write("codex/config.toml", &format!("{config}\n{chosen}"));
    let before = FILES.map(|file| clients.read(file));
    clients.doctor(0);
    clients.plain_setup(&[], 0);
    assert_eq!(FILES.map(|file| clients.read(file)), before);

    clients.plain_setup(&["--allow-tools"], 0);
    let config = clients.read("codex/config.toml");
    assert_eq!(config.matches("approval_mode = 'approve'").count(), 6);
    assert_eq!(config.matches("tools.recall]").count(), 1);
    assert!(clients.read(FILES[0]).contains("mcp__memphia__recall"));
    let before = FILES.map(|file| clients.read(file));
    clients.plain_setup(&[], 0);
    assert_eq!(FILES.map(|file| clients.read(file)), before);
}

#[test]
fn another_copy_is_only_replaced_on_request() {
    let clients = Clients::new();
    fs::create_dir_all(clients.program().parent().unwrap()).unwrap();
    fs::write(clients.program(), "older").unwrap();
    assert!(clients.plain_setup(&[], 1).contains("setup --install"));
    assert_eq!(fs::read(clients.program()).unwrap(), b"older");
    assert!(!clients.path(FILES[0]).exists() && !clients.path("data").exists());
    clients.plain_setup(&["--install"], 0);
    assert_ne!(fs::read(clients.program()).unwrap(), b"older");
}

#[test]
fn a_temporary_folder_needs_a_copy() {
    let clients = Clients::new();
    let folder = clients.path("cache/_npx/1");
    fs::create_dir_all(&folder).unwrap();
    let program = folder.join(clients.program().file_name().unwrap());
    fs::copy(env!("CARGO_BIN_EXE_memphia"), &program).unwrap();
    let setup = |extra: &[&str]| {
        let base = clients.lab.command(&[]);
        let variables = base
            .get_envs()
            .filter_map(|(name, value)| Some((name, value?)));
        std::process::Command::new(&program)
            .args([&["setup", "--no-path", "--yes"], extra].concat())
            .current_dir(&clients.lab.repo)
            .envs(variables)
            .output()
            .unwrap()
    };
    let refused = setup(&[]);
    assert!(!refused.status.success() && shown(&refused).contains("carpeta temporal"));
    assert!(!clients.path(FILES[0]).exists() && !clients.path("data").exists());
    let output = setup(&["--install"]);
    assert!(output.status.success(), "{output:?}");
    assert!(clients.program().is_file());
    assert!(!clients.read(FILES[0]).contains("_npx"));
}

#[test]
fn a_program_that_moved_replaces_its_own_entries() {
    let clients = Clients::new();
    clients.setup(&[], 0);
    let current = FILES.map(|file| clients.read(file));
    let old = clients.command().replace("/.memphia/bin/", "/node/v20/");
    for (file, text) in FILES.iter().zip(&current) {
        clients.write(file, &text.replace(&clients.command(), &old));
    }
    clients.registered(&old);
    clients.setup(&[], 0);
    assert_eq!(FILES.map(|file| clients.read(file)), current);
    let calls = clients.calls();
    assert!(calls.contains("mcp remove memphia") && calls.matches("mcp add").count() == 2);
}
