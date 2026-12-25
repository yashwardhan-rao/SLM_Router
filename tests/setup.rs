//! `slm-router setup` driven by scripted answers against a fake Ollama.

mod common;
use common::{Ollama, TempDir, dead_url, fake_ollama, tag};
use slm_router::{config::Config, setup};

/// Run setup with `answers` on stdin; returns its result, what it printed, and the config path.
async fn run(
    ollama: &str,
    dir: &TempDir,
    answers: &str,
) -> (Result<bool, String>, String, std::path::PathBuf) {
    let path = dir.0.join("cfg").join("slm-router.toml");
    let o = setup::Opts {
        ollama: ollama.into(),
        path: path.clone(),
        force: false,
        hide_key: false,
        login: None,
        bind: None,
    };
    let mut out = Vec::new();
    let r = setup::run(&mut answers.as_bytes(), &mut out, &o).await;
    (r, String::from_utf8(out).unwrap(), path)
}

fn written(path: &std::path::Path) -> Config {
    let cfg = Config::from_toml(&std::fs::read_to_string(path).unwrap()).unwrap();
    cfg.validate().unwrap();
    cfg
}

#[tokio::test]
async fn picks_an_installed_model_measures_it_and_writes_a_config_that_loads() {
    let models = vec![
        tag(
            "qwen3.5:4b",
            3_324_173_934,
            &["completion", "vision", "tools", "thinking"],
        ),
        tag("nomic-embed-text", 274_302_450, &["embedding"]),
        tag("llama3.2:1b", 1_321_098_329, &["completion", "tools"]),
    ];
    let (base, state) = fake_ollama(Ollama {
        models,
        ..Default::default()
    })
    .await;
    let dir = TempDir::new();
    let (r, out, path) = run(&base, &dir, "2\n").await;
    // Input ended at "Start the router now?", which must not start it.
    assert!(!r.unwrap());
    // Smallest first, and the embedding model is not offered.
    let (one, two) = (
        out.find("1) llama3.2:1b").unwrap(),
        out.find("2) qwen3.5:4b").unwrap(),
    );
    assert!(one < two && !out.contains("nomic"), "{out}");
    assert!(
        out.contains("all of it in GPU memory") && out.contains("thinks before it answers"),
        "{out}"
    );
    assert!(!out.contains("feel slow"), "{out}");

    let cfg = written(&path);
    let t = &cfg.ladder()[0];
    assert_eq!(
        (t.model.as_str(), t.base_url.clone()),
        ("qwen3.5:4b", format!("{base}/v1"))
    );
    assert!(t.local && t.supports_tools);
    // A thinking model: setup turns its thinking off.
    assert_eq!(t.reasoning_effort.as_deref(), Some("none"));
    // 4096 tokens at 220 tokens/s is 18.6 s, rounded up to 20 s.
    assert_eq!(t.first_byte_timeout_ms, Some(20_000));
    assert!(
        cfg.server.bind.starts_with("127.0.0.1:80"),
        "{}",
        cfg.server.bind
    );
    assert_eq!(
        std::path::Path::new(&cfg.log.path),
        path.with_file_name("slm-router.jsonl")
    );
    // Unloaded first, so the timed load is a real one.
    let gen_ = &state.lock().unwrap().generated;
    assert_eq!(
        (gen_[0]["keep_alive"].clone(), gen_.len()),
        (serde_json::json!(0), 2)
    );
}

#[tokio::test]
async fn a_slow_model_can_be_swapped_for_another() {
    let models = vec![
        tag("qwen3.8:27b", 17_741_872_154, &["completion", "tools"]),
        tag("llama3.2:3b", 2_019_393_189, &["completion", "tools"]),
    ];
    let speed = vec![("qwen3.8:27b", 0.8, 12.0)];
    let (base, _) = fake_ollama(Ollama {
        models,
        speed,
        ..Default::default()
    })
    .await;
    let dir = TempDir::new();
    let (r, out, path) = run(&base, &dir, "2\ny\n1\n").await;
    r.unwrap();
    assert!(
        out.contains("80% in GPU memory and the rest on the CPU, 12 tokens/s"),
        "{out}"
    );
    // 2 x a near-zero load plus 4096 tokens at 12 tokens/s is 341 s, so 345 s.
    assert!(out.contains("may take up to 345 s"), "{out}");
    let cfg = written(&path);
    let t = &cfg.ladder()[0];
    assert_eq!(t.model, "llama3.2:3b");
    // Tools but no vision: tool requests stay local, image requests do not.
    assert!(t.supports_tools && !t.spec().supports_vision);
}

#[tokio::test]
async fn a_failed_download_returns_to_the_menu_and_a_good_one_is_used() {
    let (base, _) = fake_ollama(Ollama::default()).await;
    let dir = TempDir::new();
    let (r, out, path) = run(&base, &dir, "no-such:1b\n1\n").await;
    r.unwrap();
    assert!(out.contains("Ollama has no models yet"), "{out}");
    assert!(
        out.contains("Could not download no-such:1b: pull model manifest: file does not exist"),
        "{out}"
    );
    assert!(out.contains("pulling 74701a8c35f6 40%"), "{out}");
    assert_eq!(written(&path).ladder()[0].model, "llama3.2:1b");
}

#[tokio::test]
async fn an_existing_config_is_kept_unless_the_user_says_no() {
    let dir = TempDir::new();
    let path = dir.0.join("cfg").join("slm-router.toml");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "kept").unwrap();
    // Enter, or no input at all, keeps it; Ollama is never asked.
    for answers in ["\n", ""] {
        let (r, out, _) = run(&dead_url(), &dir, answers).await;
        r.unwrap();
        assert!(out.contains("Kept it"), "{out}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "kept");
    }
    let (r, _, _) = run(&dead_url(), &dir, "n\n").await;
    assert!(r.unwrap_err().contains("Ollama is not answering"));
}

#[tokio::test]
async fn without_ollama_it_says_how_to_get_it_and_stops_when_input_ends() {
    let dir = TempDir::new();
    let base = dead_url().trim_end_matches("/v1").to_string();
    let (r, out, path) = run(&base, &dir, "\n").await;
    assert!(r.unwrap_err().contains("Ollama is not answering"));
    assert_eq!(out.matches("Install it").count(), 2, "{out}");
    assert!(!path.exists());
}

#[tokio::test]
async fn only_no_at_the_last_question_keeps_the_router_stopped() {
    let models = vec![tag("llama3.2:1b", 1_321_098_329, &["completion", "tools"])];
    let (base, _) = fake_ollama(Ollama {
        models,
        ..Default::default()
    })
    .await;
    // Each script skips the cloud menu with a blank line first. A user once typed the serve
    // command at this prompt, meaning "yes".
    for (answers, start) in [
        ("1\n\n\n", true),
        ("1\n\ny\n", true),
        ("1\n\nslm-router serve --warmup\n", true),
        ("1\n\nn\n", false),
        ("1\n\n", false),
    ] {
        let dir = TempDir::new();
        let (r, out, _) = run(&base, &dir, answers).await;
        assert_eq!(r.unwrap(), start, "{answers:?}");
        // How to start it later is said only when it is not started now.
        assert_eq!(out.contains("Start it later"), !start, "{out}");
        assert_eq!(out.contains("slm-router ask"), !start, "{out}");
    }
}
