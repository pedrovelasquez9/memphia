//! Memphia is updated while an agent session is open.
#[allow(dead_code)]
mod common;
use common::*;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Command, Stdio},
};

const NEWER: &str = "MEMPHIA_TEST_NEWER";

/// Not a check of its own. A copy of this test program plays the newer Memphia, because
/// `memphia mcp` runs it with the name of this test as its filter.
#[test]
fn mcp() {
    if std::env::var_os(NEWER).is_none() {
        return;
    }
    let mut output = std::io::stdout().lock();
    let mut client = Value::Null;
    for line in std::io::stdin().lines() {
        let message: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let result = if message["method"] == "initialize" {
            client = message["params"]["clientInfo"]["name"].clone();
            json!({})
        } else {
            let text = format!("newer {client} {}", message["params"]);
            json!({"content":[{"type":"text","text":text}],"isError":false})
        };
        let answer = json!({"jsonrpc":"2.0","id":message["id"],"result":result});
        writeln!(output, "\n{answer}").unwrap();
    }
}

/// Windows can rename a running program, not replace it.
fn replace(program: &Path, with: &Path) {
    fs::rename(program, program.with_file_name("old.exe")).unwrap();
    fs::copy(with, program).unwrap();
}

#[test]
fn an_open_session_keeps_saving_after_an_update() {
    let lab = Lab::new();
    lab.json(&["init"]);
    let program = lab.temp.path().join("installed.exe");
    fs::copy(env!("CARGO_BIN_EXE_memphia"), &program).unwrap();
    let like = lab.command(&[]);
    let mut command = Command::new(&program);
    for (name, value) in like.get_envs() {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    let mut server = command
        .arg("mcp")
        .current_dir(&lab.repo)
        .env(NEWER, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = server.stdin.take().unwrap();
    let mut output = BufReader::new(server.stdout.take().unwrap());
    let mut request = |id: i64, method: &str, params: Value| {
        let message = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params});
        writeln!(input, "{message}").unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        let answer: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(answer["id"], id);
        answer["result"].clone()
    };
    let save = json!({"name":"remember","arguments":{"text":"Usar pnpm","decision":true}});
    request(1, "initialize", json!({"clientInfo":{"name":"codex"}}));
    let before = request(2, "tools/call", save.clone());
    assert_eq!(before["isError"], false, "{before}");

    let newer = |version: i64| {
        lab.db()
            .pragma_update(None, "user_version", version)
            .unwrap()
    };
    let current: i64 = lab
        .db()
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    // The data is newer but this program is still the old one: it must say so, once.
    newer(current + 1);
    let stuck = request(3, "tools/call", save.clone());
    let text = stuck["content"][0]["text"].as_str().unwrap();
    assert!(
        stuck["isError"] == true && text.contains("newer version"),
        "{stuck}"
    );

    replace(&program, &std::env::current_exe().unwrap());
    let after = request(4, "tools/call", save.clone());
    let text = after["content"][0]["text"].as_str().unwrap();
    assert!(
        after["isError"] == false
            && text.starts_with("newer \"codex\"")
            && text.contains("Usar pnpm"),
        "{after}"
    );

    // Without newer data the open server keeps answering by itself.
    newer(current);
    let own = request(5, "tools/call", json!({"name":"recall","arguments":{}}));
    let text = own["content"][0]["text"].as_str().unwrap();
    assert!(
        own["isError"] == false && !text.starts_with("newer"),
        "{own}"
    );
    drop(input);
    server.wait().unwrap();
}
