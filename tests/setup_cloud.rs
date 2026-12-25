//! `setup`'s optional cloud step: the key is checked against a fake provider's `/models`, saved
//! in the `.env` beside the config, and found there by `Config::load`, which `serve` uses.

mod common;
use axum::{Json, Router, http::HeaderMap, http::StatusCode, routing::get};
use common::{Ollama, TempDir, fake_ollama, spawn, tag};
use serde_json::json;
use slm_router::{config::Config, setup};

/// A provider whose `/v1/models` accepts only the key `good`, or always answers `status`.
async fn provider(status: Option<u16>) -> String {
    let models = move |h: HeaderMap| async move {
        if let Some(s) = status {
            return Err(StatusCode::from_u16(s).unwrap());
        }
        match h.get("authorization").and_then(|v| v.to_str().ok()) {
            Some("Bearer good") => Ok(Json(json!({"data": [{"id": "big-model"}]}))),
            _ => Err(StatusCode::UNAUTHORIZED),
        }
    };
    spawn(Router::new().route("/v1/models", get(models))).await
}

async fn run(answers: String, dir: &TempDir) -> (String, std::path::PathBuf) {
    let models = vec![tag("llama3.2:1b", 1_321_098_329, &["completion", "tools"])];
    let (ollama, _) = fake_ollama(Ollama {
        models,
        ..Default::default()
    })
    .await;
    let path = dir.0.join("cfg").join("slm-router.toml");
    let o = setup::Opts {
        ollama,
        path: path.clone(),
        force: false,
        hide_key: false,
        login: None,
        bind: None,
    };
    let mut out = Vec::new();
    let started = setup::run(&mut answers.as_bytes(), &mut out, &o).await;
    assert!(!started.unwrap(), "input ended, so it must not start");
    (String::from_utf8(out).unwrap(), path)
}

#[tokio::test]
async fn a_checked_key_lands_in_the_env_file_and_serve_finds_it_there() {
    let base = provider(None).await;
    let dir = TempDir::new();
    // Another app's lines, and a stale key, must survive and be replaced respectively.
    std::fs::create_dir_all(dir.0.join("cfg")).unwrap();
    let env = dir.0.join("cfg").join(".env");
    std::fs::write(&env, "OTHER=1\nSLM_ROUTER_CLOUD_KEY=old\n").unwrap();

    let answers = format!("1\n4\n{base}/v1/\nbig-model\n'bad'\n\"good\"\n");
    let (out, path) = run(answers, &dir).await;
    assert!(out.contains("rejected that key (HTTP 401)"), "{out}");
    assert!(
        out.contains("The key works") && !out.contains("not in the"),
        "{out}"
    );
    assert!(
        !out.contains("good"),
        "the key must never be echoed back: {out}"
    );
    let text = std::fs::read_to_string(&env).unwrap();
    assert_eq!(text, "OTHER=1\nSLM_ROUTER_CLOUD_KEY=good\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&env).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    // No such variable is set here, so the key can only have come from the .env file.
    let cfg = Config::load(&path, None).unwrap();
    // The input ended at "Save your prompts?", which must mean no.
    assert!(out.contains("Save your prompts?") && cfg.log.prompts_path.is_none());
    let l = cfg.ladder();
    assert_eq!((l.len(), l[1].name.as_str()), (2, "cloud"));
    assert_eq!(l[1].base_url, format!("{base}/v1"));
    assert_eq!(
        (l[1].model.as_str(), l[1].api_key.as_deref()),
        ("big-model", Some("good"))
    );
}

#[tokio::test]
async fn an_uncheckable_key_is_saved_only_when_the_user_says_so() {
    let base = provider(Some(404)).await;
    let dir = TempDir::new();
    // Refuse once (back to the key prompt), go back to the menu, skip: all local.
    let answers = format!("1\n4\n{base}/v1\nm\nk\nn\n\n\n");
    let (out, path) = run(answers, &dir).await;
    assert!(out.contains("Could not check the key: GET"), "{out}");
    assert_eq!(Config::load(&path, None).unwrap().ladder().len(), 1);
    assert!(!path.with_file_name(".env").exists());

    let dir = TempDir::new();
    // Save the unchecked key, then yes to saving prompts.
    let (out, path) = run(format!("1\n4\n{base}/v1\nm\nk\ny\ny\n"), &dir).await;
    assert!(out.contains("Hard questions go to"), "{out}");
    let cfg = Config::load(&path, None).unwrap();
    assert_eq!(cfg.ladder().len(), 2);
    let saved = path.with_file_name("slm-router.prompts.jsonl");
    assert_eq!(cfg.log.prompts_path.as_deref(), saved.to_str());
}
