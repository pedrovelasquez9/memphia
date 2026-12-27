use rusqlite::Connection;
use serde_json::Value;
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

pub struct Lab {
    pub temp: tempfile::TempDir,
    pub repo: PathBuf,
}
const CLIENT: &str = if cfg!(windows) {
    "@echo off\r\necho %*>>\"%~dp0calls.txt\"\r\nif exist \"%~dp0error.txt\" (type \"%~dp0error.txt\" 1>&2 & exit /b 1)\r\n"
} else {
    "#!/bin/sh\nhere=$(dirname \"$0\")\necho \"$@\" >> \"$here/calls.txt\"\n[ ! -f \"$here/error.txt\" ] || { cat \"$here/error.txt\" >&2; exit 1; }\n"
};

/// Replaces the real Claude Code, so no test can reach the settings of the person running it.
fn fake_client(directory: &Path) {
    std::fs::create_dir(directory).unwrap();
    let file = directory.join(if cfg!(windows) {
        "claude.cmd"
    } else {
        "claude"
    });
    std::fs::write(&file, CLIENT).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

pub fn git(dir: &Path, args: &[&str]) {
    let o = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(o.status.success(), "{o:?}")
}
impl Lab {
    pub fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("demo");
        git(temp.path(), &["init", "demo"]);
        fake_client(&temp.path().join("bin"));
        Self { temp, repo }
    }
    pub fn command(&self, args: &[&str]) -> Command {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let path =
            std::iter::once(self.temp.path().join("bin")).chain(std::env::split_paths(&path));
        let mut command = Command::new(env!("CARGO_BIN_EXE_memphia"));
        command
            .args(args)
            .current_dir(&self.repo)
            .env("PATH", std::env::join_paths(path).unwrap())
            .env("CLAUDE_CONFIG_DIR", self.temp.path().join("claude"))
            .env("CODEX_HOME", self.temp.path().join("codex"))
            .env("USERPROFILE", self.temp.path().join("user"))
            .env("HOME", self.temp.path().join("user"))
            .env("MEMPHIA_HOME", self.temp.path().join("data"))
            .env_remove("SAMPLE_HOME")
            .env("LC_ALL", "es_ES.UTF-8")
            .env_remove("CLAUDE_PROJECT_DIR");
        command
    }
    pub fn run(&self, args: &[&str], input: &str, code: i32) -> Output {
        let mut child = self
            .command(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        if !input.is_empty() {
            child
                .stdin
                .take()
                .unwrap()
                .write_all(input.as_bytes())
                .unwrap();
        }
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(code), "{args:?} {out:?}");
        out
    }
    pub fn json(&self, args: &[&str]) -> Value {
        let mut args = args.to_vec();
        args.push("--json");
        let o = self.run(&args, "", 0);
        let v: Value = serde_json::from_slice(&o.stdout).unwrap();
        assert_eq!(v["schema_version"], 2);
        assert_eq!(v["policy_version"], 2);
        v["result"].clone()
    }
    pub fn db(&self) -> Connection {
        let home = self.temp.path().join("data");
        Connection::open(home.join("memphia.db")).unwrap()
    }
    pub fn add(&self, body: &str) {
        let o = self.run(
            &[
                "record",
                "--kind",
                "constraint",
                "--force",
                "must",
                "--dir",
                "src/forms/",
                body,
            ],
            "APROBAR\n",
            0,
        );
        assert!(String::from_utf8(o.stdout).unwrap().contains("r1 active"));
        assert!(o.stderr.is_empty());
    }
}

pub const FILE: &str = "src/forms/product.ts";
pub const BODY: &str = "Solo modificar selected.";

/// What the memory delivers, without the advice that every message carries.
#[allow(dead_code)]
pub fn delivered(context: &str) -> String {
    let lines = context.split('\n');
    let lines = lines.filter(|line| !line.starts_with("Memphia: if this message "));
    lines.collect::<Vec<_>>().join("\n")
}
