//! Cliente real, respuestas sintéticas locales. Nunca guarda peticiones ni credenciales.
#![forbid(unsafe_code)]
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

fn capture() {
    let input: Value = serde_json::from_reader(io::stdin()).unwrap();
    let event = input["hook_event_name"].as_str().unwrap();
    assert!(matches!(
        event,
        "SessionStart" | "UserPromptSubmit" | "PreToolUse" | "PostToolUse"
    ));
    let mut sample = json!({});
    for (k, v) in input.as_object().unwrap() {
        sample[k] = match k.as_str() {
            "hook_event_name" | "source" | "tool_name" => v.clone(),
            "tool_input" => json!({"file_path":"sample.txt"}),
            "tool_response" => {
                json!({"type":v["type"],"keys":v.as_object().map(|o|o.keys().collect::<Vec<_>>())})
            }
            "agent_id" => json!(if v.is_string() { "agent" } else { "unknown" }),
            _ => json!("redacted"),
        };
    }
    fs::write(format!("{event}.json"), sample.to_string()).unwrap();
    println!(
        "{}",
        json!({"hookSpecificOutput":{"hookEventName":event,"additionalContext":format!("PROBE_{event}")}})
    );
}
fn serve(mut stream: TcpStream, turn: &mut usize) {
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    let mut reader = BufReader::new(&stream);
    let mut header = String::new();
    let mut length = 0;
    let mut messages = false;
    loop {
        header.clear();
        if reader.read_line(&mut header).unwrap() == 0 {
            return;
        }
        if header == "\r\n" {
            break;
        }
        if header.starts_with("POST /v1/messages?") || header.starts_with("POST /v1/messages ") {
            messages = true;
        }
        if let Some(size) = header.to_ascii_lowercase().strip_prefix("content-length:") {
            length = size.trim().parse().unwrap();
        }
    }
    assert!(length <= 8 * 1024 * 1024);
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    if !messages {
        let _ = stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
        return;
    }
    let req: Value = serde_json::from_slice(&body).unwrap();
    let messages = req["messages"].to_string();
    let markers = [
        "PROBE_SessionStart",
        "PROBE_UserPromptSubmit",
        "PROBE_PreToolUse",
        "PROBE_PostToolUse",
        "TEST_PROMPT",
        "TEST_FILE",
        "MEMPHIA_PROJECT",
        "MEMPHIA_PROMPT",
        "MEMPHIA_READ",
    ];
    println!(
        "turn {} {:?}",
        *turn,
        markers.iter().map(|m| messages.find(m)).collect::<Vec<_>>()
    );
    let pos = |m: &str| {
        messages
            .find(m)
            .unwrap_or_else(|| panic!("Falta el marcador {m}"))
    };
    if *turn == 0 {
        assert!(pos("MEMPHIA_PROJECT") < pos("TEST_PROMPT"));
        assert!(pos("MEMPHIA_PROMPT") < pos("TEST_PROMPT"));
        assert!(!messages.contains("MEMPHIA_READ"));
    } else {
        assert!(pos("TEST_FILE") < pos("PROBE_PreToolUse"));
        assert!(pos("TEST_FILE") < pos("PROBE_PostToolUse"));
        assert!(pos("TEST_FILE") < pos("MEMPHIA_READ"));
        assert_eq!(messages.matches("MEMPHIA_READ").count(), 1);
    }
    if *turn > 0 {
        assert!(messages.contains(&format!("TEST_FILE_{turn}")));
    }
    let tool = *turn < 30;
    *turn += 1;
    let block = if tool {
        json!({"type":"tool_use","id":format!("toolu_local_{turn}"),"name":"Read","input":{}})
    } else {
        json!({"type":"text","text":""})
    };
    let delta = if tool {
        json!({"type":"input_json_delta","partial_json":json!({"file_path":env::current_dir().unwrap().join(format!("files/{turn}.txt"))}).to_string()})
    } else {
        json!({"type":"text_delta","text":"ok"})
    };
    let events = [
        json!({"type":"message_start","message":{"id":format!("msg_{turn}"),"type":"message","role":"assistant","content":[],"model":"claude-sonnet-4-6","stop_reason":null,"stop_sequence":null,"usage":{"input_tokens":10,"output_tokens":1}}}),
        json!({"type":"content_block_start","index":0,"content_block":block}),
        json!({"type":"content_block_delta","index":0,"delta":delta}),
        json!({"type":"content_block_stop","index":0}),
        json!({"type":"message_delta","delta":{"stop_reason":if tool{"tool_use"}else{"end_turn"},"stop_sequence":null},"usage":{"output_tokens":5}}),
        json!({"type":"message_stop"}),
    ];
    let payload = events
        .iter()
        .map(|e| format!("event: {}\ndata: {e}\n\n", e["type"].as_str().unwrap()))
        .collect::<String>();
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        payload.len(),
        payload
    );
}
fn main() {
    if env::args().nth(1).as_deref() == Some("capture") {
        return capture();
    }
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("repo");
    fs::create_dir(&repo).unwrap();
    env::set_current_dir(&repo).unwrap();
    assert!(
        Command::new("git")
            .arg("init")
            .output()
            .unwrap()
            .status
            .success()
    );
    fs::create_dir("files").unwrap();
    for n in 1..=30 {
        fs::write(format!("files/{n}.txt"), format!("TEST_FILE_{n}")).unwrap();
    }
    let mut settings = json!({"hooks":{}});
    let cmd = format!(
        "\"{}\" capture",
        env::current_exe()
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/")
    );
    let names = [
        "SessionStart",
        "UserPromptSubmit",
        "PreToolUse",
        "PostToolUse",
    ];
    for name in names {
        settings["hooks"][name] = json!([{"hooks":[{"type":"command","command":cmd,"timeout":5}]}]);
    }
    fs::write("probe.json", settings.to_string()).unwrap();
    let binary = env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join(format!("memphia{}", env::consts::EXE_SUFFIX));
    let home = tmp.path().join("data");
    let memphia = |args: &[&str]| {
        let mut child = Command::new(&binary)
            .env("MEMPHIA_HOME", &home)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        if args[0] == "record" {
            child.stdin.take().unwrap().write_all(b"APROBAR\n").unwrap();
        }
        assert!(child.wait().unwrap().success());
    };
    memphia(&["init"]);
    memphia(&[
        "record",
        "--kind",
        "constraint",
        "--force",
        "must",
        "--project",
        "MEMPHIA_PROJECT",
    ]);
    memphia(&[
        "record",
        "--kind",
        "constraint",
        "--force",
        "must",
        "--file",
        "prompt.txt",
        "MEMPHIA_PROMPT",
    ]);
    memphia(&[
        "record",
        "--kind",
        "constraint",
        "--force",
        "must",
        "--dir",
        "files",
        "MEMPHIA_READ",
    ]);
    memphia(&["claude", "install"]);
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let mut child = Command::new("claude")
        .env("MEMPHIA_HOME", &home)
        .env("CLAUDE_CONFIG_DIR", tmp.path().join("config"))
        .env(
            "ANTHROPIC_BASE_URL",
            format!("http://{}", server.local_addr().unwrap()),
        )
        .env("ANTHROPIC_API_KEY", "local-probe")
        .env_remove("ANTHROPIC_AUTH_TOKEN")
        .env_remove("CLAUDE_CODE_OAUTH_TOKEN")
        .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
        .env("NO_PROXY", "127.0.0.1")
        .env("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1")
        .env("CLAUDE_CODE_DISABLE_1M_CONTEXT", "1")
        .args([
            "-p",
            "TEST_PROMPT @prompt.txt",
            "--setting-sources",
            "local",
            "--settings",
            "probe.json",
            "--no-session-persistence",
            "--strict-mcp-config",
            "--disable-slash-commands",
            "--tools",
            "Read",
            "--allowedTools",
            "Read",
            "--system-prompt",
            "Local fixture",
            "--model",
            "claude-sonnet-4-6",
            "--output-format",
            "json",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let start = Instant::now();
    let mut turn = 0;
    loop {
        if let Ok((stream, _)) = server.accept() {
            serve(stream, &mut turn)
        }
        if let Some(status) = child.try_wait().unwrap() {
            println!("cliente {status}");
            assert!(status.success());
            break;
        }
        if start.elapsed() > Duration::from_secs(110) {
            let _ = child.kill();
            let _ = child.wait();
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    for name in names {
        if let Ok(s) = fs::read_to_string(format!("{name}.json")) {
            println!("{s}")
        }
    }
    memphia(&["claude", "uninstall"]);
    assert!(!repo.join(".claude/settings.local.json").exists());
    env::set_current_dir(tmp.path().parent().unwrap()).unwrap();
    assert_eq!(turn, 31);
    let db = rusqlite::Connection::open(home.join("memphia.db")).unwrap();
    let count: i64 = db
        .query_row(
            "SELECT count(*) FROM delivery WHERE knowledge_id=3",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);
    println!("30 lecturas reales, {count} emisión de directorio");
}
