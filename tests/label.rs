//! Prompts the router saves (`log.prompts_path`), labelled by `slm-router label`, read by
//! `calibrate`.

mod common;
use common::*;
use slm_router::{calibrate, label::label};

#[tokio::test]
async fn saved_prompts_can_be_labelled_for_calibrate() {
    let files = TempDir::new();
    let (prompts, labels) = (files.0.join("prompts.jsonl"), files.0.join("labels.jsonl"));
    let p = prompts.to_str().unwrap().to_string();
    let r = rig(Mode::Ok, Mode::Ok, move |c| c.log.prompts_path = Some(p)).await;
    post_chat(&r.base, &user("What is the capital of France?"), &[]).await;
    post_chat(&r.base, &user("my key: sk-proj-4fT9xQ2mZ8bL1cV7nR3k"), &[]).await;
    post_chat(&r.base, &user("Name a prime number."), &[]).await;
    let saved = std::fs::read_to_string(&prompts).unwrap();
    assert_eq!(saved.lines().count(), 2, "{saved}");
    assert!(
        !saved.contains("sk-proj"),
        "a private prompt is never saved"
    );

    let out = label(&prompts, &labels, None, "cloud").unwrap();
    assert!(out.contains("\"Name a prime number.\""), "{out}");
    assert!(out.contains("0 local and 1 cloud"), "{out}");
    let first = log_lines(&r.dir.log())[0]["request_id"]
        .as_str()
        .unwrap()
        .to_string();
    label(&prompts, &labels, Some(&first), "cloud").unwrap();
    // Labelled again: only the new label stays.
    let out = label(&prompts, &labels, Some(&first), "local").unwrap();
    assert!(
        out.contains("Labelled local (was cloud)") && out.contains("1 local and 1 cloud"),
        "{out}"
    );
    let rows = calibrate::parse(&std::fs::read_to_string(&labels).unwrap()).unwrap();
    let got: Vec<(&str, bool)> = rows.iter().map(|r| (r.prompt.as_str(), r.cloud)).collect();
    assert_eq!(
        got,
        [
            ("Name a prime number.", true),
            ("What is the capital of France?", false)
        ]
    );
    assert!(label(&prompts, &labels, Some("nope"), "local").is_err());
}

#[tokio::test]
async fn a_saved_prompt_names_the_tier_that_answered() {
    let files = TempDir::new();
    let prompts = files.0.join("prompts.jsonl");
    let p = prompts.to_str().unwrap().to_string();
    let down = Mode::Status(503, "{}");
    let r = rig(down, Mode::Ok, move |c| c.log.prompts_path = Some(p)).await;
    post_chat(&r.base, &user("hi"), &[]).await;
    let saved = std::fs::read_to_string(&prompts).unwrap();
    let row: serde_json::Value = serde_json::from_str(saved.trim()).unwrap();
    assert_eq!(row["tier"], "cloud", "local failed over: {saved}");

    // With no tier answering there is no answer to label, so nothing is saved.
    let files = TempDir::new();
    let prompts = files.0.join("prompts.jsonl");
    let p = prompts.to_str().unwrap().to_string();
    let r = rig(Mode::Status(503, "{}"), Mode::Status(503, "{}"), move |c| {
        c.log.prompts_path = Some(p)
    })
    .await;
    post_chat(&r.base, &user("hi"), &[]).await;
    assert!(!prompts.exists(), "an unanswered prompt was saved");
}

#[test]
fn hand_written_labels_survive_labelling() {
    let files = TempDir::new();
    let (prompts, labels) = (files.0.join("prompts.jsonl"), files.0.join("labels.jsonl"));
    let hand = r#"{"prompt":"written by hand","label":"cloud"}"#;
    std::fs::write(&labels, format!("{hand}\nnot json\n")).unwrap();
    std::fs::write(
        &prompts,
        "{\"prompt\":\"no id here\"}\n{\"request_id\":\"x\"}\n",
    )
    .unwrap();
    assert!(
        label(&prompts, &labels, None, "local").is_err(),
        "no prompt text"
    );
    label(&prompts, &labels, Some("x"), "local").unwrap_err();
    std::fs::write(&prompts, "{\"prompt\":\"no id here\"}\n").unwrap();
    label(&prompts, &labels, None, "local").unwrap();
    let text = std::fs::read_to_string(&labels).unwrap();
    assert!(text.starts_with(&format!("{hand}\nnot json\n")), "{text}");
    assert_eq!(text.lines().count(), 3, "{text}");
}

#[test]
fn label_says_how_to_turn_saving_on() {
    let dir = TempDir::new();
    let cfg = dir.0.join("slm-router.toml");
    std::fs::write(
        &cfg,
        "[[tier]]\nname = \"local\"\nbase_url = \"http://127.0.0.1:1/v1\"\nmodel = \"m\"\nlocal = true\n",
    )
    .unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_slm-router"))
        .args(["label", "cloud", "--config", cfg.to_str().unwrap()])
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success() && err.contains("prompts_path"),
        "{err}"
    );
}
