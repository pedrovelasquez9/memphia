//! Run this same fixture against the reference checkout and the candidate.
//! Counts explicit deliveries, not the model's adherence to the instruction.
mod common;
use common::*;
use serde_json::json;
use std::fs;

#[test]
fn preflight_comparison() {
    let lab = Lab::new();
    lab.json(&["init"]);
    lab.add(BODY);
    lab.run(
        &[
            "record",
            "--kind",
            "procedure",
            "--force",
            "must",
            "--command",
            "pnpm test",
            "Preparar datos locales",
        ],
        "APROBAR\n",
        0,
    );
    let cases = [
        ("Edit src/forms/product.ts", BODY),
        ("Ejecuta pnpm test", "Preparar datos locales"),
        ("Crea src/forms/new.ts", BODY),
        ("Edit src/api/unrelated.ts", ""),
    ];
    let mut missed = 0;
    let mut wrong = 0;
    let mut bytes = 0;
    for (i, (prompt, expected)) in cases.iter().enumerate() {
        let event = json!({"hook_event_name":"UserPromptSubmit","cwd":lab.repo,"session_id":format!("s{i}"),"prompt":prompt});
        let out = lab.run(&["claude-hook"], &event.to_string(), 0);
        assert!(out.stderr.is_empty());
        let response = String::from_utf8(out.stdout).unwrap();
        bytes += response.len();
        if !expected.is_empty() && !response.contains(expected) {
            missed += 1;
        }
        for body in [BODY, "Preparar datos locales"] {
            if body != *expected && response.contains(body) {
                wrong += 1;
            }
        }
    }
    println!("preflight missed={missed}/3 unexpected={wrong} bytes={bytes}");
    assert_eq!(wrong, 0);
    if env!("CARGO_PKG_VERSION") != "1.0.0" {
        assert_eq!(missed, 0);
    }
    assert!(!lab.repo.join("src/forms/new.ts").exists());
    let old = "variant47";
    fs::create_dir_all(lab.repo.join("src/forms")).unwrap();
    fs::write(lab.repo.join(FILE), old).unwrap();
    lab.json(&[
        "remember",
        "--dir",
        "src/forms",
        "--evidence",
        &format!("{FILE}:1"),
        "Use variant47",
    ]);
    let recall = || {
        lab.json(&["recall", "--path", FILE])["context"]
            .as_str()
            .unwrap()
            .contains(old)
    };
    assert!(recall());
    fs::write(lab.repo.join(FILE), "variant58").unwrap();
    assert!(!recall());
    assert_eq!(
        lab.db()
            .query_row("SELECT count(*) FROM approval", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        2
    );
}
