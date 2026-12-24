//! `setup`'s "Start it automatically when you log in?": only a yes writes the login file.
//! The file goes in a temp folder here, never the real Startup folder or autostart directory.

mod common;
use common::{Ollama, TempDir, fake_ollama, tag};
use slm_router::setup;

#[tokio::test]
async fn only_a_yes_writes_the_login_file() {
    let models = vec![tag("llama3.2:1b", 1_321_098_329, &["completion"])];
    let (ollama, _) = fake_ollama(Ollama {
        models,
        ..Default::default()
    })
    .await;
    // Model 1, skip the cloud, do not start now; then the login question.
    for (answers, written) in [
        ("1\n\nn\ny\n", true),
        ("1\n\nn\n\n", false),
        ("1\n\nn\n", false),
    ] {
        let dir = TempDir::new();
        let login = dir.0.join("login").join("entry");
        let path = dir.0.join("slm-router.toml");
        let o = setup::Opts {
            ollama: ollama.clone(),
            path: path.clone(),
            force: false,
            hide_key: false,
            login: Some(login.clone()),
            bind: None,
        };
        let mut out = Vec::new();
        let started = setup::run(&mut answers.as_bytes(), &mut out, &o).await;
        assert!(!started.unwrap());
        assert_eq!(login.exists(), written, "{answers:?}");
        if written {
            let text = std::fs::read_to_string(&login).unwrap();
            let config = std::path::absolute(&path).unwrap();
            assert!(text.contains("start --config"), "{text}");
            assert!(text.contains(config.to_str().unwrap()), "{text}");
            assert!(
                String::from_utf8(out)
                    .unwrap()
                    .contains("slm-router stop --at-login")
            );
        }
    }
}
